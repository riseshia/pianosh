fn song(name: &str, score: crate::quantize::Quantized) -> crate::session::Song {
    crate::session::Song {
        name: name.to_owned(),
        notes: score.notes,
        bars: score.bars,
        seconds_per_beat: crate::quantize::interval(&score.beats),
        duration: score.beats[score.beats.len() - 1] - score.beats[0],
        tune: None,
        sections: vec![],
        slowing: vec![],
        swing: crate::swing::STRAIGHT,
    }
}

pub fn from_transcription(name: &str, input: &crate::quantize::Transcription) -> Option<crate::session::Song> {
    Some(song(
        name,
        crate::quantize::in_common_time(crate::quantize::quantize(input)?),
    ))
}

fn sections(
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    score: &crate::quantize::Quantized,
) -> Vec<crate::phrases::Section> {
    let mut found: Vec<crate::phrases::Section> = vec![];
    for (start, _, name) in &lead.sections {
        let pos = crate::quantize::ticks(*start, &score.beats);
        let distance = |i: usize| (score.bars[i].start as f64 - pos).abs();
        let Some(bar) = (0..score.bars.len()).min_by(|&i, &j| distance(i).total_cmp(&distance(j))) else {
            continue;
        };
        if let Some(prev) = found.last_mut() {
            if prev.name == *name || prev.first == bar {
                continue;
            }
            prev.stop = bar;
        }
        found.push(crate::phrases::Section {
            name: name.clone(),
            first: if found.is_empty() { 0 } else { bar },
            stop: score.bars.len(),
        });
    }
    found.retain(|s| s.stop > s.first);
    found
}

/// Clear Lead.vocal to omit the singer. Instrumental recordings keep the melody without marking a tune.
pub fn from_lead(
    name: &str,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    band: bool,
) -> Option<crate::session::Song> {
    let score = crate::compose::compose(lead)?;
    let tune = if band {
        crate::compose::sung_tune(lead, &score.notes, &score.beats)
    } else {
        None
    };
    let sections = sections(lead, &score);
    Some(crate::session::Song {
        tune,
        sections,
        swing: crate::swing::swing(&score.beats, &lead.bass_onsets),
        ..song(name, score)
    })
}

/// The exported song omits the original beat times, section boundaries and closing chord.
pub fn short_version(
    full: &crate::session::Song,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
) -> Option<crate::session::Song> {
    let beats = crate::lead::edges(&lead.beats)?;
    let mut sections = lead.sections.clone();
    if full.tune.is_some() {
        let limit = beats.last()? + 60.0;
        for (a, b, _) in &mut sections {
            for t in [a, b] {
                *t = t.clamp(0.0, limit);
            }
        }
    }
    let cut = crate::shorten::shorten(&full.notes, &full.bars, &beats, &sections, lead.chords.last()?)?;
    let leave = cut.bars.partition_point(|b| b.start < cut.passages[0].end);
    let mut sections: Vec<_> = full
        .sections
        .iter()
        .filter(|s| s.first < leave)
        .map(|s| crate::phrases::Section {
            stop: s.stop.min(leave),
            ..s.clone()
        })
        .collect();
    sections.push(crate::phrases::Section {
        name: "outro".into(),
        first: leave,
        stop: cut.bars.len(),
    });
    let tune = full.tune.as_ref().map(|t| {
        let mut result = crate::arrange::Tune::default();
        for p in &cut.passages {
            result.notes.extend(p.carry(&t.notes));
            for &(a, b) in &t.spans {
                if a < p.end && b > p.start {
                    result.spans.push((a.max(p.start) + p.shift, b.min(p.end) + p.shift));
                }
            }
        }
        result
    });
    Some(crate::session::Song {
        name: format!("{}.short", full.name),
        notes: cut.notes,
        bars: cut.bars,
        seconds_per_beat: crate::quantize::interval(&cut.beats),
        duration: cut.beats.last()? - cut.beats[0],
        tune,
        sections,
        slowing: cut.slowing,
        swing: full.swing,
    })
}
