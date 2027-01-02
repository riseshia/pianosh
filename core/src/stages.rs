//! What a song can be played as from the start: the original, two easier versions and the styles.

const STAGES: usize = crate::restyle::STAGES.len();

struct Maker<'a> {
    song: &'a crate::session::Song,
    full: &'a crate::arrange::HandPair,
    size: crate::hand::Size,
    sung: &'a [crate::note::Note],
    /// What is sung, and the top of the right hand where nobody sings.
    tune: Vec<crate::note::Note>,
}

impl Maker<'_> {
    fn effort(&self, hands: &crate::arrange::HandPair) -> f64 {
        crate::hand::effort(
            (&hands.0, &hands.1),
            self.song.seconds_per_beat,
            self.song.duration,
            self.size,
        )
    }

    /// The `i`th easier version that came with the song, or all of it if there is none, with less in its chords.
    fn thinner(&self, i: usize, how: crate::voicing::Thinner) -> crate::arrange::HandPair {
        let places = self.song.easy_left.as_ref().filter(|_| i == 1);
        let (right, left) = match (&self.song.easier, places) {
            (Some(versions), Some(places)) => crate::note::parted(&versions[i], places),
            (Some(versions), None) => crate::restyle::full_hands(&versions[i], self.song.tune.as_ref()),
            _ => self.full.clone(),
        };
        crate::voicing::thinner(&right, &left, &self.song.bars, self.sung, how)
    }

    fn eased(&self, hands: &crate::arrange::HandPair, aim: f64, place: crate::ease::Place) -> crate::arrange::HandPair {
        let player = crate::ease::Player {
            size: self.size,
            seconds_per_beat: self.song.seconds_per_beat,
            aim,
            place,
        };
        // The left hand of a band stays below the middle, so what is above came from a line of the instruments.
        let helped = if self.song.easier.is_some() {
            line(&hands.1)
        } else {
            vec![]
        };
        // A run that is held as one key is no note of the original.
        let is_alone = self.song.easy_left.is_some() && place == crate::ease::Place::Bar;
        let own = if is_alone { &hands.0[..] } else { &[] };
        let tune = [&self.tune[..], &helped, own].concat();
        crate::ease::ease(&player, &hands.0, &hands.1, &self.song.bars, &tune, &self.song.harmony)
    }

    fn a_little_easier(&self) -> crate::arrange::HandPair {
        let hands = self.thinner(0, crate::voicing::Thinner::Doubled);
        self.a_little_below(&hands)
    }

    fn a_little_below(&self, hands: &crate::arrange::HandPair) -> crate::arrange::HandPair {
        let aim = crate::ease::a_little_below(self.effort(self.full));
        self.eased(hands, aim, crate::ease::Place::Chord)
    }

    /// The left hand of a band is judged by itself, with the first of these that is no harder than the version.
    fn with_own_left(&self, hands: &crate::arrange::HandPair, own: &[crate::note::Note]) -> crate::arrange::HandPair {
        let song = self.song;
        let enough = self.effort(hands);
        let doubled = self.thinner(0, crate::voicing::Thinner::Doubled);
        let freer = [self.full, &doubled]
            .into_iter()
            .map(|(_, left)| self.a_little_below(&(self.full.0.clone(), left.clone())).1)
            .find(|left| self.effort(&(vec![], left.clone())) <= enough);
        // Songs that are stored already open as they did.
        let Some(freer) = freer.filter(|_| song.heard.is_some()) else {
            return hands.clone();
        };
        let versions = crate::freer::Versions {
            original: &self.full.1,
            eased: &hands.1,
            freer: &freer,
        };
        let ranges = song.sections.iter().map(|s| (s.first, s.stop));
        let runs: Vec<_> = ranges
            .flat_map(|(first, stop)| (first..stop).step_by(4).map(move |b| b..(b + 4).min(stop)))
            .collect();
        let left = crate::freer::left(&versions, &song.bars, &runs, own, song.seconds_per_beat);
        let mixed = crate::arrange::separate_hands(hands.0.clone(), left);
        if self.effort(&mixed) <= enough + crate::ease::STEP {
            mixed
        } else {
            hands.clone()
        }
    }

    /// Clearly easier than a version that takes this `effort`.
    fn easy(&self, effort: f64) -> crate::arrange::HandPair {
        let enough = effort - crate::ease::STEP;
        let hands = self.thinner(1, crate::voicing::Thinner::Spare);
        let eased = |aim| self.eased(&hands, aim, crate::ease::Place::Bar);
        crate::ease::CLEARLY_BELOW
            .into_iter()
            .map(eased)
            .find(|hands| self.effort(hands) <= enough)
            .unwrap_or_else(|| eased(crate::ease::CLEARLY_BELOW[0]))
    }
}

