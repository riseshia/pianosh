//! Compares the easier versions of a song with the original score, and looks for what no hand can play.

type Hands = scoregen_core::arrange::HandPair;

/// A right hand that may hold one key instead of a run, and the second in which a tick sounds.
type Runs<'a> = (&'a [scoregen_core::note::Note], &'a dyn Fn(i32) -> f64);

pub const SIZE: scoregen_core::hand::Size = scoregen_core::hand::Size { span: 20.0 };
/// What a player is offered, with the names in the app.
pub const VERSIONS: [(&str, usize); 6] = [
    ("original", 0),
    ("a little easier", scoregen_core::restyle::EASED),
    ("easy", scoregen_core::restyle::EASY),
    ("held", scoregen_core::restyle::CHORDS[0]),
    ("oom-pah", scoregen_core::restyle::CHORDS[1]),
    ("broken", scoregen_core::restyle::CHORDS[2]),
];
/// Those that promise to keep the song.
pub const FAITHFUL: usize = 3;

pub fn session(song: &scoregen_core::session::Song) -> scoregen_core::session::Session {
    scoregen_core::session::Session::new(song.clone(), None, SIZE)
}

pub fn version(session: &scoregen_core::session::Session, stage: usize) -> Hands {
    session.hands(Some(scoregen_core::session::Preview {
        section: None,
        stage,
        everywhere: false,
    }))
}

pub fn effort(song: &scoregen_core::session::Song, hands: &Hands) -> f64 {
    scoregen_core::hand::effort((&hands.0, &hands.1), song.seconds_per_beat, song.duration, SIZE)
}

fn beat(tick: i32) -> f64 {
    f64::from(tick) / crate::score::TICKS
}

/// Notes of the singer that the original has and this version does not.
pub fn lost_tune(score: &crate::score::Score<'_>, original: &Hands) -> Vec<crate::score::Fault> {
    /// Less than an eighth, which is another rhythm but the same note.
    const MOVED: i32 = 11;
    let played: std::collections::BTreeSet<_> = score.notes.iter().map(|n| (n.pitch, n.start)).collect();
    let mut bars = std::collections::BTreeMap::<(usize, &str), (f64, usize)>::new();
    let all = original.0.iter().chain(&original.1);
    for n in all.filter(|n| score.is_tune(n) && !played.contains(&(n.pitch, n.start))) {
        let near = (n.pitch, n.start - MOVED)..=(n.pitch, n.start + MOVED);
        let is_moved = played.range(near).next().is_some();
        let what = if is_moved { "sung note moved" } else { "sung note lost" };
        let at = beat(n.start);
        bars.entry((score.bar(at), what)).or_insert((at, 0)).1 += 1;
    }
    bars.into_iter()
        .map(|((_, what), (at, count))| score.fault(what, at, count as f64, format!("{count} notes")))
        .collect()
}

/// Notes of the tune of the instruments that this version has in another octave or not at all. An easy one holds the first
/// note in an eighth with its right hand instead of a run.
pub fn lost_line(
    score: &crate::score::Score<'_>,
    original: &Hands,
    easy: Option<Runs<'_>>,
) -> Vec<crate::score::Fault> {
    let played: std::collections::BTreeSet<_> = score.notes.iter().map(|n| (n.start, n.pitch)).collect();
    let mut bars = std::collections::BTreeMap::<usize, (f64, usize)>::new();
    let line = original.0.iter().chain(&original.1).filter(|n| n.velocity == 96);
    let mut line: Vec<_> = line.filter(|n| !score.is_tune(n)).collect();
    line.sort_by_key(|n| n.start);
    let is_held = |i: usize| {
        let Some((right, at)) = easy else { return false };
        let eighth = |n: &scoregen_core::note::Note| n.start / (scoregen_core::note::TICKS / 2);
        let is_quick = |w: &[&scoregen_core::note::Note]| {
            let needed = scoregen_core::heard::needed(f64::from((w[1].pitch - w[0].pitch).abs()));
            eighth(w[0]) == eighth(line[i]) && at(w[1].start) - at(w[0].start) < needed
        };
        let run = line[..=i].windows(2).rev().take_while(|w| is_quick(w)).count();
        let first = line[i - run];
        let is_first = |n: &&scoregen_core::note::Note| (n.start, n.pitch) == (first.start, first.pitch);
        let mut kept = right.iter().filter(is_first);
        run > 0 && kept.any(|n| n.start + n.duration > line[i].start)
    };
    for (_, n) in line
        .iter()
        .enumerate()
        .filter(|&(i, n)| !played.contains(&(n.start, n.pitch)) && !is_held(i))
    {
        let at = beat(n.start);
        bars.entry(score.bar(at)).or_insert((at, 0)).1 += 1;
    }
    bars.into_values()
        .map(|(at, count)| score.fault("note of the tune lost", at, count as f64, format!("{count} notes")))
        .collect()
}

