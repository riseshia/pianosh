const TICKS: i32 = crate::note::TICKS;
const HALF: i32 = TICKS / 2;
const SIXTEENTH: i32 = TICKS / 4;
/// Seconds for a beat.
pub const FAST: f64 = 0.45;
/// Below, the left hand is at work.
pub const MIDDLE: i32 = 58;

fn above(tone: i32, low: i32) -> i32 {
    low + (tone - low).rem_euclid(12)
}

pub(crate) fn rounded(time: f64, beats: &[f64], step: i32) -> i32 {
    (crate::quantize::ticks(time, beats) / step as f64).round_ties_even() as i32 * step
}

/// The first eighth from this time on.
fn after(time: f64, beats: &[f64]) -> i32 {
    /// In ticks.
    const EARLY: f64 = 2.5;
    ((crate::quantize::ticks(time, beats) - EARLY) / f64::from(HALF)).ceil() as i32 * HALF
}

/// Joins what is one stroke in the recording. The song model writes on sixteenths, and a stroke between two of them may
/// get a note on both. The one that is nearer to the stroke stays. Where no stroke was heard at all, nothing is known.
fn join_repeats(
    notes: &mut std::collections::BTreeMap<i32, (i32, i32)>,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    beats: &[f64],
) {
    let heard = lead.band.others.iter().chain(&lead.fills);
    let heard: Vec<_> = heard
        .map(|n| (crate::quantize::ticks(n.onset, beats), n.pitch))
        .collect();
    let all: Vec<_> = notes.iter().map(|(&start, &(_, pitch))| (start, pitch)).collect();
    for run in all.chunk_by(|a, b| a.1 == b.1 && b.0 - a.0 == SIXTEENTH) {
        let (first, pitch) = run[0];
        let range = f64::from(first - SIXTEENTH)..f64::from(run[run.len() - 1].0 + SIXTEENTH);
        // Another octave may be another instrument. It speaks for a repeat, but does not show that there is only one.
        let strokes = heard.iter().filter(|h| range.contains(&h.0) && (h.1 - pitch) % 12 == 0);
        if !strokes.clone().any(|h| h.1 == pitch) {
            continue;
        }
        let distance = |start: i32, stroke: f64| (f64::from(start) - stroke).abs();
        let nearest = |stroke: f64| {
            let starts = run.iter().map(|n| n.0);
            starts.min_by(|a, b| distance(*a, stroke).total_cmp(&distance(*b, stroke)))
        };
        let struck: std::collections::BTreeSet<_> = strokes.filter_map(|h| nearest(h.0)).collect();
        let mut end = None;
        for (start, _) in run.iter().rev() {
            let joined = notes.remove(start).map(|n| n.0);
            end = end.or(joined);
            if struck.contains(start) {
                notes.extend(end.take().map(|end| (*start, (end, pitch))));
            }
        }
    }
}

/// Ends the lines of the instruments alike wherever the same tune is around them, as it was heard best.
fn end_alike(
    notes: &mut std::collections::BTreeMap<i32, (i32, i32)>,
    ends: &mut std::collections::BTreeSet<i32>,
    // Where the band is silent.
    silent: &[(i32, i32)],
) {
    /// Notes before the end that have to be the same, and the one after it.
    const AROUND: usize = 4;
    let others = notes.iter().filter(|(start, _)| !ends.contains(start));
    let others: Vec<(i32, i32)> = others.map(|(&start, &(_, pitch))| (start, pitch)).collect();
    let mut alike = std::collections::BTreeMap::<Vec<(i32, i32)>, Vec<_>>::new();
    for around in others.windows(AROUND) {
        let (from, to) = (around[AROUND - 2].0, around[AROUND - 1].0);
        let own: Vec<(i32, i32, i32)> = notes
            .range(from + 1..to)
            .map(|(start, (end, pitch))| (start - from, end - from, *pitch))
            .collect();
        let tune = around.iter().map(|(start, pitch)| (start - from, *pitch)).collect();
        alike.entry(tune).or_default().push((from, own));
    }
    for group in alike.into_values() {
        // The first of equals.
        let Some((_, best)) = group.iter().rev().max_by_key(|g| g.1.len()) else {
            continue;
        };
        for (from, own) in &group {
            let is_silent = |n: &(i32, i32, i32)| silent.iter().any(|s| s.0 < from + n.1 && from + n.0 < s.1);
            if own == best || best.iter().any(is_silent) {
                continue;
            }
            for (start, ..) in own {
                notes.remove(&(from + start));
                ends.remove(&(from + start));
            }
            for (start, end, pitch) in best {
                notes.insert(from + start, (from + end, *pitch));
                ends.insert(from + start);
            }
        }
    }
}

/// The tune, and where in it an instrument ends its line while the singer is about to come back.
fn melody(
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    beats: &[f64],
) -> (Vec<crate::note::Note>, std::collections::BTreeSet<i32>) {
    let tick = |t| rounded(t, beats, SIXTEENTH);
    let mut busy = vec![];
    let mut notes = std::collections::BTreeMap::new();
    for &(a, b, p) in &lead.vocal {
        let (start, end) = (tick(a), tick(b));
        busy.push((start, end));
        notes.insert(start, (end.max(start + SIXTEENTH), p));
    }
    let seconds = crate::quantize::interval(beats);
    let in_time = |from: (i32, i32), to: (i32, i32)| {
        let leap = f64::from((to.1 - from.1).abs());
        f64::from(to.0 - from.0) * seconds / f64::from(TICKS) >= crate::heard::needed(leap)
    };
    let mut played = std::collections::BTreeMap::<i32, (i32, i32)>::new();
    let mut ends = std::collections::BTreeSet::new();
    for &(a, b, p) in &lead.instrumental {
        let (start, end) = (tick(a), tick(b));
        let near = || busy.iter().filter(|&&(s, e)| s < end + TICKS && e > start - TICKS);
        // The line goes on until the singer is back.
        let goes_on = || {
            let before = played
                .range(..start)
                .next_back()
                .is_some_and(|(s, n)| start - s <= TICKS && in_time((*s, n.1), (start, p)));
            let is_silent = lead.stops.iter().any(|s| s.0 < b && a < s.1);
            before && !is_silent && near().all(|&(s, _)| s >= end && s > start && in_time((start, p), (s, notes[&s].1)))
        };
        let is_end = near().next().is_some();
        if !is_end || goes_on() {
            if is_end && !played.contains_key(&start) {
                ends.insert(start);
            }
            played.entry(start).or_insert((end.max(start + SIXTEENTH), p));
        }
    }
    join_repeats(&mut played, lead, beats);
    notes.extend(played);
    ends.retain(|start| notes.contains_key(start));
    let silent: Vec<_> = lead.stops.iter().map(|s| (tick(s.0), tick(s.1))).collect();
    end_alike(&mut notes, &mut ends, &silent);
    let others = notes.iter().filter(|(start, _)| !ends.contains(start));
    let median = crate::quantize::median(others.map(|(_, &(_, p))| p as f64).collect());
    let shift = 12 * ((67.0 - median) / 12.0).ceil().max(0.0) as i32;
    let mut ordered = notes.into_iter().peekable();
    let mut line = vec![];
    while let Some((start, (end, pitch))) = ordered.next() {
        let stop = ordered.peek().map_or(end, |(next, _)| end.min(*next));
        line.push(crate::note::Note {
            start,
            duration: stop - start,
            pitch: pitch + shift,
            velocity: 96,
            onset: 0.0,
        });
    }
    (line, ends)
}

pub fn sung_tune(
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    notes: &[crate::note::Note],
    beats: &[f64],
) -> Option<crate::arrange::Tune> {
    let pitches: std::collections::BTreeMap<_, _> = lead
        .vocal
        .iter()
        .map(|&(a, _, p)| (rounded(a, beats, SIXTEENTH), p))
        .collect();
    let mut counts = std::collections::BTreeMap::new();
    let mut octaves = vec![];
    for &n in notes {
        if let Some(p) = pitches.get(&n.start)
            && (n.pitch - p) % 12 == 0
        {
            *counts.entry(n.pitch - p).or_insert(0) += 1;
            octaves.push((n, n.pitch - p));
        }
    }
    let (moved, _) = counts.into_iter().max_by_key(|&(by, count)| (count, by))?;
    let mut tune = crate::arrange::Tune::default();
    for (n, by) in octaves {
        if by == moved {
            tune.notes.push(n);
        }
    }
    tune.notes.sort_by_key(|n| n.start);
    for n in &tune.notes {
        if let Some((_, end)) = tune.spans.last_mut()
            && n.start - *end <= 2 * TICKS
        {
            *end = n.start + n.duration;
        } else {
            tune.spans.push((n.start, n.start + n.duration));
        }
    }
    Some(tune)
}

