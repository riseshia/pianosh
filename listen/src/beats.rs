//! How likely each moment is a beat or the first of a bar, heard by Beat This!.

const RATE: u32 = 22050;
const FFT: usize = 1024;
const HOP: usize = 441;
const BANDS: usize = 128;
/// Frames seen at once, and how many of them at each end are not to be trusted.
const SEEN: usize = 1500;
const BORDER: usize = 6;

pub struct Evidence {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
}

fn spectrogram(samples: &[f32]) -> Vec<Vec<f32>> {
    let bank = crate::spectrum::MelBank::new(
        f64::from(RATE),
        FFT,
        BANDS,
        30.0..11000.0,
        crate::spectrum::MelScale::Slaney,
        crate::spectrum::Bands::EqualPeaks,
    );
    let window = crate::spectrum::hann(FFT);
    let scale = 1.0 / (FFT as f32).sqrt();
    let mut rows = vec![];
    crate::spectrum::transform(samples, &window, HOP, crate::spectrum::Edge::Mirrored, |_, spectrum| {
        let size: Vec<_> = spectrum.iter().map(|c| c.norm() * scale).collect();
        rows.push(bank.apply(&size).map(|m| (1000.0 * m).ln_1p()).collect());
    });
    rows
}

pub fn listen(
    models: &crate::model::Models,
    sound: &crate::audio::Sound,
) -> Result<Evidence, scoregen_core::message::Message> {
    let rows = spectrogram(&sound.mono().at_rate(RATE, &crate::audio::FINE).channels[0]);
    let mut network = models.open("beats.onnx", crate::model::Device::Graphics)?;
    let trusted = SEEN - 2 * BORDER;
    let mut starts: Vec<_> = (0..rows.len()).step_by(trusted).collect();
    if rows.len() > trusted
        && let Some(last) = starts.last_mut()
    {
        *last = rows.len() - trusted;
    }
    let mut evidence = Evidence {
        beats: vec![0.0; rows.len()],
        downbeats: vec![0.0; rows.len()],
    };
    // Where two parts overlap, the earlier one counts.
    for start in starts.into_iter().rev() {
        let frames = trusted.min(rows.len() - start);
        let row = |i: usize| (start + i).checked_sub(BORDER).and_then(|i| rows.get(i));
        let silence = vec![0.0; BANDS];
        let seen = (0..frames + 2 * BORDER)
            .flat_map(|i| row(i).unwrap_or(&silence))
            .copied()
            .collect();
        let input = crate::model::tensor(&[1, frames + 2 * BORDER, BANDS], seen)?;
        let outputs = network.run([&input])?;
        for (kept, output) in [&mut evidence.beats, &mut evidence.downbeats].into_iter().zip(&outputs) {
            let found = &crate::model::values::<f32>(output)?[BORDER..BORDER + frames];
            for (k, f) in kept[start..].iter_mut().zip(found) {
                *k = f64::from(*f);
            }
        }
    }
    Ok(evidence)
}
