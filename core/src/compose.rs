const TICKS: i32 = crate::note::TICKS;
const HALF: i32 = TICKS / 2;
const SIXTEENTH: i32 = TICKS / 4;

fn above(tone: i32, low: i32) -> i32 {
    low + (tone - low).rem_euclid(12)
}

fn rounded(time: f64, beats: &[f64], step: i32) -> i32 {
    (crate::quantize::ticks(time, beats) / step as f64).round_ties_even() as i32 * step
}

fn melody(lead: &crate::lead::Lead<impl crate::lead::Loudness>, beats: &[f64]) -> Vec<crate::note::Note> {
    let tick = |t| rounded(t, beats, SIXTEENTH);
    let mut busy = vec![];
    let mut notes = std::collections::BTreeMap::new();
    for &(a, b, p) in &lead.vocal {
        let (start, end) = (tick(a), tick(b));
        busy.push((start, end));
        notes.insert(start, (end.max(start + SIXTEENTH), p));
    }
    for &(a, b, p) in &lead.instrumental {
        let (start, end) = (tick(a), tick(b));
        if !busy.iter().any(|&(s, e)| s < end + TICKS && e > start - TICKS) {
            notes.entry(start).or_insert((end.max(start + SIXTEENTH), p));
        }
    }
    let median = crate::quantize::median(notes.values().map(|&(_, p)| p as f64).collect());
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
    line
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

fn groove(bars: &[crate::note::Bar], onsets: &[f64]) -> Vec<i32> {
    let mut counts = std::collections::BTreeMap::new();
    for bar in bars {
        let mut hits = std::collections::BTreeSet::from([0]);
        for &o in onsets {
            if o >= bar.start as f64 && o < (bar.start + bar.beats * TICKS) as f64 {
                hits.insert(((o - bar.start as f64) / HALF as f64).round_ties_even() as i32 * HALF);
            }
        }
        for p in hits {
            *counts.entry(p).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .filter_map(|(p, c)| (2 * c >= bars.len()).then_some(p))
        .collect()
}

fn voicing(tones: impl Iterator<Item = i32>, low: i32) -> Vec<i32> {
    let mut pitches: Vec<_> = tones.map(|t| above(t, low)).collect();
    pitches.sort();
    pitches.truncate(3);
    pitches
}

type Span<'a> = (i32, i32, &'a crate::lead::ChordSpan);

/// `sounding_until` is where the last note of the melody before this bar ends.
fn accompany(
    bar: crate::note::Bar,
    melody: &[crate::note::Note],
    sounding_until: i32,
    spans: &[Span<'_>],
    energy: usize,
    groove: &[i32],
) -> Vec<crate::note::Note> {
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
    for n in melody {
        play(n.start, n.duration, n.pitch, n.velocity);
        if (n.start - bar.start) % (2 * TICKS) != 0 && n.duration < TICKS {
            continue;
        }
        if let Some((_, _, c)) = spans.iter().find(|&&(a, b, _)| a <= n.start && n.start < b) {
            let count = energy.max(1) + usize::from(n.duration >= 2 * TICKS);
            for p in (n.pitch - 12..=n.pitch - 3)
                .rev()
                .filter(|p| *p >= 58 && c.tones.contains(&p.rem_euclid(12)))
                .take(count)
            {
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
        let count = if length < TICKS { 2 } else { 3 };
        for p in (following.pitch - 12..=following.pitch)
            .rev()
            .filter(|p| *p >= 58 && c.tones.contains(&p.rem_euclid(12)))
            .take(count)
        {
            play(start, length, p, 74);
        }
    }
    let attacks = |start: i32, end: i32| {
        std::iter::once(start)
            .chain(
                groove
                    .iter()
                    .map(|p| bar.start + p)
                    .filter(move |&at| energy == 2 && start < at && at < end),
            )
            .collect::<Vec<_>>()
    };
    if melody.is_empty() {
        for &(a, b, c) in spans {
            let start = a.max(bar.start);
            let end = b.min(stop);
            if end <= start {
                continue;
            }
            for at in attacks(start, end) {
                for p in voicing(c.tones.iter().copied(), 62) {
                    play(at, TICKS.min(stop - at), p, 78);
                }
            }
        }
    }
    for &(a, b, c) in spans {
        let start = a.max(bar.start);
        let end = b.min(stop);
        if end <= start {
            continue;
        }
        let bass = above(c.bass, 36);
        if energy < 2 {
            let find = |intervals: &[i32]| {
                c.tones
                    .iter()
                    .copied()
                    .find(|t| intervals.contains(&(t - c.bass).rem_euclid(12)))
            };
            let fifth = find(&[7, 8, 6, 5]).unwrap_or(c.tones[c.tones.len() - 1]);
            let third = find(&[3, 4, 2]).unwrap_or(c.tones[1]);
            let middle = above(fifth, bass + 1);
            let figure = [
                bass,
                middle,
                bass + 12,
                above(third, bass + 13),
                bass + 12,
                middle,
                bass + 12,
                middle,
            ];
            for (i, at) in (start..end).step_by(HALF as usize).enumerate() {
                // Quiet passages come to rest on every other beat.
                let (still, held) = (energy == 0, end - at >= TICKS);
                match i % 4 {
                    2 if still && held => play(at, TICKS, figure[i % 8], 70),
                    3 if still => {}
                    _ => play(at, HALF, figure[i % 8], 70),
                }
            }
        } else {
            let times = attacks(start, end);
            for (i, &at) in times.iter().enumerate() {
                let duration = times.get(i + 1).copied().unwrap_or(end) - at;
                if at == start || (at - bar.start) % (2 * TICKS) == 0 {
                    play(at, duration, bass, 84);
                    play(at, duration, bass + 12, 84);
                } else if (at - bar.start) % TICKS == 0 {
                    // Three notes this low would be muddy, and the right hand has the chord too.
                    for p in voicing(c.tones.iter().copied().filter(|&t| t != c.bass), bass + 7)
                        .into_iter()
                        .take(2)
                    {
                        play(at, duration, p, 72);
                    }
                } else {
                    play(at, duration, bass, 74);
                }
            }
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
    let line = melody(lead, &beats);
    let spans: Vec<_> = lead
        .chords
        .iter()
        .map(|c| (rounded(c.start, &beats, HALF), rounded(c.end, &beats, HALF), c))
        .collect();
    let onsets: Vec<_> = lead
        .bass_onsets
        .iter()
        .map(|&t| crate::quantize::ticks(t, &beats))
        .collect();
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
    let mut grooves = std::collections::BTreeMap::new();
    for (s, group) in members {
        let levels: Vec<_> = group
            .iter()
            .map(|b| {
                let i = (b.start / TICKS) as usize;
                T::mean(&lead.loudness[i..i + b.beats as usize])
            })
            .collect();
        loud.insert(s, T::mean(&levels));
        grooves.insert(s, groove(&group, &onsets));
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
    let mut notes = std::collections::BTreeMap::new();
    for (&bar, s) in bars.iter().zip(sections) {
        let level: f64 = loud[&s].into();
        let energy = if level <= low {
            0
        } else if level < high {
            1
        } else {
            2
        };
        let end = bar.start + bar.beats * TICKS;
        let first = line.partition_point(|n| n.start < bar.start);
        let inside = &line[first..line.partition_point(|n| n.start < end)];
        let sounding_until = first.checked_sub(1).map_or(0, |i| line[i].start + line[i].duration);
        let here: Vec<_> = spans
            .iter()
            .copied()
            .filter(|&(a, b, _)| a < end && b > bar.start)
            .collect();
        for n in accompany(bar, inside, sounding_until, &here, energy, &grooves[&s]) {
            notes.entry((n.start, n.pitch)).or_insert(n);
        }
    }
    Some(crate::quantize::Quantized {
        notes: notes.into_values().collect(),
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

    fn accompanied(melody: &[crate::note::Note], sounding_until: i32, energy: usize) -> Vec<crate::note::Note> {
        let chord = crate::lead::ChordSpan {
            start: 0.0,
            end: 2.0,
            tones: vec![0, 4, 7],
            bass: 0,
        };
        let groove = [0, 24, 36, 48, 72];
        super::accompany(BAR, melody, sounding_until, &[(0, 96, &chord)], energy, &groove)
    }

    fn high_at(notes: &[crate::note::Note], start: i32) -> usize {
        notes.iter().filter(|n| n.start == start && n.pitch >= 58).count()
    }

    #[test]
    fn the_right_hand_has_a_chord_where_the_singer_rests() {
        let melody = [sung(24), sung(48)];
        assert_eq!(high_at(&accompanied(&melody, 0, 1), 0), 3);
        // The singer still holds a note of the bar before.
        assert_eq!(high_at(&accompanied(&melody, 12, 1), 0), 0);
    }

    #[test]
    fn loud_passages_have_no_thick_chords_down_low() {
        let notes = accompanied(&[sung(0)], 0, 2);
        for start in 0..96 {
            let low = notes.iter().filter(|n| n.start == start && n.pitch < 58).count();
            assert!(low <= 2, "{low} at {start}");
        }
    }
}
