//! Hear what is played and sung in a recording.

pub mod audio;
pub mod bars;
pub mod bass;
pub mod beats;
pub mod device;
pub mod instruments;
pub mod model;
pub mod onsets;
pub mod piano;
pub mod song;
mod spectrum;
pub mod task;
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

/// Notes and beats of a piano recording, without its bars.
pub fn transcribe(
    models: &model::Models,
    sound: &audio::Sound,
) -> Result<scoregen_core::quantize::Transcription, scoregen_core::message::Message> {
    let evidence = beats::listen(models, sound)?;
    Ok(scoregen_core::quantize::Transcription {
        notes: piano::listen(models, sound, &piano::ALL)?,
        beat_logits: evidence.beats,
        downbeat_logits: evidence.downbeats,
        counted: None,
    })
}

/// The beats and bars of a piano recording with these notes, if they are clear.
pub fn count_bars(
    models: &model::Models,
    sound: &audio::Sound,
    notes: &[scoregen_core::quantize::PerformedNote],
) -> Result<Option<scoregen_core::beats::Counted>, scoregen_core::message::Message> {
    if notes.is_empty() {
        return Ok(None);
    }
    let strikes: Vec<_> = notes.iter().map(|n| n.onset).collect();
    let heard = bars::listen(models, sound)?;
    let counted = scoregen_core::bars::count(&heard, &strikes, &|| models.task().is_stopped());
    models.task().check()?;
    Ok(counted)
}

/// The sound of a band without its singer.
pub struct Parts {
    drums: audio::Sound,
    bass: audio::Sound,
    rest: audio::Sound,
}

/// The parts of a band, and its singer.
pub fn take_apart(
    models: &model::Models,
    sound: &audio::Sound,
) -> Result<(Parts, audio::Sound), scoregen_core::message::Message> {
    let mut separator = instruments::Separator::new(models)?;
    let mut found = separator
        .separate(&instruments::ready(sound), &instruments::PARTS)?
        .into_iter();
    let mut next = || audio::Sound {
        rate: instruments::RATE,
        channels: found.next().expect("all parts were asked for").into(),
    };
    let parts = Parts {
        drums: next(),
        bass: next(),
        rest: next(),
    };
    Ok((parts, next()))
}

fn heard(models: &model::Models, sound: &audio::Sound, rate: u32) -> Result<Vec<f32>, scoregen_core::message::Message> {
    models.task().check()?;
    Ok(sound.mono().at_rate(rate, &audio::FINE).channels.remove(0))
}

/// Tune, chords and groove of a band, and its parts. `report` gets the share of the song that is written down.
pub fn lead(
    models: &model::Models,
    sound: &audio::Sound,
    report: impl FnMut(f64),
) -> Result<(scoregen_core::lead::Lead<f32>, Parts), scoregen_core::message::Message> {
    let sheet = song::listen(models, sound, report)?;
    if sheet.beats.len() < 2 {
        return Err("error.no-beat".into());
    }
    let (parts, voice) = take_apart(models, sound)?;
    let volume = onsets::loudness(&heard(models, sound, onsets::RATE)?);
    let bass = heard(models, &parts.bass, onsets::RATE)?;
    let mut backing = heard(models, &parts.rest, onsets::RATE)?;
    backing.iter_mut().zip(&bass).for_each(|(sample, low)| *sample += low);
    let times: Vec<_> = (0..volume.len()).map(onsets::frame_time).collect();
    let by_beat = |volume: &[f32]| scoregen_core::lead::loudness(&sheet.beats, &times, volume);
    let stops = onsets::stops(&volume, &sheet.beats);
    let lead = scoregen_core::lead::Lead {
        loudness: by_beat(&volume),
        voice: by_beat(&onsets::loudness(&heard(models, &voice, onsets::RATE)?)),
        backing: by_beat(&onsets::loudness(&backing)),
        bass_onsets: onsets::onsets(&bass),
        vocal: sheet.vocal,
        instrumental: sheet.instrumental,
        chords: sheet.chords,
        beats: sheet.beats,
        downbeats: sheet.downbeats,
        sections: sheet.sections,
        stops,
        fills: vec![],
        band: scoregen_core::lead::Band::default(),
    };
    Ok((lead, parts))
}

/// What each part of the band plays.
pub fn band(
    models: &model::Models,
    parts: &Parts,
) -> Result<scoregen_core::lead::Band, scoregen_core::message::Message> {
    let strokes = onsets::onsets(&heard(models, &parts.bass, onsets::RATE)?);
    let drums = heard(models, &parts.drums, onsets::RATE)?;
    Ok(scoregen_core::lead::Band {
        bass: bass::listen(&heard(models, &parts.bass, bass::RATE)?, &strokes),
        kicks: onsets::strokes(&drums, onsets::KICK),
        snares: onsets::strokes(&drums, onsets::SNARE),
        others: piano::listen(models, &parts.rest, &piano::ALL)?,
    })
}

/// What the instruments play between these times. `others` is what is known of them for the whole song.
pub fn passages(
    models: &model::Models,
    sound: &audio::Sound,
    others: &[scoregen_core::quantize::PerformedNote],
    spans: &[(f64, f64)],
) -> Result<Vec<scoregen_core::quantize::PerformedNote>, scoregen_core::message::Message> {
    /// Seconds between the beginnings of a note that is heard twice.
    const SAME: f64 = 0.07;
    if spans.is_empty() {
        return Ok(vec![]);
    }
    // A little early or late is still on the beat.
    let spans: Vec<_> = spans.iter().map(|(from, to)| (from - 0.1, to - 0.1)).collect();
    let is_inside = |n: &scoregen_core::quantize::PerformedNote| spans.iter().any(|(a, b)| (*a..*b).contains(&n.onset));
    let own: Vec<_> = others.iter().copied().filter(is_inside).collect();
    // Separation takes some notes away with the voice, drums and bass. The spans are not cut out, for with less around
    // them the network puts more notes into the wrong octave.
    let mut found = piano::listen(models, sound, &spans)?;
    found.retain(|n| {
        let is_same =
            |m: &scoregen_core::quantize::PerformedNote| m.pitch == n.pitch && (m.onset - n.onset).abs() < SAME;
        is_inside(n) && !own.iter().any(is_same)
    });
    found.extend(own);
    Ok(found)
}
