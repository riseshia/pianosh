const TICKS: i32 = crate::note::TICKS;
const CONTEXT: usize = 4;

pub fn first_chorus_end(sections: &[(f64, f64, String)]) -> Option<f64> {
    let mut verse = false;
    let mut end = None;
    for (_, stop, name) in sections {
        if name == "chorus" && verse {
            end = Some(*stop);
        } else if end.is_some() {
            break;
        } else if name == "verse" {
            verse = true;
        }
    }
    end
}

#[derive(Debug, serde::Serialize)]
pub struct Passage {
    pub start: i32,
    pub end: i32,
    pub shift: i32,
    pub transposition: i32,
}

impl Passage {
    pub fn carry(&self, notes: &[crate::note::Note]) -> Vec<crate::note::Note> {
        notes
            .iter()
            .filter(|n| self.start <= n.start && n.start < self.end)
            .map(|&n| crate::note::Note {
                start: n.start + self.shift,
                duration: n.duration.min(self.end - n.start),
                pitch: n.pitch + self.transposition,
                ..n
            })
            .collect()
    }
}

#[derive(Debug, serde::Serialize)]
pub struct Short {
    pub notes: Vec<crate::note::Note>,
    pub bars: Vec<crate::note::Bar>,
    pub beats: Vec<f64>,
    pub passages: Vec<Passage>,
    pub slowing: Vec<(i32, f64)>,
}

pub fn find_join(
    notes: &[crate::note::Note],
    bars: &[crate::note::Bar],
    cut: usize,
    longest: usize,
) -> Option<(usize, usize, i32)> {
    let mut profiles = vec![[0.0; 12]; 8 * bars.len()];
    for (i, b) in bars.iter().enumerate() {
        for n in notes {
            if b.start <= n.start && n.start < b.start + b.beats * TICKS {
                let slot = (n.start - b.start) * 8 / (b.beats * TICKS);
                profiles[i * 8 + slot as usize][n.pitch.rem_euclid(12) as usize] += 1.0;
            }
        }
    }
    let context = |i: usize| &profiles[(i - CONTEXT) * 8..i * 8];
    let norm = |rows: &[[f64; 12]]| rows.iter().flatten().map(|x| x * x).sum::<f64>().sqrt();
    let mut best = f64::NEG_INFINITY;
    let mut join = None;
    for leave in CONTEXT.max(cut.saturating_sub(2))..=bars.len().min(cut + 1) {
        for land in (leave + CONTEXT).max(bars.len().saturating_sub(longest))..bars.len().saturating_sub(1) {
            if (1..=CONTEXT).any(|i| bars[leave - i].beats != bars[land - i].beats) {
                continue;
            }
            let (before, after) = (context(leave), context(land));
            let size = norm(before) * norm(after);
            if size == 0.0 {
                continue;
            }
            for step in -5..=6 {
                let mut dot = 0.0;
                for (a, b) in before.iter().zip(after) {
                    for (i, x) in a.iter().enumerate() {
                        dot += x * b[(i as i32 - step).rem_euclid(12) as usize];
                    }
                }
                let likeness = dot / size;
                if likeness < 0.7 {
                    continue;
                }
                let score = likeness - 0.02 * leave.abs_diff(cut) as f64 - 0.005 * (bars.len() - land) as f64;
                if score > best {
                    best = score;
                    join = Some((leave, land, step));
                }
            }
        }
    }
    join
}

