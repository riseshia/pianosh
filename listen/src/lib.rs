//! Hear what is played and sung in a recording.

pub mod audio;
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
    let parts = [
        instruments::Part::Bass,
        instruments::Part::Rest,
        instruments::Part::Singing,
    ];
    let mut found = separator.separate(&instruments::ready(sound), &parts)?.into_iter();
    let mut next = || audio::Sound {
        rate: instruments::RATE,
        channels: found.next().expect("three parts were asked for").into(),
    };
    let (bass, mut backing, voice) = (next(), next(), next());
    for (channel, low) in backing.channels.iter_mut().zip(&bass.channels) {
        channel.iter_mut().zip(low).for_each(|(sample, low)| *sample += low);
    }
    let heard = |sound: &audio::Sound| {
        models.task().check()?;
        Ok::<_, scoregen_core::message::Message>(sound.mono().at_rate(onsets::RATE, &audio::FINE).channels.remove(0))
    };
    let volume = onsets::loudness(&heard(sound)?);
    let times: Vec<_> = (0..volume.len()).map(onsets::frame_time).collect();
    let by_beat = |volume: &[f32]| scoregen_core::lead::loudness(&sheet.beats, &times, volume);
    let stops = onsets::stops(&volume, &sheet.beats);
    Ok(scoregen_core::lead::Lead {
        loudness: by_beat(&volume),
        voice: by_beat(&onsets::loudness(&heard(&voice)?)),
        backing: by_beat(&onsets::loudness(&heard(&backing)?)),
        bass_onsets: onsets::onsets(&heard(&bass)?),
        vocal: sheet.vocal,
        instrumental: sheet.instrumental,
        chords: sheet.chords,
        beats: sheet.beats,
        downbeats: sheet.downbeats,
        sections: sheet.sections,
        stops,
        fills: vec![],
        band: scoregen_core::lead::Band::default(),
    })
}

/// What each part of the band plays.
pub fn band(
    models: &model::Models,
    sound: &audio::Sound,
) -> Result<scoregen_core::lead::Band, scoregen_core::message::Message> {
    let parts = [
        instruments::Part::Drums,
        instruments::Part::Bass,
        instruments::Part::Rest,
    ];
    let mut separator = instruments::Separator::new(models)?;
    let mut found = separator.separate(&instruments::ready(sound), &parts)?.into_iter();
    let mut next = || audio::Sound {
        rate: instruments::RATE,
        channels: found.next().expect("three parts were asked for").into(),
    };
    let (drums, bass, rest) = (next(), next(), next());
    let heard = |sound: &audio::Sound, rate: u32| sound.mono().at_rate(rate, &audio::FINE).channels.remove(0);
    let strokes = onsets::onsets(&heard(&bass, onsets::RATE));
    let drums = heard(&drums, onsets::RATE);
    Ok(scoregen_core::lead::Band {
        bass: bass::listen(&heard(&bass, bass::RATE), &strokes),
        kicks: onsets::strokes(&drums, onsets::KICK),
        snares: onsets::strokes(&drums, onsets::SNARE),
        others: piano::listen(models, &rest)?,
    })
}

/// What the instruments play between these times. `others` is what is known of them for the whole song.
pub fn passages(
    models: &model::Models,
    sound: &audio::Sound,
    others: &[scoregen_core::quantize::PerformedNote],
    spans: &[(f64, f64)],
) -> Result<Vec<scoregen_core::quantize::PerformedNote>, scoregen_core::message::Message> {
    /// Seconds before and after. With less, the network puts more notes into the wrong octave.
    const AROUND: f64 = 16.0;
    /// Seconds between the beginnings of a note that is heard twice.
    const SAME: f64 = 0.07;
    if spans.is_empty() {
        return Ok(vec![]);
    }
    let rate = f64::from(sound.rate);
    let mut joined = audio::Sound {
        rate: sound.rate,
        channels: vec![vec![]; sound.channels.len()],
    };
    let mut places = vec![];
    for &(from, to) in spans {
        let first = ((from - AROUND).max(0.0) * rate) as usize;
        let last = (((to + AROUND) * rate) as usize).min(sound.channels[0].len());
        if first >= last {
            continue;
        }
        // The time in the song less that in what is joined.
        places.push((from, to, (first as f64 - joined.channels[0].len() as f64) / rate));
        for (joined, channel) in joined.channels.iter_mut().zip(&sound.channels) {
            joined.extend(&channel[first..last]);
        }
    }
    let whole = piano::listen(models, &joined)?;
    let mut found = vec![];
    for (from, to, by) in places {
        // A little early or late is still on the beat.
        let is_inside = |n: &scoregen_core::quantize::PerformedNote| (from - 0.1..to - 0.1).contains(&n.onset);
        let own: Vec<_> = others.iter().copied().filter(is_inside).collect();
        // Separation takes some notes away with the voice, drums and bass.
        let is_new = |n: &scoregen_core::quantize::PerformedNote| {
            !own.iter()
                .any(|m| m.pitch == n.pitch && (m.onset - n.onset).abs() < SAME)
        };
        let moved = whole.iter().map(|n| scoregen_core::quantize::PerformedNote {
            onset: n.onset + by,
            offset: n.offset + by,
            ..*n
        });
        found.extend(moved.filter(is_inside).filter(is_new));
        found.extend(&own);
    }
    Ok(found)
}
