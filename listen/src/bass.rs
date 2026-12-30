//! Notes of a separated bass. It plays one at a time, so that its period says which.

pub const RATE: u32 = 11025;
const WINDOW: usize = 1024;
/// Ten milliseconds.
const HOP: usize = 110;
const LOWEST: i32 = 26;
const HIGHEST: i32 = 57;
/// Steps in a semitone, so that a string between two pitches is not heard as both in turn.
const FINE: usize = 3;
/// Frames in which a new pitch has to stay, or else it is on the way to another.
const STEADY: usize = 8;
/// Below the loudest of the song, in decibels, it is what the separation left behind.
const RANGE: f32 = 30.0;

struct Frame {
    level: f32,
    /// How well each step from the lowest pitch on explains the sound, at most 1.
    fits: Vec<f32>,
}

fn frame_time(frame: usize) -> f64 {
    (frame * HOP) as f64 / f64::from(RATE)
}

fn lag(pitch: f64) -> f64 {
    f64::from(RATE) / (440.0 * 2_f64.powf((pitch - 69.0) / 12.0))
}

fn hear(samples: &[f32]) -> Vec<Frame> {
    let longest = lag(f64::from(LOWEST) - 1.0) as usize;
    let half = (WINDOW + longest) / 2;
    let samples = crate::spectrum::padded(samples, half, half, crate::spectrum::Edge::Silent);
    let frame = |part: &[f32]| {
        let fit = |lag: usize| {
            let (a, b) = (&part[..WINDOW], &part[lag..lag + WINDOW]);
            let (mut same, mut power) = (0.0_f32, 1e-9_f32);
            for (a, b) in a.iter().zip(b) {
                same += a * b;
                power += a * a + b * b;
            }
            2.0 * same / power
        };
        let steps = 0..(HIGHEST - LOWEST) as usize * FINE;
        let fits = steps.map(|i| fit(lag(f64::from(LOWEST) + i as f64 / FINE as f64).round() as usize));
        let power = part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32;
        Frame {
            level: 10.0 * power.max(1e-10).log10(),
            fits: fits.collect(),
        }
    };
    samples.windows(WINDOW + longest).step_by(HOP).map(frame).collect()
}

/// The step that explains these frames.
fn step(frames: &[Frame]) -> Option<usize> {
    /// Two periods explain a sound as well as one does, so the highest of those that are nearly best is right.
    const NEARLY: f32 = 0.93;
    const LEAST: f32 = 0.5;
    let count = frames.first()?.fits.len();
    let fits: Vec<f32> = (0..count)
        .map(|i| frames.iter().map(|f| f.fits[i]).sum::<f32>() / frames.len() as f32)
        .collect();
    let best = fits.iter().copied().fold(LEAST, f32::max);
    let first = fits.iter().rposition(|f| *f >= NEARLY * best)?;
    // The neighbours of the right one are nearly as good as it is.
    let from = first.saturating_sub(2 * FINE);
    (from..=first).max_by(|a, b| fits[*a].total_cmp(&fits[*b]))
}

/// Where the bass goes to another pitch without a new stroke.
fn turns(steps: &[Option<usize>]) -> Vec<usize> {
    let is_same = |a: &Option<usize>, b: &Option<usize>| match (a, b) {
        (Some(a), Some(b)) => a.abs_diff(*b) < 2,
        _ => a == b,
    };
    let mut at = 0;
    let mut before = None;
    let mut found = vec![];
    for run in steps.chunk_by(is_same) {
        if run.len() >= STEADY && run[0].is_some() {
            if before.is_some() && !is_same(&before, &run[0]) {
                found.push(at);
            }
            before = run[run.len() - 1];
        }
        at += run.len();
    }
    found
}

/// `strokes` are the times at which it gets louder.
pub fn listen(samples: &[f32], strokes: &[f64]) -> Vec<scoregen_core::quantize::PerformedNote> {
    /// Seconds that a low string needs to become loud. The drums of the same songs are on the beat without it.
    const LATE: f64 = 0.045;
    /// In frames. The pitch is not clear at once.
    const EARLY: usize = 3;
    const FADED: f32 = 15.0;
    let frames = hear(samples);
    let loudest = frames.iter().map(|f| f.level).fold(f32::MIN, f32::max);
    let mut starts: Vec<usize> = strokes.iter().map(|t| (t / frame_time(1)).round() as usize).collect();
    let steps: Vec<_> = frames.iter().map(|f| step(std::slice::from_ref(f))).collect();
    for turn in turns(&steps) {
        if starts.iter().all(|s| s.abs_diff(turn) >= STEADY) {
            starts.push(turn);
        }
    }
    starts.sort_unstable();
    let mut notes = vec![];
    for (i, &start) in starts.iter().enumerate() {
        let next = starts.get(i + 1).copied().unwrap_or(usize::MAX).min(frames.len());
        let Some(own) = frames.get(start..next).filter(|own| !own.is_empty()) else {
            continue;
        };
        let level = own.iter().take(2 * STEADY).map(|f| f.level).fold(f32::MIN, f32::max);
        if level < loudest - RANGE {
            continue;
        }
        let peak = own.iter().position(|f| f.level == level).unwrap_or(0);
        let length = own[peak..].iter().take_while(|f| f.level > level - FADED).count() + peak;
        let clear = &own[EARLY.min(length - 1)..length];
        let Some(step) = step(clear) else { continue };
        notes.push(scoregen_core::quantize::PerformedNote {
            onset: (frame_time(start) - LATE).max(0.0),
            offset: frame_time(start + length),
            pitch: LOWEST + ((step + FINE / 2) / FINE) as i32,
            velocity: (100.0 * 10_f32.powf((level - loudest) / 40.0)) as i32,
        });
    }
    notes
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_note_has_its_own_pitch() {
        let mut samples = vec![0.0_f32; 3 * super::RATE as usize];
        let mut phase = 0.0_f64;
        // The second is struck, and the third is reached without a new stroke.
        for (from, to, pitch) in [(0.5, 1.0, 28), (1.0, 1.5, 40), (1.5, 2.0, 43)] {
            let hertz = 440.0 * 2_f64.powf((f64::from(pitch) - 69.0) / 12.0);
            let place = |seconds: f64| (seconds * f64::from(super::RATE)) as usize;
            for sample in &mut samples[place(from)..place(to)] {
                phase += hertz * std::f64::consts::TAU / f64::from(super::RATE);
                *sample = (0.2 * phase.sin() + 0.3 * (2.0 * phase).sin() + 0.1 * (3.0 * phase).sin()) as f32;
            }
        }
        let found = super::listen(&samples, &[0.5, 1.0]);
        assert_eq!(found.iter().map(|n| n.pitch).collect::<Vec<_>>(), [28, 40, 43]);
        assert!((found[2].onset - 1.5).abs() < 0.1, "{found:?}");
        assert!(super::listen(&[0.0; 30000], &[0.5]).is_empty());
    }
}
