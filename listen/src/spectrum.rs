//! Fourier transforms and mel scales, following the libraries that the models were trained with.

/// What is heard before the beginning and after the end of a recording.
#[derive(Clone, Copy)]
pub enum Edge {
    Mirrored,
    Silent,
}

#[derive(Clone, Copy)]
pub enum MelScale {
    Htk,
    Slaney,
}

pub fn hann(size: usize) -> Vec<f32> {
    let angle = |i| 2.0 * std::f64::consts::PI * i as f64 / size as f64;
    (0..size).map(|i| (0.5 - 0.5 * angle(i).cos()) as f32).collect()
}

pub fn padded(samples: &[f32], before: usize, after: usize, edge: Edge) -> Vec<f32> {
    let last = samples.len() as isize - 1;
    let at = |i: isize| match edge {
        Edge::Silent => usize::try_from(i)
            .ok()
            .and_then(|i| samples.get(i))
            .copied()
            .unwrap_or(0.0),
        Edge::Mirrored => {
            let i = i.rem_euclid(2 * last.max(1));
            samples[i.min(2 * last - i).max(0) as usize]
        }
    };
    (-(before as isize)..samples.len() as isize + after as isize)
        .map(at)
        .collect()
}

/// Gives each frame's spectrum to `take`. The first frame is centred on the first sample.
pub fn transform(
    samples: &[f32],
    window: &[f32],
    hop: usize,
    edge: Edge,
    mut take: impl FnMut(usize, &[realfft::num_complex::Complex<f32>]),
) {
    let half = window.len() / 2;
    let samples = padded(samples, half, half, edge);
    let plan = realfft::RealFftPlanner::<f32>::new().plan_fft_forward(window.len());
    let (mut frame, mut spectrum) = (plan.make_input_vec(), plan.make_output_vec());
    for (number, part) in samples.windows(window.len()).step_by(hop).enumerate() {
        for ((f, s), w) in frame.iter_mut().zip(part).zip(window) {
            *f = s * w;
        }
        plan.process(&mut frame, &mut spectrum)
            .expect("the buffers were made by the plan");
        take(number, &spectrum);
    }
}

/// The height of the bands.
#[derive(Clone, Copy, PartialEq)]
pub enum Bands {
    EqualPeaks,
    EqualAreas,
}

/// Triangular bands over the bins of a spectrum.
pub struct MelBank {
    bands: Vec<(usize, Vec<f32>)>,
}

impl MelBank {
    pub fn new(
        rate: f64,
        fft: usize,
        bands: usize,
        range: std::ops::Range<f64>,
        scale: MelScale,
        height: Bands,
    ) -> Self {
        let (low, high) = (scale.to_mel(range.start), scale.to_mel(range.end));
        let edges: Vec<_> = (0..bands + 2)
            .map(|i| scale.to_hertz(low + (high - low) * i as f64 / (bands + 1) as f64))
            .collect();
        let band = |e: &[f64]| {
            let weight = |bin: usize| {
                let hertz = rate * bin as f64 / fft as f64;
                ((hertz - e[0]) / (e[1] - e[0])).min((e[2] - hertz) / (e[2] - e[1]))
            };
            let first = (0..=fft / 2).find(|b| weight(*b) > 0.0).unwrap_or(0);
            let weights = (first..=fft / 2).map(weight).take_while(|w| *w > 0.0);
            let scale = if height == Bands::EqualAreas {
                2.0 / (e[2] - e[0])
            } else {
                1.0
            };
            (first, weights.map(|w| (w * scale) as f32).collect())
        };
        Self {
            bands: edges.windows(3).map(band).collect(),
        }
    }

    pub fn apply(&self, bins: &[f32]) -> impl Iterator<Item = f32> {
        self.bands
            .iter()
            .map(|(first, weights)| weights.iter().zip(&bins[*first..]).map(|(w, b)| w * b).sum())
    }
}

/// Where Slaney's scale changes from even steps to even ratios.
const SLANEY_BEND: (f64, f64) = (1000.0, 15.0);
const SLANEY_STEP: f64 = 200.0 / 3.0;

impl MelScale {
    fn to_mel(self, hertz: f64) -> f64 {
        match self {
            Self::Htk => 2595.0 * (1.0 + hertz / 700.0).log10(),
            Self::Slaney if hertz < SLANEY_BEND.0 => hertz / SLANEY_STEP,
            Self::Slaney => SLANEY_BEND.1 + (hertz / SLANEY_BEND.0).ln() * 27.0 / 6.4_f64.ln(),
        }
    }

    fn to_hertz(self, mel: f64) -> f64 {
        match self {
            Self::Htk => 700.0 * (10.0_f64.powf(mel / 2595.0) - 1.0),
            Self::Slaney if mel < SLANEY_BEND.1 => mel * SLANEY_STEP,
            Self::Slaney => SLANEY_BEND.0 * ((mel - SLANEY_BEND.1) * 6.4_f64.ln() / 27.0).exp(),
        }
    }
}