/// Bars with tones that neither the original nor the chord of the song has there.
pub fn strange_tones(score: &crate::score::Score<'_>, original: &Hands) -> Vec<crate::score::Fault> {
    let beats = &score.lead.beats;
    let chords: Vec<_> = score
        .lead
        .chords
        .iter()
        .map(|c| (crate::score::beat(c.start, beats), crate::score::beat(c.end, beats), c))
        .collect();
    let mut all: Vec<_> = original.0.iter().chain(&original.1).collect();
    all.sort_by_key(|n| n.start);
    let mut bars = std::collections::BTreeMap::<usize, (f64, usize)>::new();
    for n in &score.notes {
        let (from, to) = (crate::score::start(n), crate::score::start(n) + 1.0);
        let same = |pitch: i32| (pitch - n.pitch) % 12 == 0;
        let in_chord = chords
            .iter()
            .filter(|c| c.0 < to && c.1 > from - 0.5)
            .any(|c| c.2.tones.iter().chain([&c.2.bass]).any(|t| same(*t)));
        // Notes are shorter than two bars.
        let first = all.partition_point(|m| crate::score::start(m) < from - 8.0);
        let mut near = all[first..].iter().take_while(|m| crate::score::start(m) < to);
        if !in_chord && !near.any(|m| crate::score::end(m) > from - 0.5 && same(m.pitch)) {
            bars.entry(score.bar(from)).or_insert((from, 0)).1 += 1;
        }
    }
    bars.into_values()
        .map(|(at, count)| {
            score.fault(
                "tones that the song does not have",
                at,
                count as f64,
                format!("{count} notes"),
            )
        })
        .collect()
}

/// What is played in each bar, from its start.
fn contents(hands: &Hands, bars: &[scoregen_core::note::Bar]) -> Vec<Vec<(i32, i32)>> {
    let notes = hands.0.iter().chain(&hands.1);
    let mut found = vec![vec![]; bars.len()];
    for n in notes {
        let i = bars.partition_point(|b| b.start <= n.start).saturating_sub(1);
        found[i].push((n.start - bars[i].start, n.pitch));
    }
    found.iter_mut().for_each(|bar| bar.sort_unstable());
    found
}

/// Bars that are the same in the original as others and are not any more.
pub fn changed_apart(score: &crate::score::Score<'_>, original: &Hands, hands: &Hands) -> Vec<crate::score::Fault> {
    let (before, now) = (contents(original, score.bars), contents(hands, score.bars));
    let mut alike = std::collections::BTreeMap::<_, Vec<usize>>::new();
    for (i, bar) in before.iter().enumerate().filter(|(_, bar)| !bar.is_empty()) {
        alike.entry(bar).or_default().push(i);
    }
    let mut found = vec![];
    for bars in alike.into_values() {
        let count = |i: &usize| bars.iter().filter(|other| now[**other] == now[*i]).count();
        let usual = bars.iter().max_by_key(|i| (count(i), std::cmp::Reverse(**i))).unwrap();
        for i in bars.iter().filter(|i| now[**i] != now[*usual]) {
            let differ = now[*i].iter().filter(|n| !now[*usual].contains(n)).count()
                + now[*usual].iter().filter(|n| !now[*i].contains(n)).count();
            let detail = format!("{differ} notes unlike bar {}", crate::score::number(score.bars, *usual));
            let at = beat(score.bars[*i].start);
            found.push(score.fault("changed unlike the same bar", at, differ as f64, detail));
        }
    }
    found
}

/// Attacks of a hand in a bar, and the notes of each.
fn attacks(
    notes: &[scoregen_core::note::Note],
    bar: &scoregen_core::note::Bar,
) -> std::collections::BTreeMap<i32, Vec<i32>> {
    let mut found = std::collections::BTreeMap::<_, Vec<_>>::new();
    let own = notes
        .iter()
        .filter(|n| (bar.start..bar.start + bar.beats * 24).contains(&n.start));
    for n in own {
        found.entry(n.start - bar.start).or_default().push(n.pitch);
    }
    found
}

