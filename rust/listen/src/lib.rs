//! Hear what is played and sung in a recording.

pub mod audio;
pub mod beats;
pub mod instruments;
pub mod model;
pub mod onsets;
pub mod piano;
pub mod song;
mod spectrum;
mod tokens;

/// What a recording is, which decides how it is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One piano.
    Piano,
    /// A band without a singer.
    Instrumental,
    /// A band with a singer.
    Band,
}

/// Notes and beats of a piano recording.
pub fn transcribe(
    models: &model::Models,
    sound: &audio::Sound,
) -> Result<scoregen_core::quantize::Transcription, scoregen_core::message::Message> {
    let evidence = beats::listen(models, sound)?;
    Ok(scoregen_core::quantize::Transcription {
        notes: piano::listen(models, sound)?,
        beat_logits: evidence.beats,
        downbeat_logits: evidence.downbeats,
    })
}

/// Tune, chords and groove of a band. `report` gets the share of the song that is written down.
pub fn lead(
    models: &model::Models,
    sound: &audio::Sound,
    report: impl FnMut(f64),
) -> Result<scoregen_core::lead::Lead<f32>, scoregen_core::message::Message> {
    let sheet = song::listen(models, sound, report)?;
    if sheet.beats.len() < 2 {
        return Err("error.no-beat".into());
    }
    let mut separator = instruments::Separator::new(models)?;
    let [left, right] = separator
        .separate(&instruments::ready(sound), &[instruments::Part::Bass])?
        .pop()
        .expect("one part was asked for");
    let bass = audio::Sound {
        rate: instruments::RATE,
        channels: vec![left, right],
    };
    let heard = |sound: &audio::Sound| sound.mono().at_rate(onsets::RATE, &audio::FINE).channels.remove(0);
    let volume = onsets::loudness(&heard(sound));
    let times: Vec<_> = (0..volume.len()).map(onsets::frame_time).collect();
    Ok(scoregen_core::lead::Lead {
        loudness: scoregen_core::lead::loudness(&sheet.beats, &times, &volume),
        bass_onsets: onsets::onsets(&heard(&bass)),
        vocal: sheet.vocal,
        instrumental: sheet.instrumental,
        chords: sheet.chords,
        beats: sheet.beats,
        downbeats: sheet.downbeats,
        sections: sheet.sections,
    })
}