/// All of them, in the order of `restyle::STAGES`.
pub fn stages(
    song: &crate::session::Song,
    full: &crate::arrange::HandPair,
    melody: &[crate::note::Note],
    size: crate::hand::Size,
) -> Vec<crate::arrange::HandPair> {
    let sung = song.tune.as_ref().map_or(&[][..], |t| &t.notes);
    // An instrument may have the tune in the left hand.
    let low = |hands: &crate::arrange::HandPair| -> Vec<crate::note::Note> {
        let of_band = hands.1.iter().filter(|_| song.easier.is_some());
        of_band.filter(|n| crate::shorten::is_tune(n)).copied().collect()
    };
    let played = [melody, &low(full)].concat();
    let heard = song.heard.as_ref().map(|notes| {
        let hands = crate::restyle::full_hands(notes, song.tune.as_ref());
        let melody = crate::arrange::melody_of(&hands.0, song.tune.as_ref());
        (notes, hands, melody)
    });
    let (notes, plain, tune) = heard
        .as_ref()
        .map_or((&song.notes, full, melody), |(n, h, m)| (n, h, m));
    let ranges: Vec<(usize, usize)> = song.sections.iter().map(|s| (s.first, s.stop)).collect();
    let maker = Maker {
        song,
        full: plain,
        size,
        sung,
        tune: [sung, tune].concat(),
    };
    let evenly = maker.a_little_easier();
    // **Easy** is measured by this one, whatever **A little easier** is.
    let effort = maker.effort(&evenly);
    let own = [&maker.tune[..], &low(plain)].concat();
    // Songs that are stored already open as they did. Where no Original could be composed, there is nothing to come from.
    let is_in_place = song.heard.is_some() && song.easy_left.is_some() && !song.harmony.is_empty();
    let little = if is_in_place {
        crate::in_place::hands(song, full)
    } else {
        maker.with_own_left(&evenly, &own)
    };
    let own = own.iter().map(crate::note::place).collect();
    let made = crate::threads::at_once(STAGES, |stage| match stage {
        former if crate::restyle::FORMER.contains(&former) => (vec![], vec![]),
        crate::restyle::EASED => little.clone(),
        crate::restyle::EASY => maker.easy(effort),
        _ => crate::restyle::restyle(
            (&full.0, &full.1),
            &song.bars,
            stage,
            &played,
            sung,
            Some(&ranges),
            &song.harmony,
        ),
    });
    let places = sung.iter().map(crate::note::place).collect();
    let whole = sung.iter().chain(&low(full)).map(crate::note::place).collect();
    let mut stages: Vec<_> = made
        .into_iter()
        .enumerate()
        .map(|(stage, hands)| {
            // What follows is for hands that were made of something else than the Original.
            if stage == 0 || stage == crate::restyle::EASED && is_in_place {
                return hands;
            }
            if [crate::restyle::EASED, crate::restyle::EASY].contains(&stage) {
                let (right, mut left) = changed_alike(plain, &hands, &song.bars, &places);
                // Songs that are stored already open as they did.
                if song.heard.is_some() {
                    without_fast_leaps(song, plain, &mut left, &own);
                }
                let cut = |hand| cut_at_stops(&song.stops, notes, hand);
                let right = match (&song.easier, &song.easy_left) {
                    (Some([_, easy]), Some(_)) if stage == crate::restyle::EASY => {
                        one_key(&right, &easy.iter().map(crate::note::place).collect(), &places)
                    }
                    _ => right,
                };
                return (cut(right), cut(left));
            }
            let (right, left) = changed_alike(full, &hands, &song.bars, &places);
            // A stop belongs to its place and not to all bars alike.
            let left = with_stops(song, left);
            let left = within_reach(&left, crate::note::Hand::Left, size, &whole);
            (cut_at_stops(&song.stops, &song.notes, right), left)
        })
        .collect();
    for former in crate::restyle::FORMER {
        stages[former] = stages[crate::restyle::EASY].clone();
    }
    stages
}