/// What the right hand can play of the fills between the lines of the tune.
pub(crate) fn fills(
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    beats: &[f64],
    line: &[crate::note::Note],
) -> Vec<crate::note::Note> {
    /// Below, the left hand plays the chord already. Above, it is mostly bells and noise.
    const RANGE: std::ops::RangeInclusive<i32> = 58..=91;
    const MOST: usize = 3;
    /// How much softer than the loudest beside it a single note is only a part of the sound. In recordings of pianists,
    /// one in fourteen of such notes is played, and half of the others.
    const SOFTER: i32 = 15;
    let mut groups = std::collections::BTreeMap::<i32, Vec<(i32, i32, i32)>>::new();
    let mut heard = vec![];
    for n in lead.fills.iter().filter(|n| RANGE.contains(&n.pitch)) {
        let start = rounded(n.onset, beats, SIXTEENTH);
        heard.push((start, n.velocity));
        let sung = line.iter().any(|m| (m.start..m.start + m.duration).contains(&start));
        if !sung {
            groups
                .entry(start)
                .or_default()
                .push((n.pitch, rounded(n.offset, beats, SIXTEENTH), n.velocity));
        }
    }
    for group in groups.values_mut() {
        group.sort_unstable_by(|a, b| b.cmp(a));
        group.dedup_by_key(|n| n.0);
    }
    groups.retain(|start, group| {
        let near = heard.iter().filter(|h| (h.0 - start).abs() <= 2 * TICKS);
        let loudest = near.map(|h| h.1).max().unwrap_or(0);
        group.len() > 1 || loudest - group[0].2 < SOFTER
    });
    // The quietest go first.
    let mut quietest: Vec<_> = groups.iter().map(|(start, g)| (g[0].2, *start)).collect();
    quietest.sort_unstable();
    for (_, start) in quietest {
        let top = groups[&start][0].0;
        let beside = [groups.range(..start).next_back(), groups.range(start + 1..).next()]
            .map(|other| other.map(|(s, g)| ((s - start).abs(), (g[0].0 - top).abs())));
        let is_alone = beside.iter().all(|other| other.is_none_or(|(ticks, _)| ticks > TICKS));
        // Bells between the notes of a line would have the hand jump to and fro.
        let is_bell = beside
            .iter()
            .all(|other| other.is_some_and(|(ticks, steps)| ticks < TICKS && steps > 12));
        if is_bell || is_alone && groups[&start].len() == 1 {
            groups.remove(&start);
        }
    }
    let starts: Vec<_> = groups.keys().copied().collect();
    let mut notes = vec![];
    for (start, group) in groups {
        let next = starts[starts.partition_point(|s| *s <= start)..].first();
        let tune = line.get(line.partition_point(|n| n.start < start)).map(|n| n.start);
        let until = next.copied().into_iter().chain(tune).min().unwrap_or(i32::MAX);
        let (top, end, _) = group[0];
        // A stab is heard as shorter than it is meant.
        let duration = (end - start).max(HALF).min(until - start);
        // The hand cannot hold a chord far below its top note, but the chord belongs to the sound.
        let raised = |p: i32| p + 12 * ((top - 12 - p).max(0) + 11).div_euclid(12);
        let mut under: Vec<_> = group[1..].iter().map(|n| raised(n.0)).filter(|p| *p < top).collect();
        under.sort_unstable_by(|a, b| b.cmp(a));
        under.dedup();
        under.truncate(MOST - 1);
        for (pitch, velocity) in std::iter::once((top, 84)).chain(under.into_iter().map(|p| (p, 74))) {
            notes.push(crate::note::Note {
                start,
                duration,
                pitch,
                velocity,
                onset: 0.0,
            });
        }
    }
    notes
}

/// Where a line of the tune returns over the same chords, the band mostly plays the same after it, but not all of it is
/// heard each time.
pub(crate) fn as_heard_best(
    fills: &[crate::note::Note],
    bars: &[crate::note::Bar],
    line: &[crate::note::Note],
    spans: &[Span<'_>],
) -> Vec<crate::note::Note> {
    let inside = |notes: &[crate::note::Note], bar: crate::note::Bar| -> Vec<crate::note::Note> {
        let own = notes
            .iter()
            .filter(|n| (bar.start..bar.start + bar.beats * TICKS).contains(&n.start));
        own.map(|n| crate::note::Note {
            start: n.start - bar.start,
            ..*n
        })
        .collect()
    };
    let starts =
        |notes: &[crate::note::Note]| -> std::collections::BTreeSet<i32> { notes.iter().map(|n| n.start).collect() };
    let chords = |bar: crate::note::Bar| -> Vec<(i32, &[i32])> {
        let end = bar.start + bar.beats * TICKS;
        let own = spans.iter().filter(|s| s.0 < end && s.1 > bar.start);
        own.map(|s| (s.0.max(bar.start) - bar.start, s.2.tones.as_slice()))
            .collect()
    };
    let mut alike = std::collections::BTreeMap::<_, Vec<_>>::new();
    for &bar in bars {
        let tune: Vec<_> = inside(line, bar).iter().map(|n| (n.start, n.pitch)).collect();
        alike
            .entry((bar.beats, tune, chords(bar)))
            .or_default()
            .push((bar, inside(fills, bar)));
    }
    let mut notes = vec![];
    for ((_, tune, _), group) in alike {
        for (bar, own) in &group {
            let best = group
                .iter()
                .map(|(_, heard)| heard)
                .filter(|heard| !tune.is_empty() && !starts(heard).is_disjoint(&starts(own)))
                .max_by_key(|heard| (starts(heard).len(), heard.len(), *heard == own))
                .unwrap_or(own);
            notes.extend(best.iter().map(|n| crate::note::Note {
                start: n.start + bar.start,
                ..*n
            }));
        }
    }
    notes.sort_by_key(|n| (n.start, n.pitch));
    notes
}

/// Leaves out a fill from which the right hand does not reach the top of what it plays next.
fn leave_in_time(notes: &mut Notes, fills: &[crate::note::Note], seconds: f64) {
    for (start, group) in crate::note::group_by_start(fills) {
        let top = |start: i32| {
            notes
                .range((start, MIDDLE)..=(start, i32::MAX))
                .next_back()
                .map(|n| n.0.1)
        };
        let next = notes.range((start + 1, 0)..).map(|n| n.0).find(|k| k.1 >= MIDDLE);
        let is_late = next.is_some_and(|&(next, _)| {
            let time = f64::from(next - start) * seconds / f64::from(TICKS);
            let leap = top(start).zip(top(next)).map_or(0, |(a, b)| (a - b).abs());
            f64::from(leap) > crate::playability::furthest(time)
        });
        if is_late {
            notes.retain(|k, _| k.0 != start || group.iter().all(|n| n.pitch != k.1));
        }
    }
}

fn voicing(tones: impl Iterator<Item = i32>, low: i32) -> Vec<i32> {
    let mut pitches: Vec<_> = tones.map(|t| above(t, low)).collect();
    pitches.sort();
    pitches.truncate(3);
    pitches
}

pub(crate) type Span<'a> = (i32, i32, &'a crate::lead::ChordSpan);

pub(crate) fn spans<'a>(lead: &'a crate::lead::Lead<impl crate::lead::Loudness>, beats: &[f64]) -> Vec<Span<'a>> {
    let place = |time| rounded(time, beats, HALF);
    lead.chords.iter().map(|c| (place(c.start), place(c.end), c)).collect()
}

/// What the right hand reaches while its little finger holds a note. An octave would keep the hand stretched.
fn below(held: &crate::note::Note) -> std::ops::RangeInclusive<i32> {
    MIDDLE.max(held.pitch - 9)..=held.pitch - 3
}

/// What the right hand plays of a chord that it has to itself, or under a note that it holds.
fn under(held: Option<&crate::note::Note>, chord: &crate::lead::ChordSpan) -> Vec<i32> {
    let alone = voicing(chord.tones.iter().copied(), 62);
    let Some(held) = held else { return alone };
    let near = |tones: &[i32]| -> Vec<i32> {
        let is_in = |p: &i32| tones.iter().any(|t| (p - t) % 12 == 0);
        below(held).filter(is_in).collect()
    };
    // The same tones, or others of the chord where only one of them is in reach.
    let same = near(&alone);
    let found = if same.len() > 1 { same } else { near(&chord.tones) };
    if found.is_empty() { alone } else { found }
}

/// Whether a note is held into bars without the tune and is more than an octave above a chord there. All chords under
/// it are then played closer to it, so that the hand does not jump between them.
fn is_far_above(held: &crate::note::Note, bars: &[crate::note::Bar], chords: &[Span<'_>]) -> bool {
    let next = bars.partition_point(|b| b.start <= held.start);
    let from = bars.get(next).map_or(i32::MAX, |b| b.start);
    let inside = |s: &&Span| s.0 < s.1 && s.0 < held.start + held.duration && from < s.1;
    chords
        .iter()
        .filter(inside)
        .any(|s| under(None, s.2)[0] < held.pitch - 12)
}

struct Style<'a> {
    /// From 0, for the quiet passages of a song, to 2.
    energy: usize,
    /// Between the notes of a broken chord.
    step: i32,
    /// What the band plays in this bar.
    heard: &'a crate::heard::Part,
    /// What the left hand plays.
    left: &'a [crate::note::Note],
    /// Those of the whole song.
    chords: &'a [Span<'a>],
    /// A note of the tune from before this bar, if the hand has to stay close to it.
    held: Option<crate::note::Note>,
}

