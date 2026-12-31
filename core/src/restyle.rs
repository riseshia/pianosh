//! Versions of a piece with notes left out or plain chords under the tune.

pub const STAGES: [&str; 11] = [
    "style.original",
    "style.thin",
    "style.easier",
    "style.easy",
    "style.easiest",
    "style.held",
    "style.oompah",
    "style.broken",
    "style.easier",
    "style.bass",
    "style.easy",
];
pub const CHORDS: [usize; 3] = [5, 6, 7];
/// Without wide grips and hurried leaps, but with all chords that lie in the hand. It is made for a player, by `ease`.
pub const EASED: usize = 8;
/// The original right hand over one bass note for each chord.
pub const BASS: usize = 9;
/// As `EASED`, but clearly easier than the original.
pub const EASY: usize = 10;
/// What was "Easy" before. The left-hand patterns still have its right hand.
pub const SPARSE: usize = 3;
/// From full to thin.
pub const PLAIN: [usize; 4] = [0, EASED, EASY, 4];
pub const LOWEST_BASS: i32 = 40;
pub const HIGHEST_CHORD: i32 = 64;
// Wider leaps from the bass to the chord are what makes such basses hard.
const WIDEST_LEAP: i32 = 15;
const HAND: i32 = 12;
const EIGHTH: i32 = crate::note::TICKS / 2;
const QUALITIES: [&[i32]; 9] = [
    &[0, 4, 7],
    &[0, 3, 7],
    &[0, 3, 6],
    &[0, 4, 8],
    &[0, 5, 7],
    &[0, 4, 7, 10],
    &[0, 3, 7, 10],
    &[0, 4, 7, 11],
    &[0, 3, 6, 10],
];
// Found with the chord labels of 60 songs of POP909 and checked on 90 others.
const BASS_IS_ROOT: f64 = 0.06;
const CHORD_CHANGE: f64 = 0.035;

pub fn bar_end(bar: crate::note::Bar) -> i32 {
    bar.start + bar.beats * crate::note::TICKS
}
pub fn in_bar(notes: &[crate::note::Note], bar: crate::note::Bar) -> Vec<crate::note::Note> {
    crate::lighten::in_bar(notes, bar)
}

pub fn on_eighths(notes: &[crate::note::Note], bar: crate::note::Bar) -> Vec<crate::note::Note> {
    let mut cells = std::collections::BTreeMap::new();
    for (s, g) in crate::note::group_by_start(notes) {
        cells
            .entry(bar.start + (s - bar.start).div_euclid(EIGHTH) * EIGHTH)
            .or_insert(g);
    }
    let mut cells = cells.into_iter().peekable();
    let mut result = vec![];
    while let Some((start, g)) = cells.next() {
        let following = cells.peek().map_or(bar_end(bar), |x| x.0);
        for n in g {
            let length =
                (f64::from(n.start + n.duration - start) / f64::from(EIGHTH)).round_ties_even() as i32 * EIGHTH;
            result.push(crate::note::Note {
                start,
                duration: length.max(EIGHTH).min(following - start),
                ..n
            });
        }
    }
    result
}

fn chord(notes: impl Iterator<Item = (i32, f64)>, bass: Option<i32>) -> (f64, Vec<i32>) {
    let mut weight = [0.0; 12];
    let mut order = vec![];
    for (pitch, share) in notes {
        let tone = pitch.rem_euclid(12) as usize;
        if !order.contains(&tone) {
            order.push(tone);
        }
        weight[tone] += share;
    }
    if order.is_empty() {
        return (0.0, vec![]);
    }
    let total = crate::sum::sum(order.into_iter().map(|i| weight[i]));
    let mut best = (f64::NEG_INFINITY, vec![]);
    for root in 0..12 {
        for quality in QUALITIES {
            let tones = quality.iter().map(|i| (root + i) % 12);
            let plain = 0.08 * (quality.len() - 3) as f64 + if quality == [0, 5, 7] { 0.1 } else { 0.0 };
            let score = crate::sum::sum(tones.clone().map(|i| weight[i as usize])) / total
                + if Some(root) == bass { BASS_IS_ROOT } else { 0.0 }
                - plain;
            if score > best.0 {
                // A tone nobody plays would put a colour into the chord that the song does not have.
                best = (score, tones.filter(|&i| weight[i as usize] != 0.0).collect());
            }
        }
    }
    best
}

#[derive(Clone)]
struct Stretch {
    start: i32,
    end: i32,
    chord: Vec<i32>,
    lowest: Option<i32>,
}