fn closing(start: i32, beats: i32, chord: &crate::lead::ChordSpan) -> Vec<crate::note::Note> {
    let length = beats * TICKS;
    let bass = 36 + chord.bass.rem_euclid(12);
    let mut upper: Vec<_> = chord.tones.iter().take(3).map(|t| 60 + t.rem_euclid(12)).collect();
    upper.sort();
    let mut rising = vec![bass, bass + 12];
    rising.extend(&upper);
    rising.push(upper[0] + 12);
    let mut notes = vec![];
    for (i, &pitch) in rising.iter().enumerate() {
        let offset = i as i32 * (TICKS / 2);
        if offset < length {
            notes.push(crate::note::Note {
                start: start + offset,
                duration: if i + 1 == rising.len() {
                    length - offset
                } else {
                    TICKS / 2
                },
                pitch,
                velocity: 74,
                onset: 0.0,
            });
        }
    }
    rising.sort();
    rising.dedup();
    notes.extend(rising.into_iter().map(|pitch| crate::note::Note {
        start: start + length,
        duration: length,
        pitch,
        velocity: 80,
        onset: 0.0,
    }));
    notes
}

pub fn shorten(
    notes: &[crate::note::Note],
    bars: &[crate::note::Bar],
    beats: &[f64],
    sections: &[(f64, f64, String)],
    chord: &crate::lead::ChordSpan,
) -> Option<Short> {
    let end = first_chorus_end(sections)?;
    let last_sound = notes.iter().map(|n| n.start).max()?;
    let bars = &bars[..bars.partition_point(|b| b.start <= last_sound)];
    let interval = crate::quantize::interval(beats);
    if interval <= 0.0 || !interval.is_finite() || chord.tones.is_empty() {
        return None;
    }
    let stop = |b: &crate::note::Bar| b.start + b.beats * TICKS;
    let last = stop(bars.last()?);
    let mut beats = beats.to_vec();
    let final_time = *beats.last()?;
    let missing = (last / TICKS + 1) as usize;
    beats.extend((1..=missing.saturating_sub(beats.len())).map(|i| final_time + interval * i as f64));
    let ticks = crate::quantize::ticks(end, &beats);
    let distance = |i: usize| (stop(&bars[i]) as f64 - ticks).abs();
    let cut = (0..bars.len()).min_by(|&i, &j| distance(i).total_cmp(&distance(j)))? + 1;
    let longest = (30.0 / (interval * bars.iter().map(|b| b.beats).max()? as f64)) as usize;
    let join = find_join(notes, bars, cut, longest);
    let leave = join.map_or(cut, |j| j.0);
    let mut kept = bars[..leave].to_vec();
    let close = stop(kept.last()?);
    let size = kept.last()?.beats;
    let mut passages = vec![Passage {
        start: 0,
        end: close,
        shift: 0,
        transposition: 0,
    }];
    let mut body = passages[0].carry(notes);
    let until = (close / TICKS) as usize;
    let mut times = beats.get(..=until)?.to_vec();
    if let Some((_, land, transposition)) = join {
        let start = bars[land].start;
        let shift = close - start;
        let passage = Passage {
            start,
            end: last,
            shift,
            transposition,
        };
        body.extend(passage.carry(notes));
        passages.push(passage);
        kept.extend(bars[land..].iter().map(|&b| crate::note::Bar {
            start: b.start + shift,
            ..b
        }));
        let first = (start / TICKS) as usize;
        times.extend((first + 1..=(last / TICKS) as usize).map(|i| beats[until] + (beats[i] - beats[first])));
    } else {
        for start in [close, close + size * TICKS] {
            kept.push(crate::note::Bar { start, beats: size });
        }
        times.extend((1..=2 * size).map(|i| beats[until] + interval * i as f64));
        body.extend(closing(close, size, chord));
    }
    let mut positions = vec![];
    for b in &kept[kept.len().saturating_sub(3)..kept.len() - 1] {
        positions.extend([b.start, b.start + b.beats * TICKS / 2]);
    }
    positions.push(kept.last()?.start);
    let rates = [0.95, 0.88, 0.8, 0.7, 0.6];
    let slowing = positions
        .iter()
        .copied()
        .zip(rates.into_iter().skip(5 - positions.len()))
        .collect();
    Some(Short {
        notes: body,
        bars: kept,
        beats: times,
        passages,
        slowing,
    })
}