/// One key at a time for the right hand of **Easy**. Bars that are alike get the same notes, but what is held into or over
/// them is not alike. What was `written` at its place begins there, and another note only if nothing sounds.
fn one_key(
    right: &[crate::note::Note],
    written: &crate::note::Places,
    sung: &crate::note::Places,
) -> Vec<crate::note::Note> {
    let is_in = |places: &crate::note::Places, n: &crate::note::Note| places.contains(&crate::note::place(n));
    let mut line: Vec<crate::note::Note> = vec![];
    for (start, group) in crate::note::group_by_start(right) {
        let Some(first) = group
            .into_iter()
            .max_by_key(|n| (is_in(sung, n), is_in(written, n), n.pitch))
        else {
            continue;
        };
        if let Some(held) = line.last_mut().filter(|n| n.start + n.duration > start) {
            if !is_in(written, &first) {
                continue;
            }
            held.duration = start - held.start;
        }
        line.push(first);
    }
    line
}

/// What a left hand plays of the tune, and the top of what it plays above the middle.
fn line(hand: &[crate::note::Note]) -> Vec<crate::note::Note> {
    let groups = crate::note::group_by_start(hand).into_iter();
    let line = groups.flat_map(|(_, group)| {
        let top = group.len() - 1;
        let is_line = move |(i, n): &(usize, crate::note::Note)| {
            crate::shorten::is_tune(n) || *i == top && n.pitch >= crate::compose::MIDDLE
        };
        group.into_iter().enumerate().filter(is_line).map(|(_, n)| n)
    });
    line.collect()
}

/// Leaves out what the hand cannot reach besides the tune.
pub(crate) fn within_reach(
    notes: &[crate::note::Note],
    hand: crate::note::Hand,
    size: crate::hand::Size,
    sung: &crate::note::Places,
) -> Vec<crate::note::Note> {
    let own = notes.iter().filter(|n| sung.contains(&crate::note::place(n)));
    crate::ease::within_reach(notes, hand, size, &own.map(crate::arrange::key).collect())
}

/// What bars have in common that are the same.
fn content(hands: &crate::arrange::HandPair, bar: crate::note::Bar) -> (i32, [Vec<(i32, i32)>; 2]) {
    let row = |hand| -> Vec<(i32, i32)> {
        let notes = crate::restyle::in_bar(hand, bar);
        notes.iter().map(|n| (n.start - bar.start, n.pitch)).collect()
    };
    (bar.beats, [row(&hands.0), row(&hands.1)])
}

/// Leaves out the weaker end of each leap over more than an octave for which there is hardly time, which players find
/// the hardest of all. `ease` looks at one bar after the other, and such leaps mostly go from one into the next. Bars
/// that are the same in the original lose the same.
fn without_fast_leaps(
    song: &crate::session::Song,
    original: &crate::arrange::HandPair,
    left: &mut Vec<crate::note::Note>,
    tune: &crate::note::Places,
) {
    /// In seconds.
    const FAST: f64 = 0.5;
    let starts: std::collections::BTreeSet<i32> = song.bars.iter().map(|b| b.start).collect();
    let weight = |at: i32| {
        if starts.contains(&at) || song.harmony.iter().any(|c| c.start == at) {
            3
        } else {
            let places = [crate::note::TICKS / 2, crate::note::TICKS];
            places.iter().filter(|t| at % **t == 0).count()
        }
    };
    let contents: Vec<_> = song.bars.iter().map(|b| content(original, *b)).collect();
    let place = |at: i32| {
        let bar = song.bars.partition_point(|b| b.start <= at).max(1) - 1;
        (&contents[bar], at - song.bars[bar].start)
    };
    let is_tune = |n: &crate::note::Note| tune.contains(&crate::note::place(n));
    loop {
        let strokes = crate::note::group_by_start(left);
        // Twice the middle of the hand.
        let middle = |grip: &[crate::note::Note]| grip[0].pitch + grip[grip.len() - 1].pitch;
        let weaker = strokes.windows(2).find_map(|w| {
            let time = f64::from(w[1].0 - w[0].0) * song.seconds_per_beat / f64::from(crate::note::TICKS);
            let is_leap = time < FAST && (middle(&w[1].1) - middle(&w[0].1)).abs() > 2 * 12;
            let ends = w
                .iter()
                .filter(|(at, grip)| is_leap && weight(*at) < 3 && !grip.iter().any(is_tune));
            ends.min_by_key(|(at, _)| weight(*at)).map(|(at, _)| place(*at))
        });
        let Some(weaker) = weaker else { return };
        left.retain(|n| is_tune(n) || place(n.start) != weaker);
    }
}