/// Bars in which the left hand no longer carries the song. It may leave out much to be easier.
pub fn lost_rhythm(score: &crate::score::Score<'_>, original: &Hands, hands: &Hands) -> Vec<crate::score::Fault> {
    let mut found = vec![];
    for bar in score.bars {
        let (before, now) = (attacks(&original.1, bar), attacks(&hands.1, bar));
        // The beat in the middle counts as well where a bar has one.
        let is_main = |tick: &i32| *tick == 0 || bar.beats % 2 == 0 && *tick == 12 * bar.beats;
        let is_struck = |a: &std::collections::BTreeMap<i32, _>| a.keys().any(is_main);
        // An octave is still a line.
        let is_chord = |pitches: &Vec<i32>| pitches.iter().any(|p| (p - pitches[0]) % 12 != 0);
        let moves = |a: &std::collections::BTreeMap<i32, _>| a.len() > 2 && !a.values().all(is_chord);
        let only_holds = now.len() < 2 || now.values().all(is_chord);
        for (is_so, what) in [
            (is_struck(&before) && !is_struck(&now), "left hand without the pulse"),
            (moves(&before) && only_holds, "left hand has only chords left"),
        ] {
            if is_so {
                let detail = format!("{} of {} attacks", now.len(), before.len());
                let size = (before.len() - now.len().min(before.len())) as f64;
                found.push(score.fault(what, beat(bar.start), size, detail));
            }
        }
    }
    found
}

/// The share of the attacks of the left hand that are still there.
pub fn rhythm_kept(score: &crate::score::Score<'_>, original: &Hands, hands: &Hands) -> f64 {
    let (mut kept, mut all) = (0, 0);
    for bar in score.bars {
        let (before, now) = (attacks(&original.1, bar), attacks(&hands.1, bar));
        kept += before.keys().filter(|at| now.contains_key(at)).count();
        all += before.len();
    }
    kept as f64 / all.max(1) as f64
}

/// Places that a hand cannot play, whatever its fingers. The leaps are only an estimate.
pub fn unplayable(
    score: &crate::score::Score<'_>,
    hands: &Hands,
    song: &scoregen_core::session::Song,
) -> Vec<crate::score::Fault> {
    let mut places = std::collections::BTreeMap::<(usize, &str), (f64, usize)>::new();
    let mut add = |tick: i32, what: &'static str| {
        let at = beat(tick);
        places.entry((score.bar(at), what)).or_insert((at, 0)).1 += 1;
    };
    for issue in
        scoregen_core::playability::find_issues(&hands.0, &hands.1, song.seconds_per_beat / crate::score::TICKS)
    {
        add(
            issue.start,
            match issue.kind {
                scoregen_core::playability::Kind::SameKey => "both hands on one key",
                scoregen_core::playability::Kind::HandsOverlap => "hands cross",
                scoregen_core::playability::Kind::Stretch => "out of reach",
                scoregen_core::playability::Kind::TooManyNotes => "too many notes for a hand",
                scoregen_core::playability::Kind::Leap => "leap too fast",
            },
        );
    }
    for (notes, hand) in [
        (&hands.0, scoregen_core::note::Hand::Right),
        (&hands.1, scoregen_core::note::Hand::Left),
    ] {
        let attacks = scoregen_core::hand::attacks(notes, song.seconds_per_beat);
        let grips = scoregen_core::playing::play(&attacks, hand, SIZE);
        for ((tick, _), grip) in scoregen_core::note::group_by_start(notes).iter().zip(grips) {
            if grip.effort.joints > scoregen_core::pose::REACHED {
                add(*tick, "out of reach");
            } else if grip.effort.is_impossible() {
                add(*tick, "struck again too fast");
            }
        }
    }
    places
        .into_iter()
        .map(|((_, what), (at, count))| score.fault(what, at, count as f64, format!("{count} places")))
        .collect()
}

/// A left hand that jumps over an octave at speed more often than pianists do. Once is playable, and so is each jump by
/// itself: `unplayable` finds the others.
pub fn jumps(
    score: &crate::score::Score<'_>,
    left: &[scoregen_core::note::Note],
    song: &scoregen_core::session::Song,
) -> Vec<crate::score::Fault> {
    /// In seconds. With more time the eye can go first.
    const FAST: f64 = 0.5;
    /// A minute. In twelve songs, the versions of pianists have 30 on average, but those are not for amateurs.
    const MOST: f64 = 20.0;
    let strokes = scoregen_core::note::group_by_start(left);
    // Twice the middle of the hand.
    let middle = |grip: &[scoregen_core::note::Note]| grip[0].pitch + grip[grip.len() - 1].pitch;
    let fast: Vec<i32> = strokes
        .windows(2)
        .filter(|w| beat(w[1].0 - w[0].0) * song.seconds_per_beat < FAST)
        .filter(|w| (middle(&w[1].1) - middle(&w[0].1)).abs() > 2 * 12)
        .map(|w| w[1].0)
        .collect();
    let [first, .., last] = &strokes[..] else {
        return vec![];
    };
    let minutes = beat(last.0 - first.0) * song.seconds_per_beat / 60.0;
    let often = fast.len() as f64 / minutes;
    if often <= MOST {
        return vec![];
    }
    let detail = format!("{often:.0} a minute");
    vec![crate::score::Fault {
        bar: 0,
        ..score.fault("jumps more than a pianist", 0.0, often, detail)
    }]
}

