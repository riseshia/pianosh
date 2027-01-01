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

/// Frames that two windows share at the least, for at its edges a window hears less of what is around.
const SHARED: usize = 30 * RATE;

/// The first frame of each window, and the frames that are taken from it.
fn windows(frames: usize) -> Vec<(usize, std::ops::Range<usize>)> {
    let count = frames.saturating_sub(SHARED).div_ceil(FRAMES - SHARED).max(1);
    let start = |i: usize| i * frames.saturating_sub(FRAMES) / (count - 1).max(1);
    // In the middle of what two windows share.
    let seam = |i: usize| (start(i - 1) + FRAMES + start(i)) / 2;
    (0..count)
        .map(|i| {
            let from = if i == 0 { 0 } else { seam(i) };
            let to = if i + 1 == count { frames } else { seam(i + 1) };
            (start(i), from..to)
        })
        .collect()
}

pub fn listen(
    models: &crate::model::Models,
    sound: &crate::audio::Sound,
) -> Result<scoregen_core::bars::Heard, scoregen_core::message::Message> {
    let sound = sound.mono().at_rate(crate::song::RATE, &crate::audio::PLAIN);
    let frames = sound.channels[0].len() * RATE / crate::song::RATE as usize;
    let windows = windows(frames);
    let times: Vec<_> = windows.iter().map(|w| w.0 as f64 / RATE as f64).collect();
    let (file, place, count) = WEIGHTS;
    let weights = crate::model::tensor(&[count], models.learned(file, place, count)?)?;
    let encoder = models.instead("model.layer_weight", weights);
    let mixed = crate::song::preferring_card(models, |on_card| {
        crate::song::encode(&encoder, &sound, &times, "bars_encoder", on_card)
    })?;
    // It goes from frame to frame, which a card is no faster at.
    let mut network = models.open("bars", crate::model::Device::Processor)?;
    let mut heard = scoregen_core::bars::Heard::default();
    for ((start, taken), mixed) in windows.iter().zip(&mixed) {
        let mixed = crate::model::values::<f32>(mixed)?;
        let taken = taken.start - start..taken.end - start;
        for piece in (0..taken.end).step_by(PIECE) {
            let seen = piece.saturating_sub(MARGIN)..(piece + PIECE + MARGIN).min(FRAMES);
            let new = piece.max(taken.start)..(piece + PIECE).min(taken.end);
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
    if rows.as_flattened().iter().any(|v| !v.is_finite()) {
        return Err("error.no-answer".into());
    }
    Ok(rows.iter().map(|row| row.map(f64::from)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_leave_nothing_out() {
        for frames in [
            0,
            1,
            100,
            FRAMES,
            FRAMES + 1,
            2 * FRAMES - SHARED,
            2 * FRAMES,
            5 * FRAMES - 5,
        ] {
            let windows = windows(frames);
            let mut known = 0;
            for (i, (start, taken)) in windows.iter().enumerate() {
                assert_eq!(taken.start, known);
                known = taken.end;
                assert!(*start + FRAMES >= taken.end);
                // Away from the edges, except where the recording begins or ends.
                assert!(i == 0 || taken.start >= start + SHARED / 2);
                assert!(i + 1 == windows.len() || taken.end + SHARED / 2 <= start + FRAMES);
            }
            assert_eq!(known, frames);
        }
    }
}