/// Gives bars that are the same in the original the same notes again. A stage looks at one section after the other, and
/// what surrounds a bar decides which of its strokes stay. Of such bars the one with the most of the singer decides,
/// because an instrument may repeat what was sung before.
fn changed_alike(
    original: &crate::arrange::HandPair,
    hands: &crate::arrange::HandPair,
    bars: &[crate::note::Bar],
    sung: &crate::note::Places,
) -> crate::arrange::HandPair {
    let of = |hands: &crate::arrange::HandPair, bar| [&hands.0, &hands.1].map(|h| crate::restyle::in_bar(h, bar));
    let is_sung = |n: &crate::note::Note| sung.contains(&crate::note::place(n));
    let singing = |bar| of(original, bar).iter().flatten().filter(|n| is_sung(n)).count();
    let mut models = std::collections::BTreeMap::new();
    for &bar in bars {
        let model = models.entry(content(original, bar)).or_insert(bar);
        if singing(bar) > singing(*model) {
            *model = bar;
        }
    }
    let (mut right, mut left) = (vec![], vec![]);
    for &bar in bars {
        let model = models[&content(original, bar)];
        let by = model.start - bar.start;
        let strength = |bar: crate::note::Bar| {
            let notes = of(original, bar).concat();
            let own = notes
                .iter()
                .filter(|n| !sung.contains(&(n.start - bar.start + model.start, n.pitch)));
            let own: Vec<i32> = own.map(|n| n.velocity).collect();
            own.iter().sum::<i32>() / own.len().max(1) as i32
        };
        let louder = strength(bar) - strength(model);
        let written = of(original, bar).concat();
        for ((own, same), hand) in of(hands, bar)
            .into_iter()
            .zip(of(hands, model))
            .zip([&mut right, &mut left])
        {
            hand.extend(own.into_iter().filter(is_sung));
            let same = same.into_iter().map(|n| {
                let start = n.start - by;
                // The tune is as loud as it was there.
                let tune = written
                    .iter()
                    .find(|m| is_sung(&n) && crate::note::place(m) == (start, n.pitch));
                crate::note::Note {
                    start,
                    velocity: tune.map_or(n.velocity + louder, |m| m.velocity),
                    ..n
                }
            });
            hand.extend(same.filter(|n| !is_sung(n)));
        }
    }
    for hand in [&mut right, &mut left] {
        hand.sort_by_key(|n| (n.start, n.pitch));
    }
    (right, left)
}

/// Without what a figure made for a whole bar plays while the band is silent. What it held comes back with the band.
pub(crate) fn with_stops(song: &crate::session::Song, left: Vec<crate::note::Note>) -> Vec<crate::note::Note> {
    let sung: crate::note::Places = song
        .tune
        .iter()
        .flat_map(|t| &t.notes)
        .map(crate::note::place)
        .collect();
    let (tune, mut played): (Vec<_>, Vec<_>) = left.into_iter().partition(|n| sung.contains(&crate::note::place(n)));
    for &(from, to) in &song.stops {
        if to == i32::MAX {
            // The last chord rings on.
            played.retain(|n| n.start < from);
            continue;
        }
        let returns: Vec<_> = played
            .iter()
            .filter(|n| n.start < to && n.start + n.duration > to)
            .map(|n| crate::note::Note {
                start: to,
                duration: n.start + n.duration - to,
                ..*n
            })
            .collect();
        crate::note::rest(&mut played, &[(from, to)]);
        if played.iter().all(|n| n.start != to) {
            played.extend(returns);
        }
    }
    played.extend(tune);
    played.sort_by_key(|n| (n.start, n.pitch));
    played
}

