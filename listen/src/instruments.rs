//! Take a recording apart into drums, bass, singing and the rest, with HTDemucs.

pub const RATE: u32 = 44100;
/// Samples seen at once.
const SEEN: usize = 343_980;
const STRIDE: usize = SEEN / 4 * 3;
const FFT: usize = 4096;
const HOP: usize = FFT / 4;
const BINS: usize = FFT / 2;
const FRAMES: usize = SEEN.div_ceil(HOP);
/// The network was trained on spectra without the frames that lie half outside.
const HIDDEN_FRAMES: usize = 2;
const MARGIN: usize = HOP / 2 * 3;

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Drums = 0,
    Bass = 1,
    Rest = 2,
    Singing = 3,
}

pub const PARTS: [Part; 4] = [Part::Drums, Part::Bass, Part::Rest, Part::Singing];

pub struct Separator<'a> {
    network: crate::model::Network<'a>,
}

fn spectrum(channel: &[f32], window: &[f32], out: &mut Vec<f32>) {
    let samples = crate::spectrum::padded(
        channel,
        MARGIN,
        MARGIN + FRAMES * HOP - SEEN,
        crate::spectrum::Edge::Mirrored,
    );
    let scale = 1.0 / (FFT as f32).sqrt();
    let first = out.len();
    out.resize(first + 2 * BINS * FRAMES, 0.0);
    crate::spectrum::transform(
        &samples,
        window,
        HOP,
        crate::spectrum::Edge::Mirrored,
        |frame, spectrum| {
            let Some(frame) = frame.checked_sub(HIDDEN_FRAMES).filter(|f| *f < FRAMES) else {
                return;
            };
            for (bin, value) in spectrum[..BINS].iter().enumerate() {
                out[first + bin * FRAMES + frame] = value.re * scale;
                out[first + (BINS + bin) * FRAMES + frame] = value.im * scale;
            }
        },
    );
}

/// Adds the sound of a spectrum to `samples`.
fn add_wave(spectrum: &[f32], window: &[f32], samples: &mut [f32]) {
    let plan = realfft::RealFftPlanner::<f32>::new().plan_fft_inverse(FFT);
    let (mut bins, mut frame) = (plan.make_input_vec(), plan.make_output_vec());
    let length = FFT + (FRAMES + 2 * HIDDEN_FRAMES - 1) * HOP;
    let (mut sum, mut weight) = (vec![0.0_f32; length], vec![0.0_f32; length]);
    let scale = 1.0 / (FFT as f32).sqrt();
    for number in 0..FRAMES + 2 * HIDDEN_FRAMES {
        let start = number * HOP;
        for (w, v) in weight[start..].iter_mut().zip(window) {
            *w += v * v;
        }
        let Some(column) = number.checked_sub(HIDDEN_FRAMES).filter(|f| *f < FRAMES) else {
            continue;
        };
        bins.fill(realfft::num_complex::Complex::new(0.0, 0.0));
        for (bin, value) in bins[..BINS].iter_mut().enumerate() {
            value.re = spectrum[bin * FRAMES + column];
            value.im = spectrum[(BINS + bin) * FRAMES + column];
        }
        // A real sound has no phase at the lowest frequency.
        bins[0].im = 0.0;
        plan.process(&mut bins, &mut frame)
            .expect("the buffers were made by the plan");
        for ((s, f), w) in sum[start..].iter_mut().zip(&frame).zip(window) {
            *s += f * w * scale;
        }
    }
    let begin = FFT / 2 + MARGIN;
    for (i, s) in samples.iter_mut().enumerate() {
        *s += sum[begin + i] / weight[begin + i];
    }
}

impl<'a> Separator<'a> {
    pub fn new(models: &'a crate::model::Models) -> Result<Self, scoregen_core::message::Message> {
        let network = models.open("instruments", crate::model::Device::Graphics)?;
        Ok(Self { network })
    }

