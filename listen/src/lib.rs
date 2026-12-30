//! Hear what is played and sung in a recording.

pub mod audio;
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
    })
}

/// What the instruments other than bass and drums play between these times.
pub fn passages(
    models: &model::Models,
    sound: &audio::Sound,
    spans: &[(f64, f64)],
) -> Result<Vec<scoregen_core::quantize::PerformedNote>, scoregen_core::message::Message> {
    /// Seconds before and after. With less, the networks put more notes into the wrong octave.
    const AROUND: f64 = 16.0;
    /// Seconds between the beginnings of a note that is heard twice.
    const SAME: f64 = 0.07;
    if spans.is_empty() {
        return Ok(vec![]);
    }
    let sound = instruments::ready(sound);
    let rate = f64::from(instruments::RATE);
    let mut separator = instruments::Separator::new(models)?;
    let mut separated = audio::Sound {
        rate: instruments::RATE,
        channels: vec![vec![], vec![]],
    };
    let mut whole = separated.clone();
    let mut places = vec![];
    for &(from, to) in spans {
        let first = ((from - AROUND).max(0.0) * rate) as usize;
        let last = (((to + AROUND) * rate) as usize).min(sound.channels[0].len());
        if first >= last {
            continue;
        }
        let part = audio::Sound {
            rate: instruments::RATE,
            channels: sound.channels.iter().map(|c| c[first..last].to_vec()).collect(),
        };
        let mut found = separator.separate(&part, &[instruments::Part::Rest])?;
        // The time in the song less that in what is joined.
        places.push((from, to, (first as f64 - whole.channels[0].len() as f64) / rate));
        let rest = found.pop().expect("one part was asked for");
        for (joined, new) in [(&mut separated, rest.as_slice()), (&mut whole, &part.channels)] {
            for (channel, new) in joined.channels.iter_mut().zip(new) {
                channel.extend(new);
            }
        }
    }
    let mut notes = piano::listen(models, &separated)?;
    // Separation takes some notes away with the voice, drums and bass.
    for n in piano::listen(models, &whole)? {
        let is_same =
            |m: &scoregen_core::quantize::PerformedNote| m.pitch == n.pitch && (m.onset - n.onset).abs() < SAME;
        if !notes.iter().any(is_same) {
            notes.push(n);
        }
    }
    let moved = |(from, to, by): (f64, f64, f64)| {
        notes
            .iter()
            .map(move |n| scoregen_core::quantize::PerformedNote {
                onset: n.onset + by,
                offset: n.offset + by,
                ..*n
            })
            // A little early or late is still on the beat.
            .filter(move |n| (from - 0.1..to - 0.1).contains(&n.onset))
    };
    Ok(places.into_iter().flat_map(moved).collect())
}
