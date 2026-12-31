//! An ending in free time: the band strikes its last chord, and one line runs on over it.

const TICKS: i32 = crate::note::TICKS;

pub struct Ending {
    /// Where the band strikes for the last time.
    pub closes: i32,
    /// Until then, notes belong to that stroke. In seconds.
    pub struck: f64,
    pub run: Option<Run>,
}

/// A line that gets slower and slower, so that no beats fit it.
pub struct Run {
    /// Even values, the last of which falls on a bar and is held.
    pub notes: Vec<crate::note::Note>,
    /// As in `Song`, but measured from the usual tempo.
    pub slowing: Vec<(i32, f64)>,
}

type Heard = crate::quantize::PerformedNote;

/// When the band strikes for the last time. Short single notes are the line itself, or what a transcription makes of
/// the ringing.
fn last_stroke(band: &crate::lead::Band) -> Option<f64> {
    /// In seconds, at any tempo. In nine songs, 1085 of 1276 low notes that no drum or bass confirms last less than
    /// 0.12, 177 last 0.18 or more, and only 14 are between.
    const RINGS: f64 = 0.15;
    let rings = |n: &Heard, at: f64| n.onset <= at && n.offset >= at + RINGS;
    let mut others: Vec<&Heard> = band.others.iter().collect();
    others.sort_by(|a, b| b.onset.total_cmp(&a.onset));
    let chord = others.iter().find(|n| {
        let together = others.iter().filter(|m| rings(m, n.onset)).count();
        rings(n, n.onset) && (n.pitch < crate::compose::MIDDLE || together >= 3)
    });
    let drums = band.kicks.iter().chain(&band.snares).copied();
    let notes = band.bass.iter().chain(chord.copied()).map(|n| n.onset);
    drums.chain(notes).max_by(f64::total_cmp)
}

/// The longest line by steps and thirds, with less than a bar from one note to the next.
fn line(notes: &[&Heard], bar: f64) -> Vec<Heard> {
    /// In seconds. Closer strokes are one.
    const TOGETHER: f64 = 0.03;
    // For each note, the number of notes of the line up to it, its leaps in semitones, and the note before.
    let mut best: Vec<(i32, i32, Option<usize>)> = vec![];
    for (i, n) in notes.iter().enumerate() {
        let before = (0..i).filter(|&k| {
            (TOGETHER..bar).contains(&(n.onset - notes[k].onset)) && (1..=4).contains(&(n.pitch - notes[k].pitch).abs())
        });
        let lines = before.map(|k| (best[k].0 + 1, best[k].1 - (n.pitch - notes[k].pitch).abs(), Some(k)));
        best.push(lines.max().unwrap_or((1, 0, None)));
    }
    let mut at = (0..notes.len()).max_by_key(|&i| (best[i].0, best[i].1));
    let mut found = vec![];
    while let Some(i) = at {
        found.push(*notes[i]);
        at = best[i].2;
    }
    found.reverse();
    found
}

/// `struck` is when the last chord is, and `closes` its place.
fn run(
    line: &[Heard],
    (struck, closes): (f64, i32),
    rings_until: f64,
    beats: &[f64],
    bars: &[crate::note::Bar],
) -> Option<Run> {
    /// Fewer notes are a gesture that can be written as it is.
    const NOTES: usize = 8;
    /// How much longer the waits at the end are than usual.
    const BROADER: f64 = 1.5;
    if line.len() < NOTES {
        return None;
    }
    let waits: Vec<f64> = line.windows(2).map(|w| w[1].onset - w[0].onset).collect();
    let usual = crate::quantize::median(waits.clone());
    if crate::quantize::median(waits[waits.len() * 3 / 4..].to_vec()) < BROADER * usual {
        return None;
    }
    let beat = crate::quantize::interval(beats);
    let value = [TICKS, TICKS / 2]
        .into_iter()
        .find(|v| f64::from(*v) / f64::from(TICKS) * beat <= usual)
        .unwrap_or(TICKS / 4);
    let length = value * waits.len() as i32;
    let ends = crate::quantize::ticks(line[0].onset, beats) + f64::from(length);
    let from_end = |b: &&crate::note::Bar| (f64::from(b.start) - ends).abs();
    let last = bars
        .iter()
        .filter(|b| b.start - length > closes)
        .min_by(|a, b| from_end(a).total_cmp(&from_end(b)))?;
    let place = |i: usize| last.start - length + value * i as i32;
    let notes = line.iter().enumerate().map(|(i, n)| crate::note::Note {
        start: place(i),
        duration: if i == waits.len() { last.beats * TICKS } else { value },
        pitch: n.pitch,
        velocity: 96,
        onset: 0.0,
    });
    // One stroke that was heard early or late is not the freedom of the player.
    let smooth = |i: usize| match waits.get(i.wrapping_sub(1)..=i + 1) {
        Some(near) => crate::quantize::median(near.to_vec()),
        None => waits[i],
    };
    let share = |seconds: f64, ticks: i32| beat * f64::from(ticks) / f64::from(TICKS) / seconds;
    // The last chord rings alone for as long as it did.
    let mut slowing = vec![(closes, share(line[0].onset - struck, place(0) - closes))];
    slowing.extend((0..waits.len()).map(|i| (place(i), share(smooth(i), value))));
    let rings = rings_until - line[waits.len()].onset;
    slowing.push((last.start, share(rings, last.beats * TICKS).min(1.0)));
    Some(Run {
        notes: notes.collect(),
        slowing,
    })
}

/// `step` is the grid of the strokes. None if the band plays until the end, or if someone sings after its last stroke.
pub fn ending(
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    beats: &[f64],
    bars: &[crate::note::Bar],
    step: i32,
) -> Option<Ending> {
    let beat = crate::quantize::interval(beats);
    let last = last_stroke(&lead.band)?;
    let struck = last + beat / 2.0;
    let closes = crate::compose::rounded(last, beats, step);
    let bar = f64::from(bars.iter().rfind(|b| b.start <= closes)?.beats) * beat;
    let mut after: Vec<&Heard> = lead.band.others.iter().filter(|n| n.onset > struck).collect();
    after.sort_by(|a, b| a.onset.total_cmp(&b.onset).then(a.pitch.cmp(&b.pitch)));
    if after.last()?.onset - last < bar || lead.vocal.iter().any(|n| n.0 > last) {
        return None;
    }
    let line = line(&after, bar);
    // The last sung note may still be held.
    let is_alone = lead.vocal.iter().all(|n| n.1 <= line[0].onset);
    let all = lead.band.others.iter().chain(&lead.band.bass);
    let rings_until = all.map(|n| n.offset).fold(0.0, f64::max);
    Some(Ending {
        closes,
        struck,
        run: run(&line, (last, closes), rings_until, beats, bars).filter(|_| is_alone),
    })
}