    /// Both channels of each wanted part, at 44.1 kHz.
    pub fn separate(
        &mut self,
        sound: &crate::audio::Sound,
        wanted: &[Part],
    ) -> Result<Vec<[Vec<f32>; 2]>, scoregen_core::message::Message> {
        let length = sound.channels[0].len();
        let window = crate::spectrum::hann(FFT);
        let mut found = vec![[vec![0.0_f32; length], vec![0.0_f32; length]]; wanted.len()];
        let mut total = vec![0.0_f32; length];
        for offset in (0..length).step_by(STRIDE) {
            let kept = SEEN.min(length - offset);
            // A short last part is put in the middle, with what comes before it.
            let before = (SEEN - kept) / 2;
            let heard: Vec<Vec<f32>> = sound
                .channels
                .iter()
                .map(|c| {
                    let at = |i: usize| (offset + i).checked_sub(before).and_then(|i| c.get(i));
                    (0..SEEN).map(|i| at(i).copied().unwrap_or(0.0)).collect()
                })
                .collect();
            let mut spectra = Vec::with_capacity(4 * BINS * FRAMES);
            for channel in &heard {
                spectrum(channel, &window, &mut spectra);
            }
            let inputs = [
                crate::model::tensor(&[1, 2, SEEN], heard.concat())?,
                crate::model::tensor(&[1, 4, BINS, FRAMES], spectra)?,
            ];
            let outputs = self.network.run([&inputs[0], &inputs[1]])?;
            let (waves, spectra) = (
                crate::model::values::<f32>(&outputs[0])?,
                crate::model::values::<f32>(&outputs[1])?,
            );
            let fade = |i: usize| (i + 1).min(SEEN - i) as f32 / (SEEN / 2) as f32;
            for (part, channels) in wanted.iter().zip(&mut found) {
                for (side, channel) in channels.iter_mut().enumerate() {
                    let place = 2 * *part as usize + side;
                    let mut wave = waves[place * SEEN..][..SEEN].to_vec();
                    let size = 2 * BINS * FRAMES;
                    add_wave(&spectra[place * size..][..size], &window, &mut wave);
                    for i in 0..kept {
                        channel[offset + i] += fade(i) * wave[before + i];
                    }
                }
            }
            for i in 0..kept {
                total[offset + i] += fade(i);
            }
        }
        for channel in found.iter_mut().flatten() {
            for (sample, total) in channel.iter_mut().zip(&total) {
                *sample /= total;
            }
        }
        if !is_sound(&found) {
            return Err("error.no-answer".into());
        }
        Ok(found)
    }
}

/// A graphics card can fail without an error and give something that is not a number. Comparisons pass over it, so that a
/// song would be taken for a piano and its bass for silence.
fn is_sound(parts: &[[Vec<f32>; 2]]) -> bool {
    parts.iter().flatten().flatten().all(|s| s.is_finite())
}

pub fn ready(sound: &crate::audio::Sound) -> crate::audio::Sound {
    sound.at_rate(RATE, &crate::audio::FINE).stereo()
}

const EXCERPT_SECONDS: usize = 20;
const EXCERPTS: usize = 3;
/// Songs measured 0.68 or more and piano recordings 0.00. Singing alone was 0.22 or more, and 0.00 with the singer
/// taken out.
const LEAST_IN_A_SONG: f64 = 0.1;

/// Tells a piano alone, a band without a singer and a song with one from each other. `sound` comes from `ready`.
pub fn kind(
    separator: &mut Separator<'_>,
    sound: &crate::audio::Sound,
) -> Result<crate::Kind, scoregen_core::message::Message> {
    let (mut singing, mut band) = (0.0_f64, 0.0_f64);
    let length = sound.channels[0].len();
    let excerpt = EXCERPT_SECONDS * RATE as usize;
    for i in 1..=EXCERPTS {
        // The very start and end are often a solo introduction or silence.
        let first = (length * i / (EXCERPTS + 1)).saturating_sub(excerpt / 2);
        let last = (first + excerpt).min(length);
        let part = crate::audio::Sound {
            rate: RATE,
            channels: sound.channels.iter().map(|c| c[first..last].to_vec()).collect(),
        };
        let parts = separator.separate(&part, &PARTS)?;
        let power = |c: &[Vec<f32>; 2]| c.iter().flatten().map(|s| f64::from(*s).powi(2)).sum::<f64>();
        let powers: Vec<_> = parts.iter().map(power).collect();
        let all = powers.iter().sum::<f64>().max(1e-12);
        singing = singing.max(powers[Part::Singing as usize] / all);
        band = band.max((powers[Part::Singing as usize] + powers[Part::Drums as usize]) / all);
    }
    Ok(if singing >= LEAST_IN_A_SONG {
        crate::Kind::Band
    } else if band >= LEAST_IN_A_SONG {
        crate::Kind::Instrumental
    } else {
        crate::Kind::Piano
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_spectrum_gives_its_sound_back() {
        let samples: Vec<_> = (0..super::SEEN)
            .map(|i| (i as f32 * 0.05).sin() * (i as f32 * 0.0007).cos())
            .collect();
        let window = crate::spectrum::hann(super::FFT);
        let mut spectrum = vec![];
        super::spectrum(&samples, &window, &mut spectrum);
        let mut found = vec![0.0; super::SEEN];
        super::add_wave(&spectrum, &window, &mut found);
        // The frames that the network does not see are missing at the ends.
        for i in super::FFT..super::SEEN - super::FFT {
            assert!(
                (found[i] - samples[i]).abs() < 1e-3,
                "at {i}: {} for {}",
                found[i],
                samples[i]
            );
        }
    }

    #[test]
    fn what_is_not_a_number_is_no_sound() {
        let mut parts = vec![[vec![0.0, 0.5], vec![-0.5, 0.0]]; 2];
        assert!(super::is_sound(&parts));
        parts[1][0][1] = f32::NAN;
        assert!(!super::is_sound(&parts));
    }
}
