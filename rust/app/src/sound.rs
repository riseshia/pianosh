//! Play an arrangement so that it can be judged by ear.

const RATE: i32 = 44100;
static PIANO: &[u8] = include_bytes!("../assets/UprightPianoKW-small-20190703.sf2");

struct Event {
    frame: usize,
    pitch: i32,
    /// None lets the key go.
    velocity: Option<i32>,
}

/// Sixteen bits, two channels, as a WAV file.
pub fn wav(notes: &[scoregen_core::sound::Sounding]) -> Result<Vec<u8>, scoregen_core::message::Message> {
    let font = rustysynth::SoundFont::new(&mut std::io::Cursor::new(PIANO))
        .map_err(|e| scoregen_core::message::Message::with("error.other", format!("{e:?}")))?;
    let settings = rustysynth::SynthesizerSettings::new(RATE);
    let mut synthesizer = rustysynth::Synthesizer::new(&std::sync::Arc::new(font), &settings)
        .map_err(|e| scoregen_core::message::Message::with("error.other", format!("{e:?}")))?;
    let frame = |seconds: f64| (seconds * f64::from(RATE)).round() as usize;
    let mut events: Vec<Event> = notes
        .iter()
        .flat_map(|n| {
            let pitch = n.note.pitch;
            [
                Event {
                    frame: frame(n.start),
                    pitch,
                    velocity: Some(n.note.velocity.clamp(30, 127)),
                },
                Event {
                    frame: frame(n.end),
                    pitch,
                    velocity: None,
                },
            ]
        })
        .collect();
    // A key that is struck again has to be let go first.
    events.sort_by_key(|e| (e.frame, e.velocity.is_some()));
    let last = events.last().map_or(0, |e| e.frame);
    let length = last + frame(scoregen_core::sound::RING);
    let (mut left, mut right) = (vec![0.0_f32; length], vec![0.0_f32; length]);
    let mut at = 0;
    for event in events {
        synthesizer.render(&mut left[at..event.frame], &mut right[at..event.frame]);
        at = event.frame;
        match event.velocity {
            Some(velocity) => synthesizer.note_on(0, event.pitch, velocity),
            None => synthesizer.note_off(0, event.pitch),
        }
    }
    synthesizer.render(&mut left[at..], &mut right[at..]);
    let loudest = left.iter().chain(&right).fold(1e-6_f32, |most, s| most.max(s.abs()));
    let scale = 0.9 * f32::from(i16::MAX) / loudest;
    let bytes = length as u32 * 4;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16_u32.to_le_bytes());
    out.extend(1_u16.to_le_bytes());
    out.extend(2_u16.to_le_bytes());
    out.extend((RATE as u32).to_le_bytes());
    out.extend((RATE as u32 * 4).to_le_bytes());
    out.extend(4_u16.to_le_bytes());
    out.extend(16_u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for (l, r) in left.iter().zip(&right) {
        out.extend(((l * scale) as i16).to_le_bytes());
        out.extend(((r * scale) as i16).to_le_bytes());
    }
    Ok(out)
}