/// `sounding_until` is where the last note of the melody before this bar ends.
fn accompany(
    bar: crate::note::Bar,
    melody: &[crate::note::Note],
    fills: &[crate::note::Note],
    sounding_until: i32,
    spans: &[Span<'_>],
    style: &Style<'_>,
) -> Vec<crate::note::Note> {
    let &Style { energy, step, .. } = style;
    let stop = bar.start + bar.beats * TICKS;
    let mut notes = vec![];
    let mut play = |start, duration, pitch, velocity| {
        notes.push(crate::note::Note {
            start,
            duration,
            pitch,
            velocity,
            onset: 0.0,
        })
    };
    let mut fills = fills.to_vec();
    // How long a chord of the right hand can last before the next fill, if there is not a fill in its place. One note
    // heard as the harmony begins, or right after, does not stand for the chord.
    let mut free = |start: i32, length: i32| {
        if fills.iter().filter(|n| n.start == start).count() >= 2 {
            return None;
        }
        fills.retain(|n| !(start..start + HALF).contains(&n.start));
        let next = fills.iter().map(|n| n.start).find(|s| *s > start);
        Some(next.map_or(length, |next| length.min(next - start)))
    };
    for n in melody {
        play(n.start, n.duration, n.pitch, n.velocity);
        if (n.start - bar.start) % (2 * TICKS) != 0 && n.duration < TICKS {
            continue;
        }
        if let Some((_, _, c)) = spans.iter().find(|&&(a, b, _)| a <= n.start && n.start < b) {
            let count = energy.max(1) + usize::from(n.duration >= 2 * TICKS);
            // Loud passages have their long notes in octaves, with less of the chord in between. The hand needs time to
            // open and close, and `step` is longer in fast songs.
            let octave = (energy == 2 && n.duration >= TICKS + step - HALF && n.pitch >= 70).then_some(n.pitch - 12);
            // Doubled once more below, it would fall to the left hand, far from the bass.
            let is_free = |p: &i32| style.left.iter().all(|m| (m.start, m.pitch + 12) != (n.start, *p));
            let octave = octave.filter(is_free);
            // A second above the lower note of an octave ties the hand up.
            let under = |is_in: &dyn Fn(i32) -> bool| -> Vec<i32> {
                let within = (n.pitch - 12..=n.pitch - 3).rev().filter(&is_free);
                within
                    .filter(|p| *p >= 58 && is_in(p.rem_euclid(12)) && octave.is_none_or(|o| p - o > 2))
                    .take(count - usize::from(octave.is_some()))
                    .collect()
            };
            let heard = style.heard.struck(n.start - bar.start);
            // The tune an octave lower is no harmony, and the hand would have to open for it.
            let is_heard =
                |tone: i32| tone != n.pitch.rem_euclid(12) && heard.iter().any(|m| m.pitch.rem_euclid(12) == tone);
            let mut tones = under(&|tone| c.tones.contains(&tone) && is_heard(tone));
            if tones.is_empty() {
                tones = under(&|tone| c.tones.contains(&tone));
            }
            for p in tones {
                // The singer may hold the note into a chord that does not have this tone.
                let tone = p.rem_euclid(12);
                let is_foreign = |s: &&Span| !s.2.tones.contains(&tone) && s.2.bass != tone && p + 12 != n.pitch;
                let inside = |s: &&Span| (n.start + 1..n.start + n.duration).contains(&s.0) && s.0 < s.1;
                let ends = style.chords.iter().filter(inside).find(is_foreign);
                play(n.start, ends.map_or(n.duration, |s| s.0 - n.start), p, 76);
            }
            if let Some(p) = octave {
                play(n.start, n.duration, p, 76);
            }
        }
    }
    // Where the tune rests as the harmony begins, the right hand has the chord to itself.
    for &(a, b, c) in spans {
        let start = a.max(bar.start);
        let next = melody.partition_point(|n| n.start < start);
        let until = next
            .checked_sub(1)
            .map_or(sounding_until, |i| melody[i].start + melody[i].duration);
        let Some(following) = melody.get(next) else { continue };
        let length = (following.start.min(b) - start).min(2 * TICKS);
        if start >= stop || until > start || length < HALF {
            continue;
        }
        let Some(length) = free(start, length) else { continue };
        let count = if length < TICKS { 2 } else { 3 };
        for p in (following.pitch - 12..=following.pitch)
            .rev()
            .filter(|p| *p >= 58 && c.tones.contains(&p.rem_euclid(12)))
            .take(count)
        {
            play(start, length, p, 74);
        }
    }
    if melody.is_empty() {
        let high = style.heard.high(bar.start);
        for &(a, b, c) in spans {
            let start = a.max(bar.start);
            let end = b.min(stop);
            if end <= start {
                continue;
            }
            // What the instruments strike together there, or else the chord once.
            let mut times: Vec<i32> = vec![];
            for group in high.chunk_by(|a, b| a.start == b.start).filter(|g| g.len() > 1) {
                let at = group[0].start;
                if (start..end).contains(&at) && times.last().is_none_or(|last| at - last >= step) {
                    times.push(at);
                }
            }
            if times.is_empty() {
                times.push(start);
            }
            for (i, &at) in times.iter().enumerate() {
                let next = times.get(i + 1).copied().unwrap_or(end);
                let Some(length) = free(at, TICKS.min(next - at)) else {
                    continue;
                };
                let held = style.held.filter(|h| at < h.start + h.duration);
                for p in under(held.as_ref(), c) {
                    play(at, length, p, 78);
                }
            }
        }
    }
    for n in fills.iter().chain(style.left) {
        play(n.start, n.duration, n.pitch, n.velocity);
    }
    notes
}

/// By start and pitch.
type Notes = std::collections::BTreeMap<(i32, i32), crate::note::Note>;

struct Song<'a> {
    bars: &'a [crate::note::Bar],
    /// For each bar, as in `Style`.
    energies: &'a [usize],
    spans: &'a [Span<'a>],
    fills: &'a [crate::note::Note],
    /// What the instruments play in the range of the right hand.
    heard: &'a [crate::note::Note],
    silent: &'a [(i32, i32)],
    /// As in `Style`. The hand needs this long to get ready for the next note of the tune.
    step: i32,
    /// Seconds from beat to beat.
    tempo: f64,
}

impl Song<'_> {
    fn bar(&self, at: i32) -> usize {
        self.bars.partition_point(|b| b.start <= at).saturating_sub(1)
    }

    fn chord(&self, at: i32) -> Option<&crate::lead::ChordSpan> {
        self.spans.iter().find(|&&(a, b, _)| a <= at && at < b).map(|s| s.2)
    }

    fn is_silent(&self, at: i32) -> bool {
        self.silent.iter().any(|&(a, b)| (a..b).contains(&at))
    }

    fn next_silence(&self, at: i32) -> i32 {
        self.silent
            .iter()
            .map(|s| s.0)
            .filter(|a| *a > at)
            .min()
            .unwrap_or(i32::MAX)
    }
}

/// The fingers that struck the chord under a note of the tune are needed again.
fn make_room(notes: &mut Notes, held: &crate::note::Note, begin: i32) {
    for (_, n) in notes.range_mut((held.start, MIDDLE)..(held.start, held.pitch)) {
        n.duration = n.duration.min(begin - held.start);
    }
}

/// Those of the heard notes that the right hand reaches below a note of the tune.
fn reached(song: &Song<'_>, held: &crate::note::Note, until: i32, range: std::ops::RangeInclusive<i32>) -> Notes {
    const MOST: usize = 2;
    let mut found = Notes::new();
    let mut before = held.start;
    for group in song
        .heard
        .iter()
        .filter(|n| held.start < n.start && n.start + song.step <= until && !song.is_silent(n.start))
        .collect::<Vec<_>>()
        .chunk_by(|a, b| a.start == b.start)
    {
        let start = group[0].start;
        if start - before < song.step {
            continue;
        }
        let lowered = |p: i32| p - 12 * (p - range.end() + 11).div_euclid(12).max(0);
        let mut pitches: Vec<i32> = group
            .iter()
            .map(|n| lowered(n.pitch))
            .filter(|p| range.contains(p))
            .collect();
        pitches.sort_unstable_by(|a, b| b.cmp(a));
        pitches.dedup();
        pitches.truncate(MOST);
        for pitch in pitches {
            before = start;
            let note = crate::note::Note {
                start,
                duration: TICKS.min(until - start).min(song.next_silence(start) - start),
                pitch,
                velocity: 72,
                onset: 0.0,
            };
            found.insert((start, pitch), note);
        }
    }
    let starts: Vec<i32> = found.keys().map(|k| k.0).collect();
    for n in found.values_mut() {
        let next = starts[starts.partition_point(|s| *s <= n.start)..].first();
        n.duration = n.duration.min(next.map_or(i32::MAX, |next| next - n.start));
    }
    found
}

