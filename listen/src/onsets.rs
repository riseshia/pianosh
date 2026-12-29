//! When notes begin and how loud it is, computed as librosa does.

pub const RATE: u32 = 22050;
const FFT: usize = 2048;
const HOP: usize = 512;
const BANDS: usize = 128;
/// Everything this many decibels below the loudest moment is silence.
const RANGE: f32 = 80.0;
/// How far a peak must stand out from the frames around it.
const PROMINENCE: f32 = 0.07;
const BEFORE: usize = 4;
const AFTER: usize = 5;

pub fn frame_time(frame: usize) -> f64 {
    (frame * HOP) as f64 / f64::from(RATE)
}

pub fn loudness(samples: &[f32]) -> Vec<f32> {
    let samples = crate::spectrum::padded(samples, FFT / 2, FFT / 2, crate::spectrum::Edge::Silent);
    let mean = |frame: &[f32]| frame.iter().map(|s| s * s).sum::<f32>() / FFT as f32;
    samples.windows(FFT).step_by(HOP).map(|f| mean(f).sqrt()).collect()
}

/// Where the music falls silent all at once, in seconds, from the `loudness` of each frame.
pub fn stops(loudness: &[f32], beats: &[f64]) -> Vec<(f64, f64)> {
    /// How much quieter than the music around it, as a share of its loudness. This is 15 decibels.
    const QUIET: f32 = 0.178;
    /// The music around is this many beats to either side.
    const AROUND: f64 = 4.0;
    /// In beats. Shorter ones are between two notes and not meant to be heard.
    const SHORTEST: f64 = 0.4;
    let [first, .., last] = beats[..] else {
        return vec![];
    };
    let beat = (last - first) / (beats.len() - 1) as f64;
    let reach = (AROUND * beat / frame_time(1)) as usize;
    let is_quiet = |i: usize| {
        let mut around = loudness[i.saturating_sub(reach)..(i + reach).min(loudness.len())].to_vec();
        let usual = around.len() * 7 / 10;
        loudness[i] < QUIET * *around.select_nth_unstable_by(usual, f32::total_cmp).1
    };
    let quiet: Vec<_> = (0..loudness.len()).map(is_quiet).collect();
    let mut at = 0;
    let mut stops = vec![];
    for run in quiet.chunk_by(|a, b| a == b) {
        let (from, to) = (frame_time(at), frame_time(at + run.len()));
        if run[0] && from > first && to < last && to - from >= SHORTEST * beat {
            stops.push((from, to));
        }
        at += run.len();
    }
    stops
}

/// How much louder the bands get from one frame to the next.
fn attack(samples: &[f32]) -> Vec<f32> {
    let bank = crate::spectrum::MelBank::new(
        f64::from(RATE),
        FFT,
        BANDS,
        0.0..f64::from(RATE) / 2.0,
        crate::spectrum::MelScale::Slaney,
        crate::spectrum::Bands::EqualAreas,
    );
    let mut levels: Vec<Vec<f32>> = vec![];
    let window = crate::spectrum::hann(FFT);
    crate::spectrum::transform(samples, &window, HOP, crate::spectrum::Edge::Silent, |_, spectrum| {
        let power: Vec<_> = spectrum.iter().map(|c| c.norm_sqr()).collect();
        levels.push(bank.apply(&power).map(|p| 10.0 * p.max(1e-10).log10()).collect());
    });
    let floor = levels.iter().flatten().fold(f32::MIN, |a, b| a.max(*b)) - RANGE;
    let rise = |w: &[Vec<f32>]| {
        let rises = w[0]
            .iter()
            .zip(&w[1])
            .map(|(a, b)| (b.max(floor) - a.max(floor)).max(0.0));
        rises.sum::<f32>() / BANDS as f32
    };
    // A frame hears what comes half a window later.
    let late = 1 + FFT / (2 * HOP);
    let rises = levels.windows(2).map(rise);
    std::iter::repeat_n(0.0, late).chain(rises).take(levels.len()).collect()
}

pub fn onsets(samples: &[f32]) -> Vec<f64> {
    let mut strength = attack(samples);
    let least = strength.iter().fold(f32::MAX, |a, b| a.min(*b));
    let most = strength.iter().fold(f32::MIN, |a, b| a.max(*b)) - least;
    if most <= 0.0 {
        return vec![];
    }
    for s in &mut strength {
        *s = (*s - least) / most;
    }
    let mut found = vec![];
    let mut frame = 0;
    while frame < strength.len() {
        let around = &strength[frame.saturating_sub(BEFORE)..(frame + AFTER).min(strength.len())];
        let mean = around.iter().sum::<f32>() / around.len() as f32;
        let rising = frame == 0 || strength[frame] >= strength[frame - 1];
        if rising && strength[frame] >= mean + PROMINENCE {
            found.push(frame_time(frame));
            frame += 1;
        }
        frame += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_stop_is_a_silence_with_music_around_it() {
        let beats: Vec<_> = (0..12).map(|b| f64::from(b) * 0.5).collect();
        let frame = |seconds: f64| (seconds / super::frame_time(1)) as usize;
        let mut loudness = vec![0.3_f32; frame(6.0)];
        loudness[frame(2.0)..frame(2.5)].fill(0.01);
        // Between two notes.
        loudness[frame(4.0)..frame(4.1)].fill(0.01);
        let found = super::stops(&loudness, &beats);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            (found[0].0 - 2.0).abs() < 0.05 && (found[0].1 - 2.5).abs() < 0.05,
            "{found:?}"
        );
        assert!(super::stops(&vec![0.0; frame(6.0)], &beats).is_empty());
    }

    #[test]
    fn strokes_are_found_where_they_are() {
        let mut samples = vec![0.0_f32; 3 * super::RATE as usize];
        for start in [0.5, 1.25, 2.0] {
            let first = (start * f64::from(super::RATE)) as usize;
            for i in 0..8000 {
                samples[first + i] += (-(i as f32) / 1500.0).exp() * (i as f32 * 0.06).sin();
            }
        }
        let found = super::onsets(&samples);
        assert_eq!(found.len(), 3, "{found:?}");
        for (f, expected) in found.iter().zip([0.5, 1.25, 2.0]) {
            assert!((f - expected).abs() < 0.05, "{found:?}");
        }
        assert!(super::onsets(&[0.0; 30000]).is_empty());
    }
}
