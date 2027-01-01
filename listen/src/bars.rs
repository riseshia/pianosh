//! Where beats and bars are in a recording of a piano, heard by the bar head of SheetSage2-Refined.
//!
//! It makes use of the same encoder as SheetSage2 in `song`, but weighs the layers in its own way.

/// Frames a second, and in a window.
const RATE: usize = 25;
const FRAMES: usize = crate::song::WINDOW as usize * RATE;
/// The head was trained on pieces of about a minute. So it gets this many frames at once, with some more on both sides.
const PIECE: usize = 60 * RATE;
const MARGIN: usize = 15 * RATE;
/// What the encoder says of a frame.
const WIDTH: usize = 1024;
/// Where the file of the head has its weights of the encoder's layers.
const WEIGHTS: (&str, u64, usize) = ("bars.safetensors", 2_591_784, 25);

/// The first frame of each window. The last one reaches back, for with little in it less would be understood.
fn windows(frames: usize) -> Vec<usize> {
    let mut starts: Vec<_> = (0..frames.max(1)).step_by(FRAMES).collect();
    if let Some(last) = starts.last_mut() {
        *last = (*last).min(frames.saturating_sub(FRAMES));
    }
    starts
}

pub fn listen(
    models: &crate::model::Models,
    sound: &crate::audio::Sound,
) -> Result<scoregen_core::bars::Heard, scoregen_core::message::Message> {
    let sound = sound.mono().at_rate(crate::song::RATE, &crate::audio::PLAIN);
    let frames = sound.channels[0].len() * RATE / crate::song::RATE as usize;
    let starts = windows(frames);
    let times: Vec<_> = starts.iter().map(|s| *s as f64 / RATE as f64).collect();
    let (file, place, count) = WEIGHTS;
    let weights = crate::model::tensor(&[count], models.learned(file, place, count)?)?;
    let encoder = models.instead("model.layer_weight", weights);
    let mixed = crate::song::preferring_card(models, |on_card| {
        crate::song::encode(&encoder, &sound, &times, "bars_encoder", on_card)
    })?;
    // It goes from frame to frame, which a card is no faster at.
    let mut network = models.open("bars", crate::model::Device::Processor)?;
    let mut heard = scoregen_core::bars::Heard::default();
    for (start, mixed) in starts.iter().zip(&mixed) {
        let mixed = crate::model::values::<f32>(mixed)?;
        let (known, end) = (heard.beats.len() - start, (frames - start).min(FRAMES));
        for piece in (0..end).step_by(PIECE) {
            let seen = piece.saturating_sub(MARGIN)..(piece + PIECE + MARGIN).min(FRAMES);
            let new = piece.max(known)..(piece + PIECE).min(end);
            if new.is_empty() {
                continue;
            }
            let frames = mixed[seen.start * WIDTH..seen.end * WIDTH].to_vec();
            let outputs = network.run([&crate::model::tensor(&[1, seen.len(), WIDTH], frames)?])?;
            let [beats, downbeats, late, lengths, left, units] = outputs.as_slice() else {
                return Err("error.no-answer".into());
            };
            let new = new.start - seen.start..new.end - seen.start;
            heard.beats.extend(rows(beats, &new)?.map(|[v]| v));
            heard.downbeats.extend(rows(downbeats, &new)?.map(|[v]| v));
            heard.late.extend(rows(late, &new)?.map(|[v]| v));
            heard.lengths.extend(rows(lengths, &new)?);
            heard.left.extend(rows(left, &new)?);
            heard.units.extend(rows(units, &new)?);
        }
    }
    Ok(heard)
}

fn rows<'a, const N: usize>(
    value: &'a ort::value::DynValue,
    frames: &std::ops::Range<usize>,
) -> Result<impl Iterator<Item = [f64; N]> + use<'a, N>, scoregen_core::message::Message> {
    let (rows, _) = crate::model::values::<f32>(value)?.as_chunks::<N>();
    let rows = rows.get(frames.clone()).ok_or("error.no-answer")?;
    Ok(rows.iter().map(|row| row.map(f64::from)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_leave_nothing_out() {
        for frames in [1, 100, FRAMES, FRAMES + 1, 3 * FRAMES - 5] {
            let starts = windows(frames);
            assert_eq!(starts[0], 0);
            assert!(starts.windows(2).all(|w| w[1] > w[0] && w[1] <= w[0] + FRAMES));
            assert!(starts[starts.len() - 1] + FRAMES >= frames);
            assert!(starts.len() == 1 || starts[starts.len() - 1] + FRAMES == frames);
        }
    }
}