/// A piano cannot swell on a held note as a singer does, so the right hand goes on below it.
fn move_under_held_notes(notes: &mut Notes, line: &[crate::note::Note], song: &Song<'_>) {
    /// Seconds from a note of the tune to the next. A string sounds as long in a fast song as in a slow one.
    const LONG: f64 = 1.2;
    const LONGEST: i32 = 4 * TICKS;
    for (i, held) in line.iter().enumerate() {
        let bar = song.bar(held.start);
        let next = line.get(i + 1).map_or(i32::MAX, |n| n.start);
        if next - held.start < TICKS || held.pitch <= MIDDLE {
            continue;
        }
        // Bars without the tune have an accompaniment of their own.
        let has_tune = |bar: usize| {
            song.bars.get(bar).is_some_and(|b| {
                let inside = b.start..b.start + b.beats * TICKS;
                line.iter().any(|n| inside.contains(&n.start))
            })
        };
        let last = (bar..).take_while(|b| *b == bar || has_tune(*b)).last().unwrap_or(bar);
        let until = next
            .min(held.start + LONGEST)
            .min(song.bars[last].start + song.bars[last].beats * TICKS);
        if song.fills.iter().any(|n| (held.start..until).contains(&n.start)) {
            continue;
        }
        let range = below(held);
        let mut heard = reached(song, held, until, range.clone());
        heard.retain(|k, _| notes.range((k.0, MIDDLE)..(k.0, i32::MAX)).next().is_none());
        if let Some((&(begin, _), _)) = heard.first_key_value() {
            make_room(notes, held, begin);
            notes.extend(heard);
            continue;
        }
        if f64::from(next - held.start) / f64::from(TICKS) * song.tempo < LONG {
            continue;
        }
        let first = (held.start + HALF + HALF - 1).div_euclid(HALF) * HALF;
        let is_low = |at: i32| notes.range((at, 0)..(at, MIDDLE)).next().is_some();
        let is_high = |at: i32| notes.range((at, MIDDLE)..(at, i32::MAX)).next().is_some();
        let free: Vec<i32> = (first..until)
            .step_by(HALF as usize)
            .filter(|&at| at + song.step <= next && !is_high(at) && !song.is_silent(at))
            .collect();
        // It answers the left hand where that leaves room, and goes along with its beats where it does not.
        let mut times: Vec<i32> = free.iter().copied().filter(|&at| !is_low(at)).collect();
        if times.is_empty() && song.energies[bar] > 0 {
            times = free.into_iter().filter(|at| at % TICKS == 0).collect();
        }
        let Some(&begin) = times.first() else { continue };
        let mut before = held.pitch - 2;
        let mut falls = true;
        let mut moved = vec![];
        for (k, &at) in times.iter().enumerate() {
            let Some(chord) = song.chord(at) else { continue };
            let tones = range.clone().filter(|p| chord.tones.contains(&p.rem_euclid(12)));
            let (below, over): (Vec<_>, Vec<_>) = tones.filter(|p| *p != before).partition(|p| *p < before);
            let pitch = match (below.last(), over.first()) {
                (Some(p), _) if falls => *p,
                (_, Some(p)) => {
                    falls = false;
                    *p
                }
                (Some(p), None) => {
                    falls = true;
                    *p
                }
                (None, None) => continue,
            };
            before = pitch;
            let end = times
                .get(k + 1)
                .copied()
                .unwrap_or(until)
                .min(at + TICKS)
                .min(song.next_silence(at));
            moved.push(crate::note::Note {
                start: at,
                duration: end - at,
                pitch,
                velocity: 72,
                onset: 0.0,
            });
        }
        make_room(notes, held, begin);
        notes.extend(moved.into_iter().map(|n| ((n.start, n.pitch), n)));
    }
}

/// Where the tune rests between two of its notes.
struct Gap {
    from: i32,
    to: i32,
    /// The pitch that the tune goes on with.
    next: i32,
    /// What the band plays there is a part of the song, and not only its sound.
    is_answer: bool,
}

/// `fills` are those that were heard in each place.
fn gaps(line: &[crate::note::Note], fills: &[crate::note::Note]) -> Vec<Gap> {
    type Events = std::collections::BTreeSet<(i32, i32)>;
    const BEFORE: i32 = 8 * TICKS;
    /// A longer one is an interlude, and there the band has the tune.
    const LONGEST: i32 = 8 * TICKS;
    let events = |notes: &[crate::note::Note], at: i32| -> Events {
        notes.iter().map(|n| (n.start - at, n.pitch.rem_euclid(12))).collect()
    };
    let is_like = |a: &Events, b: &Events| !a.is_empty() && 4 * a.intersection(b).count() >= a.len() + b.len();
    let tops: Vec<_> = fills
        .chunk_by(|a, b| a.start == b.start)
        .filter_map(|g| g.iter().max_by_key(|n| n.pitch).copied())
        .collect();
    let heard: Vec<(Events, Events)> = line
        .windows(2)
        .map(|w| {
            let at = w[0].start;
            let inside = |from: i32, to: i32, notes: &[crate::note::Note]| {
                let first = notes.partition_point(|n| n.start < from);
                events(&notes[first..notes.partition_point(|n| n.start < to)], at)
            };
            (inside(at - BEFORE, at + 1, line), inside(at, w[1].start, &tops))
        })
        .collect();
    let is_line = |own: &Events| {
        let tones: std::collections::BTreeSet<i32> = own.iter().map(|e| e.1).collect();
        own.len() > 2 && tones.len() > 1
    };
    let comes_back = |i: usize| {
        let same: Vec<_> = heard
            .iter()
            .filter(|(before, own)| is_line(own) && is_like(before, &heard[i].0))
            .collect();
        (1..same.len()).any(|k| same[..k].iter().any(|other| is_like(&other.1, &same[k].1)))
    };
    line.windows(2)
        .enumerate()
        .map(|(i, w)| {
            let from = w[0].start + w[0].duration;
            Gap {
                from,
                to: w[1].start,
                next: w[1].pitch,
                is_answer: w[1].start - from > LONGEST || !heard[i].1.is_empty() && comes_back(i),
            }
        })
        .filter(|g| g.to > g.from)
        .collect()
}

/// Leaves out what makes a score full of notes without being missed: all but the top of what the band plays between the
/// lines of the tune, and chords under its short notes.
fn thin_sides(notes: &mut Notes, line: &[crate::note::Note], fills: &[crate::note::Note]) {
    let tune: std::collections::BTreeMap<i32, &crate::note::Note> = line.iter().map(|n| (n.start, n)).collect();
    let mut tops = std::collections::BTreeMap::new();
    for n in fills {
        let top = tops.entry(n.start).or_insert(n.pitch);
        *top = n.pitch.max(*top);
    }
    notes.retain(|(start, pitch), _| match tune.get(start) {
        Some(n) => n.pitch == *pitch || n.duration >= TICKS,
        None => tops.get(start).is_none_or(|top| top == pitch),
    });
}

/// Gives the right hand a held chord on the beat where the tune rests and the band only fills the time. An answer to
/// the singer stays, as one line.
fn plain_gaps(notes: &mut Notes, gaps: &[Gap], fills: &[crate::note::Note], song: &Song<'_>) {
    for gap in gaps {
        let filled: Vec<i32> = fills
            .iter()
            .map(|n| n.start)
            .filter(|s| (gap.from..gap.to).contains(s))
            .collect();
        let inside: Vec<(i32, i32)> = notes.range((gap.from, 0)..(gap.to, 0)).map(|n| *n.0).collect();
        let Some(&first) = filled.first() else {
            // The upper one is what leads to the tune.
            for (start, pitch) in inside {
                if notes.contains_key(&(start, pitch + 1)) {
                    notes.remove(&(start, pitch));
                }
            }
            continue;
        };
        if gap.is_answer {
            for key in inside.iter().filter(|k| k.0 > first && !filled.contains(&k.0)) {
                notes.remove(key);
            }
            continue;
        }
        for key in &inside {
            notes.remove(key);
        }
        let begins = |at: &i32| song.bars.iter().any(|b| b.start == *at) || song.spans.iter().any(|s| s.0 == *at);
        let on_beat = (gap.from + TICKS - 1).div_euclid(TICKS) * TICKS;
        let times: Vec<i32> = (on_beat..=gap.to - HALF)
            .step_by(TICKS as usize)
            .filter(|at| (*at == on_beat || begins(at)) && !song.is_silent(*at))
            .collect();
        for (i, &at) in times.iter().enumerate() {
            let Some(chord) = song.chord(at) else { continue };
            let until = times.get(i + 1).copied().unwrap_or(gap.to).min(song.next_silence(at));
            let is_in = |p: &i32| chord.tones.contains(&p.rem_euclid(12));
            let mut pitches: Vec<i32> = vec![];
            for p in (MIDDLE.max(gap.next - 12)..=gap.next).rev().filter(is_in) {
                if pitches.len() < 2 && pitches.iter().all(|q| q - p > 1) {
                    pitches.push(p);
                }
            }
            for pitch in pitches {
                let note = crate::note::Note {
                    start: at,
                    duration: until - at,
                    pitch,
                    velocity: 74,
                    onset: 0.0,
                };
                notes.insert((at, pitch), note);
            }
        }
    }
}

