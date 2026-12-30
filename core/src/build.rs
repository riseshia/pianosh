fn song(name: &str, score: crate::quantize::Quantized) -> crate::session::Song {
    crate::session::Song {
        name: name.to_owned(),
        notes: score.notes,
        easier: score.easier,
        stops: score.stops,
        bars: score.bars,
        seconds_per_beat: crate::quantize::interval(&score.beats),
        duration: score.beats[score.beats.len() - 1] - score.beats[0],
        tune: None,
        sections: vec![],
        slowing: vec![],
        paces: vec![],
        swing: crate::swing::STRAIGHT,
    }
}

pub fn from_transcription(name: &str, input: &crate::quantize::Transcription) -> Option<crate::session::Song> {
    Some(song(
        name,
        crate::quantize::in_common_time(crate::quantize::quantize(input)?),
    ))
}

/// Where the song goes on at clearly another tempo, with its share of the normal one.
fn paces(score: &crate::quantize::Quantized) -> Vec<(i32, f64)> {
    /// A shorter change is the freedom of the players, not another tempo.
    const BARS: usize = 4;
    const CLEAR: f64 = 0.08;
    let normal = crate::quantize::interval(&score.beats);
    let differs = |a: f64, b: f64| (a / b - 1.0).abs() > CLEAR;
    let share = |bar: &crate::note::Bar| {
        let first = (bar.start / crate::note::TICKS) as usize;
        let beats = score.beats.get(first..=first + bar.beats as usize)?;
        Some(normal * f64::from(bar.beats) / (beats[beats.len() - 1] - beats[0]))
    };
    let shares: Vec<f64> = score.bars.iter().map_while(share).collect();
    let mut paces = vec![];
    let mut now = 1.0;
    for (i, next) in shares.windows(BARS).enumerate() {
        let pace = crate::quantize::median(next.to_vec());
        if !differs(pace, now) || next.iter().any(|s| differs(*s, pace)) {
            continue;
        }
        now = if differs(pace, 1.0) { pace } else { 1.0 };
        // The beats before the first full bar belong to it.
        paces.push((if i <= 1 { 0 } else { score.bars[i].start }, now));
    }
    paces
}

fn sections(
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    score: &crate::quantize::Quantized,
) -> Vec<crate::phrases::Section> {
    let mut found: Vec<crate::phrases::Section> = vec![];
    let mut last = "";
    for (start, _, name) in &lead.sections {
        let pos = crate::quantize::ticks(*start, &score.beats);
        let distance = |i: usize| (score.bars[i].start as f64 - pos).abs();
        let Some(bar) = (0..score.bars.len()).min_by(|&i, &j| distance(i).total_cmp(&distance(j))) else {
            continue;
        };
        if let Some(prev) = found.last_mut() {
            if last == name || prev.first == bar {
                continue;
            }
            prev.stop = bar;
        }
        found.push(crate::phrases::Section {
            first: if found.is_empty() { 0 } else { bar },
            stop: score.bars.len(),
        });
        last = name;
    }
    found.retain(|s| s.stop > s.first);
    found
}

/// Leaves out the bars after the last sound, which a recording has while it dies away.
fn without_silent_end(score: &mut crate::quantize::Quantized) {
    let Some(end) = score.notes.iter().map(|n| n.start + n.duration).max() else {
        return;
    };
    score.bars.truncate(score.bars.partition_point(|b| b.start < end));
    if let Some(last) = score.bars.last() {
        score
            .beats
            .truncate((last.start / crate::note::TICKS + last.beats + 1) as usize);
    }
}

/// Clear Lead.vocal to omit the singer. Instrumental recordings keep the melody without marking a tune.
pub fn from_lead(
    name: &str,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    band: bool,
) -> Option<crate::session::Song> {
    let mut score = crate::compose::compose(lead)?;
    without_silent_end(&mut score);
    let tune = if band {
        crate::compose::sung_tune(lead, &score.notes, &score.beats)
    } else {
        None
    };
    let sections = sections(lead, &score);
    let paces = paces(&score);
    Some(crate::session::Song {
        tune,
        sections,
        paces,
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
            first: s.first,
        })
        .collect();
    sections.push(crate::phrases::Section {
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
    let mut paces: Vec<(i32, f64)> = vec![];
    for p in &cut.passages {
        let carried = crate::session::tempos_within(&full.paces, p.start, p.end);
        if !paces.is_empty() && carried.first().is_none_or(|c| c.0 > p.start) {
            paces.push((p.start + p.shift, 1.0));
        }
        paces.extend(carried.iter().map(|(position, share)| (position + p.shift, *share)));
    }
    let easier = full.easier.as_ref().map(|versions| {
        versions.each_ref().map(|notes| {
            // The chord that closes a version without a join is new.
            let closing = cut
                .notes
                .iter()
                .filter(|n| cut.passages.len() == 1 && n.start >= cut.passages[0].end);
            let carried = cut.passages.iter().flat_map(|p| p.carry(notes));
            carried.chain(closing.copied()).collect()
        })
    });
    let stops = cut.passages.iter().flat_map(|p| {
        // A version without a join closes with a chord of its own.
        let is_open = cut.notes.iter().all(|n| n.start < p.end + p.shift);
        let own = full.stops.iter().filter(|s| s.0 < p.end && p.start < s.1);
        own.map(move |&(from, to)| {
            let until = if is_open && to == i32::MAX {
                to
            } else {
                to.min(p.end) + p.shift
            };
            (from.max(p.start) + p.shift, until)
        })
    });
    let stops = stops.collect();
    Some(crate::session::Song {
        name: format!("{}.short", full.name),
        easier,
        stops,
        notes: cut.notes,
        bars: cut.bars,
        seconds_per_beat: crate::quantize::interval(&cut.beats),
        duration: cut.beats.last()? - cut.beats[0],
        tune,
        sections,
        slowing: cut.slowing,
        paces,
        swing: full.swing,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_slow_introduction_keeps_its_tempo() {
        let beats = |slow: usize| {
            let lengths = (0..60).map(move |i| if i < slow { 0.5 } else { 0.4 });
            let sum = lengths.scan(0.0, |at, l| {
                *at += l;
                Some(*at)
            });
            std::iter::once(0.0).chain(sum).collect::<Vec<f64>>()
        };
        let paces = |beats: Vec<f64>| {
            let bars = (0..15)
                .map(|i| crate::note::Bar {
                    start: i * 96,
                    beats: 4,
                })
                .collect();
            super::paces(&crate::quantize::Quantized {
                notes: vec![],
                easier: None,
                stops: vec![],
                bars,
                meter: 4,
                beats,
            })
        };
        let found = paces(beats(20));
        assert_eq!(found.iter().map(|p| p.0).collect::<Vec<_>>(), [0, 5 * 96]);
        assert!((found[0].1 - 0.8).abs() < 1e-9 && found[1].1 == 1.0, "{found:?}");
        // Two slow bars are not another tempo.
        assert_eq!(paces(beats(8)), []);
    }
}