/// Lets go of what a bar has from another one where the band does not stop. Bars are alike if the same notes are
/// struck, and a stop after the last of them only makes these shorter. What the original holds there stays.
fn cut_at_stops(
    stops: &[(i32, i32)],
    original: &[crate::note::Note],
    mut notes: Vec<crate::note::Note>,
) -> Vec<crate::note::Note> {
    // After the end, the last chord rings on.
    for &(from, _) in stops.iter().filter(|s| s.1 != i32::MAX) {
        let rings = |n: &crate::note::Note| n.start < from && from < n.start + n.duration;
        let written: std::collections::BTreeSet<i32> = original.iter().filter(|n| rings(n)).map(|n| n.pitch).collect();
        for n in notes.iter_mut().filter(|n| rings(n) && !written.contains(&n.pitch)) {
            n.duration = from - n.start;
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    fn note(start: i32, duration: i32, pitch: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration,
            pitch,
            velocity: 64,
            onset: 0.0,
        }
    }

    /// One bar of two seconds.
    fn song() -> crate::session::Song {
        crate::session::Song {
            name: String::new(),
            notes: vec![note(0, 12, 72)],
            easier: None,
            easy_left: None,
            heard: None,
            left: None,
            bars: vec![crate::note::Bar { start: 0, beats: 4 }],
            seconds_per_beat: 0.5,
            duration: 2.0,
            tune: None,
            sections: vec![],
            slowing: vec![],
            paces: vec![],
            stops: vec![],
            harmony: vec![],
            swing: crate::swing::STRAIGHT,
        }
    }

    #[test]
    fn the_weaker_end_of_a_leap_in_a_hurry_is_left_out_in_bars_that_are_alike() {
        let bar = |start| crate::note::Bar { start, beats: 4 };
        let song = crate::session::Song {
            bars: [0, 96, 192].map(bar).to_vec(),
            ..song()
        };
        let original = |last| (vec![note(0, 12, 72), note(96, 12, 72), note(192, 12, last)], vec![]);
        // From the last eighth of the first bar to the second. The same place leads nowhere at the end of the others.
        let notes = [(0, 48), (48, 43), (84, 50), (96, 36), (180, 50), (192, 48), (276, 50)];
        let notes = notes.map(|(at, pitch)| note(at, 12, pitch)).to_vec();
        let left_out = |original: &crate::arrange::HandPair, tune: &crate::note::Places| -> Vec<i32> {
            let mut left = notes.clone();
            super::without_fast_leaps(&song, original, &mut left, tune);
            let is_gone = |n: &&crate::note::Note| !left.contains(n);
            notes.iter().filter(is_gone).map(|n| n.start).collect()
        };
        assert_eq!(left_out(&original(72), &[].into()), [84, 180, 276]);
        assert_eq!(left_out(&original(74), &[].into()), [84, 180]);
        assert_eq!(left_out(&original(72), &[(84, 50)].into()), [0; 0]);
    }

    #[test]
    fn a_line_that_the_left_hand_helps_with_is_kept() {
        let note = |start, pitch| crate::note::Note {
            start,
            duration: 24,
            pitch,
            velocity: 64,
            onset: 0.0,
        };
        let hand = [note(0, 47), note(24, 54), note(48, 54), note(48, 63), note(48, 66)];
        assert_eq!(super::line(&hand), [note(48, 66)]);
    }

    #[test]
    fn what_a_bar_has_from_one_alike_is_no_second_voice() {
        let right = [
            note(0, 120, 77),
            note(72, 24, 72),
            note(96, 24, 74),
            note(96, 24, 79),
            note(132, 12, 72),
        ];
        let places = |notes: &[usize]| notes.iter().map(|i| crate::note::place(&right[*i])).collect();
        let line = |written: &[usize], sung: &[usize]| -> Vec<(i32, i32, i32)> {
            let line = super::one_key(&right, &places(written), &places(sung));
            line.iter().map(|n| (n.start, n.duration, n.pitch)).collect()
        };
        // The upbeat is from another bar, and the long note was shorter here. The singer goes before a higher key.
        let expected = [(0, 96, 77), (96, 24, 74), (132, 12, 72)];
        assert_eq!(line(&[0, 2, 3], &[2]), expected);
        assert_eq!(line(&[0], &[]), [(0, 120, 77), (132, 12, 72)]);
    }

    #[test]
    fn a_low_line_stays_in_the_right_hand_of_easy() {
        let line = |from: i32| [(0, 24), (36, 12), (48, 12)].map(|(at, length)| (from + at, length));
        let (mut heard, mut easy, mut left) = (vec![], vec![], crate::note::Places::new());
        for bar in (0..4).map(|i| i * 96) {
            let tune = |(start, length)| crate::note::Note {
                velocity: 96,
                ..note(start, length, 59)
            };
            // What was a run is one key in the easy version.
            heard.extend([(bar, 6), (bar + 6, 6), (bar + 12, 12)].map(tune));
            heard.extend(line(bar)[1..].iter().copied().map(tune));
            easy.extend(line(bar).map(tune));
            for notes in [&mut heard, &mut easy] {
                notes.push(note(bar, 36, 47));
            }
            left.insert((bar, 47));
        }
        let easy_hands = |easy_left: Option<crate::note::Places>| {
            let song = crate::session::Song {
                notes: heard.clone(),
                easier: Some([heard.clone(), easy.clone()]),
                easy_left,
                bars: (0..4)
                    .map(|i| crate::note::Bar {
                        start: i * 96,
                        beats: 4,
                    })
                    .collect(),
                duration: 8.0,
                ..song()
            };
            let full = song.hands();
            let melody = crate::arrange::melody_of(&full.0, None);
            let stages = super::stages(&song, &full, &melody, crate::hand::Size::default());
            let hands = stages[crate::restyle::EASY].clone();
            [hands.0, hands.1].map(|h| h.iter().map(crate::note::place).collect::<crate::note::Places>())
        };
        let all: crate::note::Places = (0..4).flat_map(|i| line(i * 96)).map(|n| (n.0, 59)).collect();
        assert_eq!(easy_hands(Some(left.clone())), [all.clone(), left]);
        assert_ne!(easy_hands(None)[0], all);
    }

    #[test]
    fn a_line_below_the_middle_is_kept_in_the_left_hand() {
        let note = |start, pitch, velocity| crate::note::Note {
            start,
            duration: 24,
            pitch,
            velocity,
            onset: 0.0,
        };
        // Wide enough for the hand to get a nearer place.
        let left: Vec<_> = (0..4)
            .flat_map(|i| [(0, 36, 60), (48, 41, 60), (48, 53, 96)].map(|(at, p, v)| note(i * 96 + at, p, v)))
            .collect();
        let player = crate::ease::Player {
            size: crate::hand::Size::default(),
            seconds_per_beat: 0.5,
            aim: 1.0,
            place: crate::ease::Place::Bar,
        };
        let bars: Vec<_> = (0..4)
            .map(|i| crate::note::Bar {
                start: i * 96,
                beats: 4,
            })
            .collect();
        let kept = |tune: &[crate::note::Note]| {
            let now = crate::ease::ease(&player, &[], &left, &bars, tune, &[]).1;
            now.iter().filter(|n| n.pitch == 53).count()
        };
        assert_eq!((kept(&[]), kept(&super::line(&left))), (0, 4));
    }

    #[test]
    fn bars_alike_get_the_same_accompaniment() {
        let note = |start, pitch, velocity| crate::note::Note {
            start,
            duration: 24,
            pitch,
            velocity,
            onset: 0.0,
        };
        let bars = [0, 96].map(|start| crate::note::Bar { start, beats: 4 });
        let tune = [note(0, 72, 90), note(96, 72, 100)];
        let sung = tune.iter().map(crate::note::place).collect();
        let written = |start, velocity| [note(start, 48, velocity), note(start + 48, 55, velocity)];
        let original = (tune.to_vec(), [written(0, 60), written(96, 70)].concat());
        let hands = (tune.to_vec(), vec![note(0, 48, 60), note(48, 55, 60), note(96, 48, 70)]);
        let alike = super::changed_alike(&original, &hands, &bars, &sung);
        assert_eq!(alike, original);
        // A note of the tune can be held for longer than it was written.
        let mut held = hands.clone();
        held.0[1].duration = 96;
        assert_eq!(super::changed_alike(&original, &held, &bars, &sung).0, held.0);
        // An instrument repeats what was sung.
        let first = [crate::note::place(&tune[0])].into();
        let played = (vec![tune[0]], hands.1.clone());
        assert_eq!(super::changed_alike(&original, &played, &bars, &first), original);
        // Where the tune is another, the bar is another.
        let tune = [note(0, 72, 90), note(96, 74, 100)];
        let sung = tune.iter().map(crate::note::place).collect();
        let [original, hands] = [original.1, hands.1].map(|left| (tune.to_vec(), left));
        assert_eq!(super::changed_alike(&original, &hands, &bars, &sung), hands);
    }
}