/// Plays the accompaniment as far below the tune as the band is below the singer.
pub(crate) fn balance<T: crate::lead::Loudness>(
    notes: &mut [crate::note::Note],
    lead: &crate::lead::Lead<T>,
    bars: &[crate::note::Bar],
    line: &[crate::note::Note],
    fills: &[crate::note::Note],
    last_chord: i32,
) {
    /// In decibels. Two hands of accompaniment are together as loud as one line, even where a band is louder than its
    /// singer. With more than the most, the harmony is lost.
    const LEAST: f64 = 4.0;
    const MOST: f64 = 10.0;
    /// Synthesizers play a note with a tenth of the velocity this many decibels quieter.
    const TENTH: f64 = 40.0;
    let tune: std::collections::BTreeSet<_> = line.iter().map(|n| (n.start, n.pitch)).collect();
    let filled: std::collections::BTreeSet<_> = fills.iter().map(|n| n.start).collect();
    let decibels = |levels: &[T]| {
        let level: f64 = if levels.is_empty() { 0.0 } else { T::mean(levels).into() };
        20.0 * level.max(1e-5).log10()
    };
    let within = |levels: &'_ [T], from: i32, to: i32| {
        let at = |tick: i32| ((tick / TICKS).max(0) as usize).min(levels.len());
        decibels(&levels[at(from)..at(to)])
    };
    let is_sung = !lead.vocal.is_empty();
    let last_note = line.last().filter(|n| {
        let until = n.start + n.duration;
        let bar = bars.iter().find(|b| until <= b.start + b.beats * TICKS);
        bar.is_some_and(|b| last_chord <= b.start + b.beats * TICKS)
    });
    // The last chord is the end of the tune and not louder than what it closes.
    let closes = last_note.map_or(i32::MAX, |n| n.start);
    for (i, bar) in bars.iter().enumerate() {
        let end = bar.start + bar.beats * TICKS;
        // The singer is as present in a bar of rest between two lines as in the lines.
        let near = &bars[i.saturating_sub(1)..(i + 2).min(bars.len())];
        let voice = near
            .iter()
            .map(|b| within(&lead.voice, b.start, b.start + b.beats * TICKS))
            .fold(f64::MIN, f64::max);
        let above = |from: i32, to: i32| {
            if is_sung {
                voice - within(&lead.backing, from, to)
            } else {
                0.0
            }
        };
        let whole = above(bar.start, end).min(MOST);
        let first = notes.partition_point(|n| n.start < bar.start);
        let last = notes.partition_point(|n| n.start < end);
        for n in &mut notes[first..last] {
            if tune.contains(&(n.start, n.pitch)) {
                continue;
            }
            let beat = n.start / TICKS * TICKS;
            let has_tune = end > closes
                || line
                    .iter()
                    .any(|m| m.start < beat + TICKS && m.start + m.duration > beat);
            let quieter = if filled.contains(&n.start) {
                above(beat, beat + TICKS).clamp(0.0, MOST)
            } else {
                // Where the tune rests, the band is what is listened to.
                whole.max(if has_tune { LEAST } else { 0.0 })
            };
            n.velocity = (f64::from(n.velocity) * 10_f64.powf(-quieter / TENTH)).round() as i32;
        }
    }
}

/// Where a recording has died away, in ticks. Its last chord rings on until then.
fn ending(loudness: &[impl crate::lead::Loudness]) -> i32 {
    /// A tenth of the usual level, which is 20 decibels.
    const FAINT: f64 = 0.1;
    let levels: Vec<f64> = loudness.iter().map(|l| (*l).into()).collect();
    let usual = crate::quantize::median(levels.clone());
    levels
        .iter()
        .rposition(|l| *l >= FAINT * usual)
        .map_or(i32::MAX, |last| (last as i32 + 1) * TICKS)
}

