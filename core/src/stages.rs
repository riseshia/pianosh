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
        let (right, left) = match &self.song.easier {
            Some(versions) => crate::restyle::full_hands(&versions[i], self.song.tune.as_ref()),
            None => self.full.clone(),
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
        let tune = [&self.tune[..], &helped].concat();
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

    fn easy(&self, little: &crate::arrange::HandPair) -> crate::arrange::HandPair {
        let enough = self.effort(little) - crate::ease::STEP;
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
    let little = maker.with_own_left(&evenly, &[&maker.tune[..], &low(plain)].concat());
    let made = crate::threads::at_once(STAGES, |stage| match stage {
        former if crate::restyle::FORMER.contains(&former) => (vec![], vec![]),
        crate::restyle::EASED => little.clone(),
        crate::restyle::EASY => maker.easy(&evenly),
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
            if stage == 0 {
                return hands;
            }
            if [crate::restyle::EASED, crate::restyle::EASY].contains(&stage) {
                let (right, left) = changed_alike(plain, &hands, &song.bars, &places);
                let cut = |hand| cut_at_stops(&song.stops, notes, hand);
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
    let content = |bar: crate::note::Bar| {
        let written = of(original, bar);
        let row = |notes: &Vec<crate::note::Note>| -> Vec<(i32, i32)> {
            notes.iter().map(|n| (n.start - bar.start, n.pitch)).collect()
        };
        (bar.beats, written.each_ref().map(row))
    };
    let singing = |bar| of(original, bar).iter().flatten().filter(|n| is_sung(n)).count();
    let mut models = std::collections::BTreeMap::new();
    for &bar in bars {
        let model = models.entry(content(bar)).or_insert(bar);
        if singing(bar) > singing(*model) {
            *model = bar;
        }
    }
    let (mut right, mut left) = (vec![], vec![]);
    for &bar in bars {
        let model = models[&content(bar)];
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

/// Without what a figure made for a whole bar plays while the band is silent. What it held comes back with the band, or
/// else the last stroke that was lost, if its chord goes on.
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
        let lost: Vec<_> = played
            .iter()
            .filter(|n| (from..to).contains(&n.start))
            .copied()
            .collect();
        crate::note::rest(&mut played, &[(from, to)]);
        if played.iter().any(|n| n.start == to) {
            continue;
        }
        // Songs that are stored already open as they did.
        if returns.is_empty() && song.heard.is_some() {
            let last = lost.iter().map(|n| n.start).max();
            let last = last.filter(|t| song.chord(*t).map(|c| c.start) == song.chord(to).map(|c| c.start));
            let next = played.iter().map(|n| n.start).filter(|t| *t > to).min();
            let again = lost
                .iter()
                .filter(|n| Some(n.start) == last)
                .map(|n| crate::note::Note {
                    start: to,
                    duration: n.duration.min(next.unwrap_or(i32::MAX) - to),
                    ..*n
                });
            played.extend(again);
        } else {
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
    #[test]
    fn a_stroke_lost_in_a_silence_comes_back_with_the_band() {
        let note = |start, duration, pitch| crate::note::Note {
            start,
            duration,
            pitch,
            velocity: 64,
            onset: 0.0,
        };
        let stored = crate::session::Song {
            name: String::new(),
            notes: vec![note(0, 12, 72)],
            easier: None,
            heard: None,
            left: None,
            bars: vec![crate::note::Bar { start: 0, beats: 4 }],
            seconds_per_beat: 0.5,
            duration: 2.0,
            tune: None,
            sections: vec![],
            slowing: vec![],
            paces: vec![],
            stops: vec![(18, 36)],
            harmony: vec![],
            swing: crate::swing::STRAIGHT,
        };
        let left = vec![note(0, 12, 36), note(24, 12, 43), note(48, 12, 48)];
        let [first, lost, last] = [left[0], left[1], left[2]];
        assert_eq!(super::with_stops(&stored, left.clone()), [first, last]);
        let new = crate::session::Song {
            heard: Some(stored.notes.clone()),
            ..stored
        };
        let back = crate::note::Note { start: 36, ..lost };
        assert_eq!(super::with_stops(&new, left.clone()), [first, back, last]);

        let chord = |start, end, bass| crate::restyle::Change {
            start,
            end,
            bass,
            chord: vec![bass],
        };
        let changing = crate::session::Song {
            harmony: vec![chord(0, 36, 7), chord(36, 96, 0)],
            ..new
        };
        assert_eq!(super::with_stops(&changing, left), [first, last]);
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