/// Notes of the tune that ring on over the next step of it, and what rings into a silence of the band.
pub fn blurred(
    score: &crate::score::Score<'_>,
    session: &scoregen_core::session::Session,
    shown: scoregen_core::session::Preview,
    played: &[f64],
) -> Vec<crate::score::Fault> {
    /// Seconds that are heard.
    const LONG: f64 = 0.15;
    let whole = session.excerpt(0, score.bars.len(), Some(shown));
    let mut sounding = session.sounding(&whole);
    sounding.sort_by_key(|s| s.note.start);
    let mut found = vec![];
    for (i, a) in sounding.iter().enumerate().filter(|(_, a)| score.is_tune(&a.note)) {
        let next = sounding[i + 1..]
            .iter()
            .find(|b| b.note.start > a.note.start && score.is_tune(&b.note));
        if let Some(b) = next.filter(|b| (1..=2).contains(&(b.note.pitch - a.note.pitch).abs())) {
            let over = a.end - b.start;
            if over > LONG && a.note.start + a.note.duration <= b.note.start {
                let detail = format!("{over:.2} s");
                found.push(score.fault("tune blurred by the pedal", beat(b.note.start), over, detail));
            }
        }
    }
    for &(from, to) in &score.lead.stops {
        let [from, to] = [from, to].map(|t| crate::score::beat(t, &score.lead.beats));
        if to > score.end() || to - from < 1.0 {
            continue;
        }
        let at = |beat: f64| crate::score::time(beat.min(played.len() as f64 - 1.0), played);
        let (first, last) = (at(from + 0.6 * (to - from)), at(to) - 0.05);
        let rings = |s: &&scoregen_core::sound::Sounding| {
            !score.is_tune(&s.note) && crate::score::start(&s.note) < from + 0.2 && s.end > last.min(first + LONG)
        };
        if sounding.iter().find(rings).is_some() {
            found.push(score.fault("rings into a silence", from, to - from, String::new()));
        }
    }
    found
}

/// Bars whose notes and rests do not add up to their length, for each voice.
pub fn wrong_lengths(score: &crate::score::Score<'_>, xml: &str) -> Vec<crate::score::Fault> {
    let number = |text: &str, tag: &str| -> i32 {
        let inside = text.split_once(tag).and_then(|(_, rest)| rest.split_once('<'));
        inside.and_then(|(n, _)| n.parse().ok()).unwrap_or(0)
    };
    let mut measures = xml.split("<measure ").skip(1);
    let mut found = vec![];
    for bar in score.bars {
        let measure = measures.next().unwrap_or_default();
        // Both hands are always written, at least with a rest.
        let mut voices = std::collections::BTreeMap::from([(1, 0), (5, 0)]);
        for note in measure.split("<note").skip(1) {
            let note = note.split("</note>").next().unwrap_or_default();
            if !note.contains("<chord/>") {
                *voices.entry(number(note, "<voice>")).or_default() += number(note, "<duration>");
            }
        }
        let wrong = voices.values().find(|length| **length != bar.beats * 24);
        if let Some(length) = wrong {
            let detail = format!("{:.1} of {} beats", beat(*length), bar.beats);
            let size = (beat(*length) - f64::from(bar.beats)).abs();
            found.push(score.fault("bar of the wrong length", beat(bar.start), size, detail));
        }
    }
    found
}

/// Versions that are not easier than the one before them, although there is something to make easier.
pub fn not_easier(names: &[&str], efforts: &[f64], score: &crate::score::Score<'_>) -> Vec<crate::score::Fault> {
    /// Below this the hands are at rest, as in `ease`.
    const EASY: f64 = 0.62;
    const FELT: f64 = 0.02;
    let mut found = vec![];
    for i in 1..efforts.len() {
        let gain = efforts[i - 1] - efforts[i];
        if gain < FELT && efforts[i] > EASY || gain < -FELT {
            let detail = format!("effort {:.2} after {:.2}", efforts[i], efforts[i - 1]);
            found.push(crate::score::Fault {
                version: names[i].to_string(),
                bar: 0,
                ..score.fault("not easier", 0.0, 1.0 - gain, detail)
            });
        }
    }
    found
}