/// Adds the bass that comes after each stop. Where no chord is known, it is the lowest note there.
fn with_basses(stops: &[(i32, i32)], spans: &[Span<'_>], fills: &[crate::note::Note]) -> Vec<(i32, i32, Option<i32>)> {
    let known = |at: i32| {
        spans
            .iter()
            .find(|(a, b, _)| *a <= at && at < *b)
            .map(|(_, _, c)| c.bass)
    };
    let lowest = |at: i32| fills.iter().find(|n| n.start == at).map(|n| n.pitch % 12);
    stops
        .iter()
        .map(|&(from, to)| (from, to, known(to).or_else(|| lowest(to))))
        .collect()
}

/// Nothing but the tune is played while the band is silent, and one low note marks where it comes back.
fn with_stops(
    mut notes: Vec<crate::note::Note>,
    bar: crate::note::Bar,
    melody: &[crate::note::Note],
    stops: &[(i32, i32, Option<i32>)],
) -> Vec<crate::note::Note> {
    let is_tune = |n: &crate::note::Note| melody.iter().any(|m| (m.start, m.pitch) == (n.start, n.pitch));
    let end = bar.start + bar.beats * TICKS;
    for &(from, to, bass) in stops {
        notes.retain(|n| is_tune(n) || !(from..to).contains(&n.start));
        // Even the end of a sung note is only a guess, and the silence is not.
        for n in notes.iter_mut().filter(|n| n.start < from) {
            n.duration = n.duration.min(from - n.start);
        }
        // At the start of a bar the accompaniment begins with its bass anyway.
        if bar.start < to && to < end {
            let again = to..(to + TICKS).min(end);
            notes.retain(|n| is_tune(n) || n.pitch >= 58 || !again.contains(&n.start));
            let Some(bass) = bass.map(|bass| above(bass, 36)) else {
                continue;
            };
            notes.extend([bass, bass + 12].map(|pitch| crate::note::Note {
                start: to,
                duration: again.end - to,
                pitch,
                velocity: 84,
                onset: 0.0,
            }));
        }
    }
    notes
}

pub fn compose<T: crate::lead::Loudness>(lead: &crate::lead::Lead<T>) -> Option<crate::quantize::Quantized> {
    let beats = crate::lead::edges(&lead.beats)?;
    if lead.chords.iter().any(|c| c.tones.len() < 2) || lead.loudness.len() < lead.beats.len() {
        return None;
    }
    let mut starts = vec![0, beats.len() - 1];
    for &d in &lead.downbeats {
        starts.push((0..beats.len()).min_by(|&a, &b| (beats[a] - d).abs().total_cmp(&(beats[b] - d).abs()))?);
    }
    starts.sort();
    starts.dedup();
    let bars: Vec<_> = starts
        .windows(2)
        .map(|w| crate::note::Bar {
            start: w[0] as i32 * TICKS,
            beats: (w[1] - w[0]) as i32,
        })
        .collect();
    let tempo = crate::quantize::interval(&beats);
    let resolved = if tempo < FAST { HALF } else { SIXTEENTH };
    let (mut line, ends) = melody(lead, &beats);
    let spans = spans(lead, &beats);
    let played = fills(lead, &beats, &line);
    let mut between = as_heard_best(&played, &bars, &line, &spans);
    let mut band = lead.band.clone();
    let mut closes = i32::MAX;
    let mut slowing = vec![];
    // The last chord rings on under what is played alone.
    if let Some(free) = crate::free::ending(lead, &beats, &bars, resolved) {
        band.others.retain(|n| n.onset <= free.struck);
        closes = free.closes + 1;
        if let Some(run) = free.run {
            line.retain(|n| n.start < closes);
            between.retain(|n| n.start < closes);
            for n in &mut line {
                n.duration = n.duration.min(run.notes[0].start - n.start);
            }
            line.extend(run.notes);
            slowing = run.slowing;
        }
    }
    // The hands play the same wherever the tune returns, and how an instrument ends its line is not always heard.
    let returning: Vec<_> = line.iter().filter(|n| !ends.contains(&n.start)).copied().collect();
    let faint = ending(&lead.loudness);
    // The last chord may be struck in the beat that dies away.
    let last = lead.stops.iter().map(|s| after(s.0, &beats));
    let ending = last
        .filter(|from| (faint..=faint + TICKS).contains(from))
        .min()
        .unwrap_or(faint)
        .min(closes);
    let stops: Vec<_> = lead
        .stops
        .iter()
        .map(|&(a, b)| {
            // A sound dies away after it is let go, so a silence that begins right after a stroke leaves the stroke alone.
            let (from, to) = (after(a, &beats), rounded(b, &beats, HALF));
            // The eighth in the middle of a short silence is all there is of it.
            let is_inside = f64::from(from + HALF / 4) < crate::quantize::ticks(b, &beats);
            (from, if is_inside { to.max(from + HALF) } else { to })
        })
        .filter(|(a, b)| b - a >= HALF && *b < ending)
        .collect();
    let stops = with_basses(&stops, &spans, &between);
    let mut members = std::collections::BTreeMap::<_, Vec<_>>::new();
    let mut sections = vec![];
    let mut counts = std::collections::BTreeMap::new();
    for &bar in &bars {
        let middle = beats[(bar.start / TICKS + bar.beats / 2) as usize];
        let section = lead
            .sections
            .iter()
            .position(|&(a, b, _)| a <= middle && middle < b)
            .unwrap_or(lead.sections.len().saturating_sub(1));
        members.entry(section).or_default().push(bar);
        sections.push(section);
        *counts.entry(bar.beats).or_insert(0) += 1;
    }
    let meter = bars.iter().min_by_key(|b| -counts[&b.beats])?.beats;
    let mut loud = std::collections::BTreeMap::new();
    for (s, group) in members {
        let levels: Vec<_> = group
            .iter()
            .map(|b| {
                let i = (b.start / TICKS) as usize;
                T::mean(&lead.loudness[i..i + b.beats as usize])
            })
            .collect();
        loud.insert(s, T::mean(&levels));
    }
    let mut values: Vec<_> = loud.values().copied().collect();
    values.sort_by(|a, b| (*a).into().total_cmp(&(*b).into()));
    let quantile = |q: f64| {
        let index = (values.len() - 1) as f64 * q;
        let a = values[index.floor() as usize];
        let b = values[index.ceil() as usize];
        let delta: f64 = (b - a).into();
        let t = index.fract();
        if t < 0.5 {
            a.into() + delta * t
        } else {
            b.into() - delta * (1.0 - t)
        }
    };
    let (low, high) = (quantile(0.25), quantile(0.6));
    // In a fast song, eighths would make the quiet passages the busiest.
    let step = if tempo < FAST { TICKS } else { HALF };
    let parts = crate::heard::parts(&band, &beats, &bars, &returning, &spans, resolved);
    let energies: Vec<usize> = sections
        .iter()
        .map(|s| {
            let level: f64 = loud[s].into();
            usize::from(level > low) + usize::from(level > low && level >= high)
        })
        .collect();
    let within = |bar: crate::note::Bar| -> Vec<Span> {
        let end = bar.start + bar.beats * TICKS;
        spans
            .iter()
            .copied()
            .filter(|&(a, b, _)| a < end && b > bar.start)
            .collect()
    };
    let own: Vec<crate::left::Bar> = (0..bars.len())
        .map(|i| crate::left::Bar {
            bar: bars[i],
            part: &parts[i],
            section: sections[i],
            energy: energies[i],
            chords: within(bars[i]),
        })
        .collect();
    let hands = |density| crate::left::hands(&own, density, tempo);
    let full = hands(crate::left::Density::Full);
    let mut notes = Notes::new();
    for (i, &bar) in bars.iter().enumerate() {
        let energy = energies[i];
        let end = bar.start + bar.beats * TICKS;
        let first = line.partition_point(|n| n.start < bar.start);
        let inside = &line[first..line.partition_point(|n| n.start < end)];
        let sounding_until = first.checked_sub(1).map_or(0, |i| line[i].start + line[i].duration);
        let here = within(bar);
        let own = |n: &&crate::note::Note| (bar.start..end).contains(&n.start);
        let filled: Vec<_> = between.iter().filter(own).copied().collect();
        let held = first
            .checked_sub(1)
            .map(|i| line[i])
            .filter(|h| inside.is_empty() && is_far_above(h, &bars, &spans));
        let style = Style {
            energy,
            step,
            heard: &parts[i],
            left: &full[i],
            chords: &spans,
            held,
        };
        let played = accompany(bar, inside, &filled, sounding_until, &here, &style);
        let is_over = |n: &crate::note::Note| n.start >= ending && !inside.iter().any(|m| m.start == n.start);
        for n in with_stops(played, bar, inside, &stops)
            .into_iter()
            .filter(|n| !is_over(n))
        {
            notes.entry((n.start, n.pitch)).or_insert(n);
        }
        if let Some(held) = held
            && let Some((&(begin, _), _)) = notes
                .range((bar.start, MIDDLE)..(end, 0))
                .find(|(k, _)| (MIDDLE..held.pitch).contains(&k.1))
        {
            make_room(&mut notes, &held, begin);
        }
    }
    leave_in_time(&mut notes, &between, tempo);
    let silent: Vec<_> = stops
        .iter()
        .map(|&(a, b, _)| (a, b))
        .chain([(ending, i32::MAX)])
        .collect();
    // Copies of the same notes in bars that are alike would all seem to come back.
    let gaps = gaps(&line, &played);
    let right: std::collections::BTreeSet<_> = line.iter().chain(&between).map(|n| (n.start, n.pitch)).collect();
    let low = full.iter().flatten().map(|n| (n.start, n.pitch));
    let mut low: std::collections::BTreeSet<_> = low.filter(|k| !right.contains(k)).collect();
    let before: std::collections::BTreeSet<_> = notes.keys().copied().collect();
    crate::heard::join_bars(&mut notes, &right, &bars, tempo);
    // It may have moved some to another octave.
    low.extend(notes.keys().filter(|k| !before.contains(k)));
    let of_bar = |(bar, part): (&crate::note::Bar, &crate::heard::Part)| part.high(bar.start);
    let heard: Vec<_> = bars.iter().zip(&parts).flat_map(of_bar).collect();
    let song = Song {
        heard: &heard,
        bars: &bars,
        energies: &energies,
        spans: &spans,
        fills: &between,
        silent: &silent,
        step,
        tempo,
    };
    move_under_held_notes(&mut notes, &line, &song);
    // It may be heard again in each bar.
    let is_last = |s: &&Span<'_>| {
        spans
            .last()
            .is_some_and(|l| (&l.2.tones, l.2.bass) == (&s.2.tones, s.2.bass))
    };
    let last_chord = spans.iter().rev().take_while(is_last).last().map_or(0, |s| s.0);
    let rests = crate::heard::rests(&band, &beats, &bars, &returning, &spans, &silent, (resolved, step));
    let balanced = |mut notes: Notes| {
        rests.keep(&mut notes, &line, &right, (&bars, &silent));
        let mut notes: Vec<_> = notes.into_values().collect();
        balance(&mut notes, lead, &bars, &line, &between, last_chord);
        notes
    };
    let easier = [crate::left::Density::Eased, crate::left::Density::Easy].map(|density| {
        let mut notes: Notes = notes
            .iter()
            .filter(|n| !low.contains(n.0))
            .map(|n| (*n.0, *n.1))
            .collect();
        thin_sides(&mut notes, &line, &between);
        if density == crate::left::Density::Easy {
            plain_gaps(&mut notes, &gaps, &between, &song);
        }
        for (played, &bar) in hands(density).into_iter().zip(&bars) {
            for n in with_stops(played, bar, &[], &stops)
                .into_iter()
                .filter(|n| n.start < ending)
            {
                notes.entry((n.start, n.pitch)).or_insert(n);
            }
        }
        crate::heard::join_bars(&mut notes, &right, &bars, tempo);
        balanced(notes)
    });
    Some(crate::quantize::Quantized {
        notes: balanced(notes),
        easier: Some(easier),
        stops: silent,
        slowing,
        bars,
        meter,
        beats,
    })
}

#[cfg(test)]
mod tests {
    const BAR: crate::note::Bar = crate::note::Bar { start: 0, beats: 4 };

