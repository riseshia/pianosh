//! Audio files to samples.

/// Cover pictures of several megabytes come before the sound.
const DEEPEST_START: u32 = 64 << 20;

/// A sinc filter with a Kaiser window. Models hear the highest notes as they did when they were trained only with the
/// filter used then.
pub struct Filter {
    /// Length in samples of the lower rate.
    taps: f64,
    /// Share of the lower rate's range that is kept.
    cutoff: f64,
    beta: f64,
}

/// As ffmpeg does by default.
pub const PLAIN: Filter = Filter {
    taps: 32.0,
    cutoff: 0.97,
    beta: 9.0,
};
/// Like the high quality of soxr, which librosa uses.
pub const FINE: Filter = Filter {
    taps: 188.0,
    cutoff: 0.956,
    beta: 12.6,
};

#[derive(Clone)]
pub struct Sound {
    pub rate: u32,
    /// Samples of each channel, from -1 to 1.
    pub channels: Vec<Vec<f32>>,
}

impl Sound {
    pub fn seconds(&self) -> f64 {
        self.channels[0].len() as f64 / f64::from(self.rate)
    }

    pub fn mono(&self) -> Self {
        let share = 1.0 / self.channels.len() as f32;
        let mixed = (0..self.channels[0].len()).map(|i| self.channels.iter().map(|c| c[i]).sum::<f32>() * share);
        Self {
            rate: self.rate,
            channels: vec![mixed.collect()],
        }
    }

    /// One channel is heard from both sides, and only the first two of many.
    pub fn stereo(mut self) -> Self {
        if self.channels.len() == 1 {
            self.channels.push(self.channels[0].clone());
        }
        self.channels.truncate(2);
        self
    }

    pub fn at_rate(&self, rate: u32, filter: &Filter) -> Self {
        let channels = self.channels.iter().map(|c| resample(c, self.rate, rate, filter));
        Self {
            rate,
            channels: channels.collect(),
        }
    }
}

pub fn read(path: &std::path::Path) -> Result<Sound, scoregen_core::message::Message> {
    let file = std::fs::File::open(path).map_err(|e| scoregen_core::message::Message::with("error.open-file", e))?;
    let stream = symphonia::core::io::MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = symphonia::core::formats::probe::Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let unreadable = |e: symphonia::core::errors::Error| scoregen_core::message::Message::with("error.read-sound", e);
    let mut probe =
        symphonia::core::formats::probe::Probe::new_with_options(&symphonia::core::formats::probe::ProbeOptions {
            max_probe_depth: DEEPEST_START,
            ..Default::default()
        });
    symphonia::default::register_enabled_formats(&mut probe);
    let mut format = probe
        .probe(&hint, stream, Default::default(), Default::default())
        .map_err(unreadable)?;
    let track = format
        .default_track(symphonia::core::formats::TrackType::Audio)
        .ok_or("error.no-sound")?;
    let id = track.id;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or("error.unknown-format")?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &Default::default())
        .map_err(unreadable)?;
    let mut sound = Sound {
        rate: 0,
        channels: vec![],
    };
    let mut interleaved: Vec<f32> = vec![];
    while let Some(packet) = format.next_packet().map_err(unreadable)? {
        if packet.track_id != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // A damaged packet is left out, as players do.
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(e) => return Err(unreadable(e)),
        };
        let count = decoded.spec().channels().count();
        sound.rate = decoded.spec().rate();
        sound.channels.resize(count, vec![]);
        interleaved.resize(decoded.samples_interleaved(), 0.0);
        decoded.copy_to_slice_interleaved(&mut interleaved);
        for frame in interleaved.chunks_exact(count) {
            for (channel, sample) in sound.channels.iter_mut().zip(frame) {
                channel.push(*sample);
            }
        }
    }
    if sound.channels.first().is_none_or(|c| c.len() < sound.rate as usize) {
        return Err("error.too-short".into());
    }
    Ok(sound)
}

/// Zeroth-order modified Bessel function of the first kind.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for i in 1.. {
        term *= (x / (2.0 * f64::from(i))).powi(2);
        sum += term;
        if term < sum * 1e-16 {
            break;
        }
    }
    sum
}

fn common_divisor(a: usize, b: usize) -> usize {
    if b == 0 { a } else { common_divisor(b, a % b) }
}

fn resample(samples: &[f32], from: u32, to: u32, filter: &Filter) -> Vec<f32> {
    if from == to {
        return samples.to_vec();
    }
    let divisor = common_divisor(from as usize, to as usize);
    let (step, phases) = (from as usize / divisor, to as usize / divisor);
    let narrowed = (f64::from(to) * filter.cutoff / f64::from(from)).min(1.0);
    let taps = (filter.taps / narrowed).ceil() as usize;
    let centre = (taps - 1) / 2;
    let kernels: Vec<Vec<f32>> = (0..phases)
        .map(|phase| {
            let weight = |i: usize| {
                let distance = i as f64 - centre as f64 - phase as f64 / phases as f64;
                let x = std::f64::consts::PI * distance * narrowed;
                let sinc = if x == 0.0 { 1.0 } else { x.sin() / x };
                let from_centre = 2.0 * distance / taps as f64;
                sinc * bessel(filter.beta * (1.0 - from_centre * from_centre).max(0.0).sqrt())
            };
            let weights: Vec<_> = (0..taps).map(weight).collect();
            let sum: f64 = weights.iter().sum();
            weights.iter().map(|w| (w / sum) as f32).collect()
        })
        .collect();
    let samples = crate::spectrum::padded(samples, centre, taps, crate::spectrum::Edge::Silent);
    let count = ((samples.len() - centre - taps) * phases).div_ceil(step);
    let at = |i: usize| {
        let (first, phase) = (i * step / phases, i * step % phases);
        // Lanes let the compiler add many products at once.
        let mut lanes = [0.0_f32; 16];
        let (kernel, heard) = (&kernels[phase], &samples[first..first + taps]);
        for (k, h) in kernel.chunks(16).zip(heard.chunks(16)) {
            for ((lane, k), h) in lanes.iter_mut().zip(k).zip(h) {
                *lane += k * h;
            }
        }
        lanes.iter().sum()
    };
    (0..count).map(at).collect()
}

#[cfg(test)]
mod tests {
    fn tone(rate: u32, hertz: f64) -> Vec<f32> {
        let angle = |i| 2.0 * std::f64::consts::PI * hertz * f64::from(i) / f64::from(rate);
        (0..rate).map(|i| angle(i).sin() as f32).collect()
    }

    #[test]
    fn a_tone_stays_the_same_at_another_rate() {
        for filter in [super::PLAIN, super::FINE] {
            for (from, to) in [
                (44100, 22050),
                (48000, 24000),
                (44100, 24000),
                (48000, 44100),
                (22050, 44100),
            ] {
                let found = super::resample(&tone(from, 440.0), from, to, &filter);
                assert_eq!(found.len(), to as usize);
                let expected = tone(to, 440.0);
                // The ends hear the silence outside.
                for i in 1000..to as usize - 1000 {
                    assert!((found[i] - expected[i]).abs() < 2e-3, "{from} to {to} at {i}");
                }
            }
        }
    }

    #[test]
    fn what_the_lower_rate_cannot_hold_is_gone() {
        let found = super::resample(&tone(44100, 15000.0), 44100, 22050, &super::FINE);
        assert!(found[1000..21000].iter().all(|s| s.abs() < 1e-3));
    }
}