fn stretch(right: &[crate::note::Note], left: &[crate::note::Note], start: i32, end: i32) -> (f64, Stretch) {
    let sounds = |n: &&crate::note::Note| n.start < end && n.start + n.duration > start;
    let low = left.iter().filter(sounds);
    let lowest = low
        .clone()
        .min_by_key(|n| (!(start..start + crate::note::TICKS).contains(&n.start), n.pitch))
        .map(|n| n.pitch);
    let share = |n: &crate::note::Note| {
        f64::from(end.min(n.start + n.duration) - start.max(n.start)) / f64::from(crate::note::TICKS)
    };
    let notes = low
        .map(|n| (n.pitch, 4.0 * share(n)))
        .chain(right.iter().filter(sounds).map(|n| (n.pitch, share(n))));
    let (score, chord) = chord(notes, lowest.map(|p| p.rem_euclid(12)));
    (
        score,
        Stretch {
            start,
            end,
            chord,
            lowest,
        },
    )
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct Change {
    pub start: i32,
    pub end: i32,
    pub bass: i32,
    pub chord: Vec<i32>,
}
pub type Harmony = Vec<Change>;

pub fn harmony(right: &[crate::note::Note], left: &[crate::note::Note], bar: crate::note::Bar) -> Harmony {
    let times: Vec<_> = (0..=bar.beats).map(|b| bar.start + b * crate::note::TICKS).collect();
    let Some(first) = times.iter().skip(1).position(|&end| {
        left.iter()
            .any(|n| n.start < end && n.start + n.duration > end - crate::note::TICKS)
    }) else {
        return vec![];
    };
    let mut best = vec![(0.0, vec![]); first + 1];
    for j in first + 1..times.len() {
        let mut winner = (f64::NEG_INFINITY, vec![]);
        for i in first..j {
            let (fit, part) = stretch(right, left, times[i], times[j]);
            let score =
                best[i].0 + fit * (j - i) as f64 / f64::from(bar.beats) - if i > first { CHORD_CHANGE } else { 0.0 };
            if score > winner.0 {
                winner = (score, best[i].1.clone());
                winner.1.push(part);
            }
        }
        best.push(winner);
    }
    let mut floor = None::<i32>;
    let mut found = vec![];
    for Stretch {
        start,
        end,
        chord,
        lowest,
    } in best.pop().unwrap().1
    {
        if chord.is_empty() {
            continue;
        }
        // The upper part of a figure that spans the bar is not a new bass.
        let bass = if let Some(low) = lowest
            && floor.is_none_or(|f| low <= f + 7)
        {
            floor = Some(floor.map_or(low, |f| f.min(low)));
            low.rem_euclid(12)
        } else {
            chord[0]
        };
        found.push(Change {
            start,
            end,
            chord,
            bass,
        });
    }
    found
}

/// The chords of the recording in a bar, by beats, without those that are silent. None where not all of them are known.
fn heard_harmony(chords: &[Change], silences: &[(i32, i32)], bar: crate::note::Bar) -> Option<Harmony> {
    let mut found = Harmony::new();
    for start in (bar.start..bar_end(bar)).step_by(crate::note::TICKS as usize) {
        let end = start + crate::note::TICKS;
        let now = chords.iter().find(|c| c.start <= start && start < c.end)?;
        if silences.iter().any(|s| s.0 <= start && end <= s.1) {
            continue;
        }
        match found.last_mut() {
            Some(last) if last.end == start && (&last.chord, last.bass) == (&now.chord, now.bass) => last.end = end,
            _ => found.push(Change {
                start,
                end,
                ..now.clone()
            }),
        }
    }
    Some(found)
}

fn center(pitches: &[i32]) -> f64 {
    f64::from(pitches.iter().sum::<i32>()) / pitches.len() as f64
}

fn voice(tones: &[i32], near: f64, low: i32, high: i32) -> Vec<i32> {
    let mut best = vec![];
    for bottom in low..=high {
        if !tones.contains(&(bottom % 12)) {
            continue;
        }
        let pitches: Vec<_> = (bottom..bottom + 10)
            .filter(|p| tones.contains(&(p % 12)))
            .take(2)
            .collect();
        if pitches[pitches.len() - 1] <= high
            && (pitches.len() > best.len()
                || (pitches.len() == best.len() && (center(&pitches) - near).abs() < (center(&best) - near).abs()))
        {
            best = pitches;
        }
    }
    best
}

/// A few sung notes also turn up in accompaniment, so the tune must be mostly on this side.
pub(crate) fn tune_is_below(
    above: &[crate::note::Note],
    own: &[crate::note::Note],
    sung: &crate::arrange::NoteKeys,
) -> bool {
    let count = |notes: &[crate::note::Note]| notes.iter().filter(|n| sung.contains(&crate::arrange::key(n))).count();
    above.is_empty() || count(own) > count(above)
}

fn write(
    stage: usize,
    right: &[crate::note::Note],
    left: &[crate::note::Note],
    bars: &[crate::note::Bar],
    sung: &crate::arrange::NoteKeys,
    chords: &[Change],
    silences: &[(i32, i32)],
) -> Vec<crate::note::Note> {
    let mut result = vec![];
    let mut near = f64::from(LOWEST_BASS + WIDEST_LEAP);
    for &bar in bars {
        let own = in_bar(left, bar);
        let above = in_bar(right, bar);
        let Some(first) = own.iter().map(|n| n.start).min() else {
            continue;
        };
        if tune_is_below(&above, &own, sung) {
            result.extend(on_eighths(&own, bar));
            continue;
        }
        let velocity =
            (f64::from(own.iter().map(|n| n.velocity).sum::<i32>()) / own.len() as f64).round_ties_even() as i32;
        for Change {
            start,
            end,
            bass: root,
            chord,
        } in heard_harmony(chords, silences, bar).unwrap_or_else(|| harmony(right, left, bar))
        {
            if end <= first {
                continue;
            }
            let bass = LOWEST_BASS + (root - LOWEST_BASS).rem_euclid(12);
            // A repeated bass wastes a finger that could give the third or fifth.
            let mut tones: Vec<_> = chord.into_iter().filter(|&p| p != root).collect();
            if tones.len() <= 1 {
                tones.push(root);
            }
            let mut upper = if stage == 5 {
                voice(&tones, f64::from(bass + 8), bass + 3, bass + 12)
            } else {
                let ceiling = above
                    .iter()
                    .filter(|n| (start..end).contains(&n.start))
                    .map(|n| n.pitch - 1)
                    .fold(HIGHEST_CHORD, i32::min);
                let pitches = voice(&tones, near, bass + 3, ceiling.clamp(bass + 12, bass + WIDEST_LEAP));
                if !pitches.is_empty() {
                    near = center(&pitches);
                }
                pitches
            };
            if upper.is_empty() {
                upper.push(bass + 12);
            }
            let line = [bass, upper[0], upper[upper.len() - 1], upper[0]];
            let duration = if stage == 5 { end - start } else { crate::note::TICKS };
            for beat in 0..(end - start) / duration {
                let pitches = match stage {
                    5 => [&[bass][..], &upper].concat(),
                    6 if beat % 2 == 1 => upper.clone(),
                    6 => vec![bass],
                    _ => vec![line[beat as usize % 4]],
                };
                result.extend(pitches.into_iter().map(|pitch| crate::note::Note {
                    start: start + beat * duration,
                    duration,
                    pitch,
                    velocity,
                    onset: 0.0,
                }));
            }
        }
    }
    result
}

pub fn tune_line(
    right: &[crate::note::Note],
    bars: &[crate::note::Bar],
    melody: &[crate::note::Note],
    harmony: bool,
    sung: &[crate::note::Note],
) -> Vec<crate::note::Note> {
    let melody = melody.iter().map(crate::arrange::key).collect();
    let sung: crate::arrange::NoteKeys = sung.iter().map(crate::arrange::key).collect();
    let mut result = vec![];
    for &bar in bars {
        let mut notes = vec![];
        for (_, g) in crate::note::group_by_start(&in_bar(right, bar)) {
            if let Some(top) = crate::lighten::highest(&g, &melody) {
                notes.extend(g.iter().filter(|n| n.pitch <= top.pitch).copied());
            }
        }
        // Fast notes between sung phrases are decoration and go to eighths.
        if 2 * notes.iter().filter(|n| sung.contains(&crate::arrange::key(n))).count() < notes.len() {
            let (own, mut others): (Vec<_>, Vec<_>) =
                notes.iter().partition(|n| sung.contains(&crate::arrange::key(n)));
            others = on_eighths(&others, bar);
            // What is sung stays where it is, and the decoration makes way for it.
            others.retain(|n| own.iter().all(|m| m.start != n.start));
            for n in &mut others {
                let next = own.iter().map(|m| m.start).filter(|s| *s > n.start).min();
                n.duration = n.duration.min(next.map_or(n.duration, |s| s - n.start));
            }
            notes = [own, others].concat();
            notes.sort_by_key(|n| (n.start, n.pitch));
        }
        for (start, g) in crate::note::group_by_start(&notes) {
            let top = g.iter().min_by_key(|n| -n.pitch).unwrap();
            result.push(*top);
            if harmony
                && (start - bar.start) % crate::note::TICKS == 0
                && let Some(below) = g
                    .iter()
                    .filter(|n| (3..=9).contains(&(top.pitch - n.pitch)))
                    .min_by_key(|n| top.pitch - n.pitch)
            {
                result.push(*below);
            }
        }
    }
    result
}

fn thin(
    notes: &[crate::note::Note],
    limit: usize,
    span: i32,
    right: bool,
    sung: &crate::arrange::NoteKeys,
) -> Vec<crate::note::Note> {
    crate::note::group_by_start(notes)
        .into_iter()
        .flat_map(|(_, g)| {
            let anchor = crate::lighten::highest(&g, sung).unwrap_or(&g[if right { g.len() - 1 } else { 0 }]);
            crate::arrange::fit(&g, limit, span, anchor)
        })
        .collect()
}

fn with_tune(
    mut right: Vec<crate::note::Note>,
    mut left: Vec<crate::note::Note>,
    mut tune: Vec<crate::note::Note>,
) -> crate::arrange::HandPair {
    tune.sort_by_key(|n| (n.start, n.pitch));
    for note in tune {
        let held: Vec<_> = right
            .iter()
            .filter(|n| n.start <= note.start && note.start < n.start + n.duration)
            .collect();
        if left.contains(&note) || held.iter().any(|n| (n.start, n.pitch) == (note.start, note.pitch)) {
            continue;
        }
        let (low, high) = held
            .iter()
            .fold((note.pitch, note.pitch), |(a, b), n| (a.min(n.pitch), b.max(n.pitch)));
        if !held.is_empty() && high - low <= HAND && held.len() < 4 {
            right.push(note);
            continue;
        }
        // The pedal holds the chord while the hand goes to the tune.
        for n in &mut left {
            if n.start < note.start && note.start < n.start + n.duration {
                n.duration = note.start - n.start;
            }
        }
        left.retain(|n| n.start != note.start || (1..=HAND).contains(&(note.pitch - n.pitch)));
        left.push(note);
    }
    right.sort_by_key(|n| (n.start, n.pitch));
    left.sort_by_key(|n| (n.start, n.pitch));
    (right, left)
}

/// `chords` are those of the recording, if they are known.
pub fn restyle(
    (right, left): (&[crate::note::Note], &[crate::note::Note]),
    bars: &[crate::note::Bar],
    stage: usize,
    melody: &[crate::note::Note],
    sung: &[crate::note::Note],
    passages: Option<&[(usize, usize)]>,
    chords: &[Change],
) -> crate::arrange::HandPair {
    if stage == 0 {
        return (right.to_vec(), left.to_vec());
    }
    let keys: crate::arrange::NoteKeys = sung.iter().map(crate::arrange::key).collect();
    if stage == 1 {
        let line = if sung.is_empty() {
            melody.iter().map(crate::arrange::key).collect()
        } else {
            keys.clone()
        };
        return crate::arrange::separate_hands(thin(right, 2, HAND, true, &line), thin(left, 2, HAND, false, &keys));
    }
    if stage == BASS || CHORDS.contains(&stage) {
        let silences = crate::note::silences(right, left);
        let (tune, mut written) = if stage == BASS {
            (right.to_vec(), crate::ease::bass_line(right, left, bars, &keys))
        } else {
            let (tune, _) = restyle((right, left), bars, SPARSE, melody, sung, passages, chords);
            (tune, write(stage, right, left, bars, &keys, chords, &silences))
        };
        // A figure would play on where the music stops for a moment.
        crate::note::rest(&mut written, &silences);
        let (a, b) = with_tune(
            tune,
            written,
            left.iter()
                .filter(|n| keys.contains(&crate::arrange::key(n)))
                .copied()
                .collect(),
        );
        return crate::arrange::separate_hands(a, b);
    }
    let settings = match stage {
        2 => crate::lighten::Reduction::new(0.7),
        SPARSE => crate::lighten::Reduction {
            share: 0.45,
            least: 5,
            most: 9,
            beside_tune: Some(0.7),
        },
        4 => crate::lighten::Reduction {
            share: 0.25,
            least: 9,
            most: 11,
            beside_tune: Some(0.4),
        },
        _ => panic!("unknown stage {stage}"),
    };
    let parts: Vec<_> = match passages {
        Some(p) if !p.is_empty() => p
            .iter()
            .map(|&(a, b)| &bars[a.min(b).min(bars.len())..b.min(bars.len())])
            .collect(),
        _ => bars.chunks(8).collect(),
    };
    let (mut new_right, mut new_left) = (vec![], vec![]);
    for part in parts {
        let inside = |hand: &[crate::note::Note]| part.iter().flat_map(|&bar| in_bar(hand, bar)).collect::<Vec<_>>();
        let (r, l) = (inside(right), inside(left));
        let harmonies: Vec<_> = part.iter().map(|&bar| harmony(right, left, bar)).collect();
        // A stage must not be harder than the one before it, which only thins the chords.
        let a = thin(&r, 2, HAND, true, &crate::arrange::NoteKeys::new());
        let b = thin(&l, 2, HAND, false, &crate::arrange::NoteKeys::new());
        let (r, l) = crate::lighten::lighten((&r, &l), part, &harmonies, melody, sung, settings, Some((&a, &b)));
        new_right.extend(r);
        new_left.extend(l);
    }
    (new_right, new_left)
}

pub fn full_hands(notes: &[crate::note::Note], tune: Option<&crate::arrange::Tune>) -> crate::arrange::HandPair {
    let level = crate::arrange::LEVELS[2].1;
    let sung = tune.map_or(&[][..], |t| t.notes.as_slice());
    let (right, left) = crate::arrange::split_hands(notes, sung);
    let keys = sung.iter().map(crate::arrange::key).collect();
    (
        thin(&right, level.max_notes, level.max_span, true, &keys),
        thin(&left, level.max_notes, level.max_span, false, &keys),
    )
}

pub fn arrange(
    notes: &[crate::note::Note],
    bars: &[crate::note::Bar],
    level: crate::arrange::Level,
    tune: Option<&crate::arrange::Tune>,
    passages: Option<&[(usize, usize)]>,
) -> crate::arrange::HandPair {
    let (right, left) = full_hands(notes, tune);
    restyle(
        (&right, &left),
        bars,
        level.stage,
        &crate::arrange::melody_of(&right, tune),
        tune.map_or(&[], |t| &t.notes),
        passages,
        &[],
    )
}

#[cfg(test)]
mod tests {
    const BAR: crate::note::Bar = crate::note::Bar { start: 0, beats: 4 };

    fn note(start: i32, duration: i32, pitch: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration,
            pitch,
            velocity: 80,
            onset: 0.0,
        }
    }

    #[test]
    fn push_before_an_empty_beat_moves_onto_its_eighth() {
        let notes = [note(0, 24, 60), note(42, 6, 62)];
        assert_eq!(super::on_eighths(&notes, BAR), [notes[0], note(36, 12, 62)]);
    }

    #[test]
    fn sung_rhythm_stays_and_decoration_goes_to_eighths() {
        let sung = [note(0, 18, 76), note(18, 6, 74), note(24, 72, 72)];
        assert_eq!(super::tune_line(&sung, &[BAR], &sung, false, &sung), sung);
        let run: Vec<_> = (0..16).map(|i| note(i * 6, 6, 72 + i)).collect();
        let expected: Vec<_> = (0..8).map(|i| note(i * 12, 12, 72 + 2 * i)).collect();
        assert_eq!(super::tune_line(&run, &[BAR], &run, false, &[]), expected);
    }

    #[test]
    fn a_chord_that_begins_in_a_silence_is_struck_after_it() {
        let right = [note(0, 48, 76), note(72, 24, 76)];
        let left = [note(0, 48, 48), note(72, 24, 45)];
        let chord = |start, tones: [i32; 3]| super::Change {
            start,
            end: start + 48,
            bass: tones[0],
            chord: tones.to_vec(),
        };
        let chords = [chord(0, [0, 4, 7]), chord(48, [9, 0, 4])];
        for stage in super::CHORDS {
            let (_, played) = super::restyle((&right, &left), &[BAR], stage, &[], &[], None, &chords);
            let last = played.iter().find(|n| n.start >= 48).map(|n| (n.start, n.pitch));
            assert_eq!(last, Some((72, 45)));
        }
    }

    #[test]
    fn left_hand_with_the_tune_keeps_its_notes() {
        let left: Vec<_> = [48, 50, 52, 53, 55, 57, 59, 60]
            .into_iter()
            .enumerate()
            .map(|(i, p)| note(i as i32 * 12, 12, p))
            .collect();
        for stage in super::CHORDS {
            let (_, played) = super::restyle((&[note(0, 96, 76)], &left), &[BAR], stage, &[], &left, None, &[]);
            assert_eq!(played, left);
        }
    }
}