    fn sung(start: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration: super::TICKS,
            pitch: 72,
            velocity: 96,
            onset: 0.0,
        }
    }

    fn accompanied(melody: &[crate::note::Note], sounding_until: i32) -> Vec<crate::note::Note> {
        let chord = crate::lead::ChordSpan {
            start: 0.0,
            end: 2.0,
            tones: vec![0, 4, 7],
            bass: 0,
        };
        let style = super::Style {
            energy: 1,
            step: super::HALF,
            heard: &crate::heard::Part::default(),
            left: &[],
            chords: &[],
            held: None,
        };
        super::accompany(BAR, melody, &[], sounding_until, &[(0, 96, &chord)], &style)
    }

    fn high_at(notes: &[crate::note::Note], start: i32) -> usize {
        notes.iter().filter(|n| n.start == start && n.pitch >= 58).count()
    }

    #[test]
    fn the_right_hand_has_a_chord_where_the_singer_rests() {
        let melody = [sung(24), sung(48)];
        assert_eq!(high_at(&accompanied(&melody, 0), 0), 3);
        // The singer still holds a note of the bar before.
        assert_eq!(high_at(&accompanied(&melody, 12), 0), 0);
    }

    #[test]
    fn a_recording_ends_where_it_does_not_come_back() {
        assert_eq!(super::ending(&[0.3, 0.3, 0.001, 0.3, 0.2, 0.01, 0.0]), 5 * super::TICKS);
        assert_eq!(super::ending(&[0.3, 0.3]), 2 * super::TICKS);
    }

    #[test]
    fn an_instrument_ends_its_line_before_the_singer_is_back() {
        // Sung at 0 and 8, with a beat of half a second.
        let line = |instrumental: &[(f64, f64, i32)], stops: &[(f64, f64)]| -> Vec<(i32, i32)> {
            let lead = crate::lead::Lead::<f64> {
                vocal: vec![(0.0, 0.5, 72), (4.0, 4.5, 72)],
                instrumental: instrumental.to_vec(),
                chords: vec![],
                beats: (0..12).map(|i| f64::from(i) / 2.0).collect(),
                downbeats: vec![],
                sections: vec![],
                bass_onsets: vec![],
                loudness: vec![],
                voice: vec![],
                backing: vec![],
                fills: vec![],
                stops: stops.to_vec(),
                band: crate::lead::Band::default(),
            };
            let (notes, _) = super::melody(&lead, &lead.beats);
            notes.iter().map(|n| (n.start, n.pitch)).collect()
        };
        let (first, back) = ((0, 72), (192, 72));
        let answer = [(2.5, 3.0, 76), (3.0, 3.25, 74), (3.5, 3.75, 71)];
        assert_eq!(line(&answer, &[]), [first, (120, 76), (144, 74), (168, 71), back]);
        // Alone, it belongs to no line.
        assert_eq!(line(&answer[2..], &[]), [first, back]);
        // Nor does the singer wait for its end.
        let late = [answer[0], answer[1], (3.5, 4.25, 71)];
        assert_eq!(line(&late, &[]), [first, (120, 76), (144, 74), back]);
        // The hand would be too late for the next sung note.
        let short = [answer[0], answer[1], (3.5, 3.75, 71), (3.875, 4.0, 60)];
        assert_eq!(line(&short, &[]), line(&answer, &[]));
        let repeated = [answer[0], answer[1], answer[2], (3.625, 3.75, 71)];
        assert_eq!(line(&repeated, &[]), line(&answer, &[]));
        // No instrument plays while the band is silent.
        assert_eq!(line(&answer, &[(3.3, 4.0)]), [first, (120, 76), (144, 74), back]);
    }

    #[test]
    fn an_instrument_ends_its_line_alike_where_the_tune_is_the_same() {
        let tune = [(0, 72), (24, 74), (48, 76), (120, 72)];
        let ended = |silent: &[(i32, i32)], other: i32| -> Vec<(i32, i32)> {
            let twice = [0, 240].map(|from| tune.map(|(at, pitch)| (from + at, pitch)));
            let mut all = twice.concat();
            all[6].1 = other;
            all.push((72, 79));
            let mut notes = all.into_iter().map(|(at, pitch)| (at, (at + 12, pitch))).collect();
            let mut ends = std::collections::BTreeSet::from([72]);
            super::end_alike(&mut notes, &mut ends, silent);
            ends.into_iter().map(|at| (at, notes[&at].1)).collect()
        };
        assert_eq!(ended(&[], 76), [(72, 79), (312, 79)]);
        assert_eq!(ended(&[], 77), [(72, 79)]);
        assert_eq!(ended(&[(300, 336)], 76), [(72, 79)]);
    }

    #[test]
    fn what_the_band_plays_between_the_lines_is_there() {
        let heard = |onset: f64, pitch: i32| crate::quantize::PerformedNote {
            onset,
            offset: onset + 0.1,
            pitch,
            velocity: 80,
        };
        let lead = crate::lead::Lead {
            vocal: vec![(0.0, 0.5, 72), (4.0, 4.5, 72)],
            instrumental: vec![],
            chords: vec![crate::lead::ChordSpan {
                start: 0.0,
                end: 8.0,
                tones: vec![0, 4, 7],
                bass: 0,
            }],
            beats: (0..8).map(f64::from).collect(),
            downbeats: vec![0.0, 4.0],
            sections: vec![(0.0, 8.0, "verse".to_string())],
            bass_onsets: vec![],
            loudness: vec![0.5; 8],
            voice: vec![],
            backing: vec![],
            stops: vec![],
            band: crate::lead::Band::default(),
            fills: vec![
                heard(2.0, 84),
                heard(2.0, 64),
                heard(2.0, 60),
                heard(3.01, 67),
                heard(3.0, 64),
                heard(3.0, 61),
                heard(3.0, 40),
                heard(3.5, 71),
                crate::quantize::PerformedNote {
                    velocity: 65,
                    ..heard(2.5, 79)
                },
            ],
        };
        assert_eq!(lead.rests(), [(0.5, 4.0), (4.5, 7.0)]);
        let score = super::compose(&lead).unwrap();
        let high = |start: i32| -> Vec<i32> {
            let there = score.notes.iter().filter(|n| n.start == start && n.pitch >= 58);
            there.map(|n| n.pitch).collect()
        };
        assert_eq!(high(3 * super::TICKS), [61, 64, 67]);
        assert_eq!(high(3 * super::TICKS + super::HALF), [71]);
        // A chord far below its top note comes up to it.
        assert_eq!(high(2 * super::TICKS), [72, 76, 84]);
        // A single note is left out if it is much softer than what is beside it.
        assert_eq!(high(2 * super::TICKS + super::HALF), [0; 0]);
    }

    #[test]
    fn the_accompaniment_is_as_loud_as_the_band_beside_the_singer() {
        let lead = |voice: f64, backing: f64| crate::lead::Lead {
            vocal: vec![(0.0, 2.0, 72), (4.0, 6.0, 72)],
            instrumental: vec![],
            chords: vec![],
            beats: (0..8).map(f64::from).collect(),
            downbeats: vec![0.0, 4.0],
            sections: vec![],
            bass_onsets: vec![],
            loudness: vec![0.1; 8],
            voice: vec![voice; 8],
            backing: vec![backing; 8],
            fills: vec![],
            stops: vec![],
            band: crate::lead::Band::default(),
        };
        let low = |start| crate::note::Note {
            pitch: 40,
            velocity: 80,
            ..sung(start)
        };
        let bars = [BAR, crate::note::Bar { start: 96, beats: 4 }];
        let played = |voice, backing| -> Vec<i32> {
            let mut notes = [sung(0), low(24), low(72), low(96)];
            super::balance(
                &mut notes,
                &lead(voice, backing),
                &bars,
                &[sung(0), sung(96)],
                &[low(72)],
                0,
            );
            notes.iter().map(|n| n.velocity).collect()
        };
        assert_eq!(played(0.1, 0.01), [96, 45, 45, 45]);
        assert_eq!(played(0.1, 0.05), [96, 57, 57, 57]);
        // What the band plays by itself is as loud as it was, but accompaniment stays below the tune.
        assert_eq!(played(0.1, 0.2), [96, 80, 80, 64]);
    }

    #[test]
    fn the_accompaniment_stops_with_the_band() {
        let melody = [sung(24)];
        let notes = super::with_stops(accompanied(&melody, 0), BAR, &melody, &[(12, 72, Some(0))]);
        assert!(notes.iter().any(|n| (n.start, n.pitch) == (24, 72)));
        let others = || notes.iter().filter(|n| n.pitch != 72);
        assert!(others().all(|n| n.start + n.duration <= 12 || n.start >= 72));
        let again: Vec<_> = others().filter(|n| n.start >= 72).map(|n| (n.start, n.pitch)).collect();
        assert_eq!(again, [(72, 36), (72, 48)]);
    }

    fn with_song(fills: &[crate::note::Note], act: impl FnOnce(&super::Song<'_>)) {
        let bars = [BAR, crate::note::Bar { start: 96, beats: 4 }];
        let chord = |start: f64, tones: &[i32]| crate::lead::ChordSpan {
            start,
            end: start + 4.0,
            tones: tones.to_vec(),
            bass: tones[0],
        };
        let chords = [chord(0.0, &[0, 4, 7]), chord(4.0, &[7, 11, 2])];
        let song = super::Song {
            heard: &[],
            bars: &bars,
            energies: &[2, 2],
            spans: &[(0, 96, &chords[0]), (96, 192, &chords[1])],
            fills,
            silent: &[(72, 84)],
            step: super::HALF,
            tempo: 0.5,
        };
        act(&song);
    }

    fn in_song(notes: &[crate::note::Note], line: &[crate::note::Note], fills: &[crate::note::Note]) -> super::Notes {
        let mut notes = notes.iter().map(|n| ((n.start, n.pitch), *n)).collect();
        with_song(fills, |song| super::move_under_held_notes(&mut notes, line, song));
        notes
    }

    fn struck(start: i32, pitch: i32) -> crate::note::Note {
        crate::note::Note {
            duration: super::HALF,
            pitch,
            ..sung(start)
        }
    }

    #[test]
    fn what_the_band_plays_is_an_answer_if_it_comes_back() {
        let phrase = |from: i32, pitches: [i32; 3]| {
            let fills = [(36, pitches[0]), (48, pitches[1]), (60, pitches[2])];
            fills.map(|(at, pitch)| struck(from + at, pitch))
        };
        let line = [0, 24, 192, 216, 384].map(|at| struck(at, if at % 48 == 24 { 74 } else { 72 }));
        let answers = |second: [i32; 3]| -> Vec<bool> {
            let fills = [phrase(24, [76, 79, 77]), phrase(216, second)].concat();
            let gaps = super::gaps(&line, &fills);
            let long = gaps.iter().filter(|g| g.to - g.from > super::TICKS);
            long.map(|g| g.is_answer).collect()
        };
        assert_eq!(answers([76, 79, 77]), [true, true]);
        assert_eq!(answers([70, 82, 71]), [false, false]);
    }

    #[test]
    fn an_easier_version_has_less_beside_the_tune() {
        let line = [struck(0, 72), sung(24)];
        let fills = [struck(60, 64), struck(60, 69)];
        let chords = [struck(0, 67), struck(24, 67)];
        let all = [&line[..], &fills, &chords].concat();
        let mut notes = all.iter().map(|n| ((n.start, n.pitch), *n)).collect();
        super::thin_sides(&mut notes, &line, &fills);
        let left: Vec<_> = notes.into_keys().collect();
        assert_eq!(left, [(0, 72), (24, 67), (24, 72), (60, 69)]);
    }

    #[test]
    fn a_held_chord_takes_the_place_of_what_is_no_answer() {
        let fills = [struck(18, 64), struck(30, 62), struck(54, 76)];
        let plain = |is_answer: bool, others: &[crate::note::Note]| -> Vec<(i32, i32, i32)> {
            let gap = super::Gap {
                from: 12,
                to: 66,
                next: 72,
                is_answer,
            };
            let all = [&fills[..if others.is_empty() { 3 } else { 0 }], others].concat();
            let mut notes = all.iter().map(|n| ((n.start, n.pitch), *n)).collect();
            with_song(&all[..0], |song| {
                let fills = if others.is_empty() { &fills[..] } else { &[] };
                super::plain_gaps(&mut notes, &[gap], fills, song);
            });
            notes.values().map(|n| (n.start, n.duration, n.pitch)).collect()
        };
        assert_eq!(plain(false, &[]), [(24, 42, 67), (24, 42, 72)]);
        assert_eq!(plain(true, &[]).len(), 3);
        // Tones a semitone apart rub.
        assert_eq!(plain(false, &[struck(24, 71), struck(24, 72)]), [(24, 12, 72)]);
    }

    #[test]
    fn the_right_hand_goes_on_below_a_held_note() {
        let held = crate::note::Note {
            duration: 72,
            ..sung(0)
        };
        let line = [held, sung(96)];
        let notes = in_song(&line, &line, &[]);
        let added: Vec<_> = notes
            .keys()
            .filter(|k| k.0 < 96 && !line.iter().any(|n| (n.start, n.pitch) == **k))
            .collect();
        assert!(added.len() >= 3);
        // It keeps out of the silence, below the tune and within the reach of the hand.
        assert!(added.iter().all(|k| (12..72).contains(&k.0) || k.0 == 84));
        assert!(added.iter().all(|k| (63..=69).contains(&k.1)));
        assert!(
            notes
                .values()
                .filter(|n| n.start < 72 && n.pitch != 72)
                .all(|n| n.start + n.duration <= 72)
        );
        // There is no room below a low tune.
        let low = [crate::note::Note { pitch: 50, ..held }];
        assert_eq!(in_song(&low, &low, &[]).len(), 1);
        // What the band plays there belongs to the song.
        let notes = in_song(&line, &line, &[sung(48)]);
        assert_eq!(notes.keys().filter(|k| k.0 < 96).count(), 1);
    }

    #[test]
    fn the_left_hand_does_not_get_the_octave_below_the_tune() {
        let chord = crate::lead::ChordSpan {
            start: 0.0,
            end: 2.0,
            tones: vec![5, 9, 0],
            bass: 5,
        };
        let left =
            [(0, 41), (24, 48), (48, 57), (72, 53)].map(|(start, pitch)| crate::note::Note { pitch, ..sung(start) });
        let style = super::Style {
            energy: 2,
            step: super::HALF,
            heard: &crate::heard::Part::default(),
            left: &left,
            chords: &[],
            held: None,
        };
        let tune = [crate::note::Note { pitch: 81, ..sung(48) }];
        let notes = super::accompany(BAR, &tune, &[], 0, &[(0, 96, &chord)], &style);
        let has = |pitch: i32| notes.iter().any(|n| (n.start, n.pitch) == (48, pitch));
        assert!(has(57) && has(81) && !has(69), "{notes:?}");
    }

    #[test]
    fn a_chord_tone_under_a_held_note_ends_with_its_chord() {
        let chord = |tones: &[i32], bass| crate::lead::ChordSpan {
            start: 0.0,
            end: 2.0,
            tones: tones.to_vec(),
            bass,
        };
        let (first, next) = (chord(&[0, 4, 7], 0), chord(&[9, 0, 4], 9));
        let (over_b, far) = (chord(&[0, 4, 7], 11), chord(&[7, 11, 2], 7));
        // The singer comes in before the bar line and holds the note.
        let held = crate::note::Note {
            duration: 60,
            pitch: 76,
            ..sung(84)
        };
        let ends = |after: &crate::lead::ChordSpan| -> Vec<(i32, i32)> {
            let chords = [(0, 96, &first), (96, 192, after)];
            let style = super::Style {
                energy: 1,
                step: super::HALF,
                heard: &crate::heard::Part::default(),
                left: &[],
                chords: &chords,
                held: None,
            };
            let notes = super::accompany(BAR, &[held], &[], 84, &chords[..1], &style);
            let struck = notes.iter().filter(|n| n.start == 84);
            struck.map(|n| (n.pitch, n.duration)).collect()
        };
        assert_eq!(ends(&next), [(76, 60), (72, 60), (67, 12)]);
        // Only the bass goes on.
        assert_eq!(ends(&over_b), [(76, 60), (72, 60), (67, 60)]);
        assert_eq!(ends(&far), [(76, 60), (72, 12), (67, 60)]);
    }

    #[test]
    fn a_fill_leaves_time_to_reach_the_tune() {
        let at = |start, pitch| crate::note::Note { pitch, ..sung(start) };
        let left = |fills: &[crate::note::Note]| -> Vec<(i32, i32)> {
            let all = [fills, &[at(96, 85), at(96, 76)]].concat();
            let mut notes = all.into_iter().map(|n| ((n.start, n.pitch), n)).collect();
            super::leave_in_time(&mut notes, fills, 0.3);
            notes.into_keys().filter(|k| k.0 < 96).collect()
        };
        assert_eq!(left(&[at(72, 61), at(90, 61)]), [(72, 61)]);
        // The top is near.
        assert_eq!(left(&[at(90, 61), at(90, 78)]), [(90, 61), (90, 78)]);
    }

    #[test]
    fn the_right_hand_does_not_double_the_tune_that_the_band_plays_too() {
        let chord = crate::lead::ChordSpan {
            start: 0.0,
            end: 2.0,
            tones: vec![5, 9, 0],
            bass: 5,
        };
        let heard = crate::heard::Part {
            others: vec![crate::note::Note { pitch: 69, ..sung(48) }],
            ..Default::default()
        };
        let style = super::Style {
            energy: 1,
            step: super::HALF,
            heard: &heard,
            left: &[],
            chords: &[],
            held: None,
        };
        let tune = [crate::note::Note { pitch: 81, ..sung(48) }];
        let notes = super::accompany(BAR, &tune, &[], 0, &[(0, 96, &chord)], &style);
        let has = |pitch: i32| notes.iter().any(|n| (n.start, n.pitch) == (48, pitch));
        assert!(has(81) && has(77) && !has(69), "{notes:?}");
    }

    #[test]
    fn a_held_note_rings_alone_in_a_fast_song() {
        let bars = [BAR];
        let chord = crate::lead::ChordSpan {
            start: 0.0,
            end: 2.0,
            tones: vec![0, 4, 7],
            bass: 0,
        };
        let line = [
            crate::note::Note {
                duration: 72,
                ..sung(0)
            },
            sung(72),
        ];
        let added = |tempo: f64| {
            let song = super::Song {
                bars: &bars,
                energies: &[2],
                spans: &[(0, 96, &chord)],
                fills: &[],
                heard: &[],
                silent: &[],
                step: super::HALF,
                tempo,
            };
            let mut notes = line.iter().map(|n| ((n.start, n.pitch), *n)).collect();
            super::move_under_held_notes(&mut notes, &line, &song);
            notes.keys().filter(|k| (1..72).contains(&k.0)).count()
        };
        assert_eq!(added(0.33), 0);
        assert!(added(0.5) > 0);
    }

    #[test]
    fn what_the_band_plays_below_a_held_note_replaces_the_rule() {
        let held = crate::note::Note {
            duration: 72,
            ..sung(0)
        };
        let heard = [(24, 64), (48, 79), (60, 50)].map(|(start, pitch)| crate::note::Note { pitch, ..sung(start) });
        let bars = [BAR];
        let song = super::Song {
            bars: &bars,
            energies: &[2],
            spans: &[],
            fills: &[],
            heard: &heard,
            silent: &[],
            step: super::HALF,
            tempo: 0.5,
        };
        let mut notes: super::Notes = [((0, 72), held)].into();
        super::move_under_held_notes(&mut notes, &[held], &song);
        // The one above comes down below the tune, and the low one is left to the other hand.
        assert_eq!(notes.into_keys().collect::<Vec<_>>(), [(0, 72), (24, 64), (48, 67)]);
    }

    #[test]
    fn a_fill_is_the_same_each_time_its_line_returns() {
        let bars = [0, 96].map(|start| crate::note::Bar { start, beats: 4 });
        let line = [sung(0), sung(96)];
        let fill = |start: i32| crate::note::Note {
            pitch: 67,
            ..sung(start)
        };
        let chords = [vec![0, 4, 7], vec![2, 6, 9]].map(|tones| crate::lead::ChordSpan {
            start: 0.0,
            end: 2.0,
            bass: tones[0],
            tones,
        });
        let starts = |second: &crate::lead::ChordSpan| -> Vec<i32> {
            let spans = [(0, 96, &chords[0]), (96, 192, second)];
            let found = super::as_heard_best(&[fill(72), fill(84), fill(168)], &bars, &line, &spans);
            found.iter().map(|n| n.start).collect()
        };
        assert_eq!(starts(&chords[0]), [72, 84, 168, 180]);
        // Over another chord the notes would be wrong.
        assert_eq!(starts(&chords[1]), [72, 84, 168]);
    }
}
