fn song(name: &str, score: crate::quantize::Quantized) -> crate::session::Song {
    crate::session::Song {
        name: name.to_owned(),
        notes: score.notes,
        easier: score.easier,
        heard: None,
        left: None,
        easy_left: score.easy_left,
        stops: score.stops,
        bars: score.bars,
        seconds_per_beat: crate::quantize::interval(&score.beats),
        duration: score.beats[score.beats.len() - 1] - score.beats[0],
        tune: None,
        sections: vec![],
        slowing: score.slowing,
        paces: vec![],
        harmony: vec![],
        swing: crate::swing::STRAIGHT,
    }
}

/// How `from_lead` and `from_transcription` write. Raise the number by one, by hand, in the release in which one of them
/// writes other notes for the same recording: the app then offers to write older songs anew. What is made when a song
/// is opened, such as the styles and the engraving, reaches them anyway. What `listen` hears does not, even then, because
/// it is kept. Songs from before there were numbers have 0.
pub const ARRANGING: u32 = 2;
pub const TRANSCRIBING: u32 = 0;

pub fn from_transcription(name: &str, input: &crate::quantize::Transcription) -> Option<crate::session::Song> {
    let score = crate::quantize::in_common_time(crate::quantize::quantize(input)?);
    let paces = if input.counted.is_some() { paces(&score) } else { vec![] };
    Some(crate::session::Song {
        paces,
        ..song(name, score)
    })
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
        let Some(bar) = crate::quantize::nearest_bar(*start, &score.beats, &score.bars) else {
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
    let mut paces = paces(&score);
    if let Some(&(closes, _)) = score.slowing.first() {
        paces.retain(|p| p.0 < closes);
        // The ending is played at the tempo that it was measured from, whatever goes before.
        let last = paces.last().map_or(1.0, |p| p.1);
        for (_, share) in &mut score.slowing {
            *share /= last;
        }
    }
    let same = |a: &crate::lead::ChordSpan, b: &crate::lead::ChordSpan| (&a.tones, a.bass) == (&b.tones, b.bass);
    let place = |time: f64| crate::compose::rounded(time, &score.beats, crate::note::TICKS / 2);
    let chords = lead.chords.chunk_by(same);
    let harmony = chords.map(|c| crate::restyle::Change {
        start: place(c[0].start),
        end: place(c[c.len() - 1].end),
        bass: c[0].bass,
        chord: c[0].tones.clone(),
    });
    let song = crate::session::Song {
        tune,
        sections,
        paces,
        harmony: harmony.collect(),
        swing: crate::swing::swing(&score.beats, &lead.bass_onsets),
        ..song(name, score)
    };
    Some(composed(&song, lead).unwrap_or(song))
}

/// The song as a piano version that is composed of its tune, its chords and the rhythm of its band.
fn composed(
    song: &crate::session::Song,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
) -> Option<crate::session::Song> {
    let over = |left: Vec<crate::note::Note>| Some((crate::right::hand(song, lead, &left)?, left));
    let heard = song.hands();
    // Each hand needs to know the other one. What the band plays below is near enough to begin with.
    let (right, _) = over(heard.1.clone())?;
    let (mut right, mut left) = over(crate::plan::hand(song, lead, &right)?)?;
    for (from, to) in rests(song) {
        let is_within = |n: &&crate::note::Note| !crate::shorten::is_tune(n) && (from..to).contains(&n.start);
        for (own, heard) in [(&mut right, &heard.0), (&mut left, &heard.1)] {
            own.retain(|n| !is_within(&n));
            own.extend(heard.iter().filter(is_within));
        }
    }
    let places = left.iter().map(crate::note::place).collect();
    let mut notes = [right, left].concat();
    notes.sort_by_key(|n| (n.start, n.pitch));
    Some(crate::session::Song {
        notes,
        heard: Some(song.notes.clone()),
        left: Some(places),
        ..song.clone()
    })
}

/// Where nothing is struck besides the tune: until the band begins, and where it holds one chord for more than a bar,
/// from its stroke to the next one. If that is in the second half of a bar, the rest of the bar belongs to it, for a few
/// strokes alone do not make an accompaniment.
fn rests(song: &crate::session::Song) -> Vec<(i32, i32)> {
    let band = song.notes.iter().filter(|n| !crate::shorten::is_tune(n));
    let mut strokes: Vec<i32> = band.map(|n| n.start).collect();
    strokes.extend(song.bars.last().map(|b| crate::restyle::bar_end(*b)));
    strokes.sort_unstable();
    let bar = song
        .bars
        .iter()
        .map(|b| b.beats * crate::note::TICKS)
        .max()
        .unwrap_or(0);
    let held = strokes.windows(2).filter(|w| w[1] - w[0] > bar).map(|w| (w[0], w[1]));
    let to_the_bar = |(from, to)| {
        let bar = song.bars.iter().rfind(|b| b.start <= to);
        let is_late = bar.filter(|b| 2 * (to - b.start) >= b.beats * crate::note::TICKS);
        (from, is_late.map_or(to, |b| crate::restyle::bar_end(*b)))
    };
    [(0, strokes[0])].into_iter().chain(held).map(to_the_bar).collect()
}

/// Which bars the short version has.
pub fn shortened(
    full: &crate::session::Song,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
) -> Option<crate::shorten::Short> {
    let heard = crate::shorten::Heard {
        beats: &crate::lead::edges(&lead.beats)?,
        sections: &lead.sections,
        chords: &lead.chords,
        loudness: lead.loudness.iter().map(|l| (*l).into()).collect(),
    };
    crate::shorten::shorten(full, &heard)
}

/// A song that takes less time.
pub fn short_version(
    full: &crate::session::Song,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
) -> Option<crate::session::Song> {
    let cut = shortened(full, lead)?;
    let carried = |notes: &[crate::note::Note]| {
        let mut all = std::collections::BTreeMap::new();
        for n in cut.passages.iter().flat_map(|p| p.carry(notes)) {
            all.entry((n.start, n.pitch)).or_insert(n);
        }
        all.into_values().collect::<Vec<_>>()
    };
    let mut sections: Vec<crate::phrases::Section> = vec![];
    let mut last = None;
    for p in &cut.passages {
        for (s, section) in full.sections.iter().enumerate() {
            let begins = full.bars[section.first].start.max(p.start);
            let ends = full.bars.get(section.stop).map_or(i32::MAX, |b| b.start).min(p.end);
            if begins >= ends {
                continue;
            }
            // An upbeat before the first bar belongs to the first section.
            let first = if sections.is_empty() { 0 } else { begins + p.shift };
            let first = cut.bars.partition_point(|b| b.start < first);
            if last != Some(s) {
                if let Some(previous) = sections.last_mut() {
                    previous.stop = first;
                }
                sections.push(crate::phrases::Section {
                    first,
                    stop: cut.bars.len(),
                });
                last = Some(s);
            }
        }
    }
    let tune = full.tune.as_ref().map(|t| {
        let spans = cut.passages.iter().flat_map(|p| {
            let (from, to) = (p.tune.0, p.tune.1.min(p.end));
            let inside = t.spans.iter().filter(move |s| s.0 < to && from < s.1);
            inside.map(move |s| (s.0.max(from) + p.shift, s.1.min(p.end) + p.shift))
        });
        crate::arrange::Tune {
            notes: carried(&t.notes),
            spans: spans.collect(),
        }
    });
    let mut paces: Vec<(i32, f64)> = vec![];
    for p in &cut.passages {
        let carried = crate::session::tempos_within(&full.paces, p.start, p.end);
        if !paces.is_empty() && carried.first().is_none_or(|c| c.0 > p.start) {
            paces.push((p.start + p.shift, 1.0));
        }
        paces.extend(carried.iter().map(|(position, share)| (position + p.shift, *share)));
    }
    if let Some(first) = paces
        .first_mut()
        .filter(|f| f.0 == cut.passages[0].start + cut.passages[0].shift)
    {
        first.0 = 0;
    }
    let harmony = cut.passages.iter().flat_map(|p| {
        let inside = full.harmony.iter().filter(|c| c.start < p.end && p.start < c.end);
        inside.map(|c| crate::restyle::Change {
            start: c.start.max(p.start) + p.shift,
            end: c.end.min(p.end) + p.shift,
            ..c.clone()
        })
    });
    let mut stops: Vec<(i32, i32)> = vec![];
    for p in &cut.passages {
        for &(from, to) in full.stops.iter().filter(|s| s.0 < p.end && p.start < s.1) {
            let to = if to == i32::MAX { to } else { to.min(p.end) + p.shift };
            stops.push((from.max(p.start) + p.shift, to));
        }
        if p.strokes < p.end {
            stops.retain(|s| s.1 < p.strokes + p.shift);
            stops.push((p.strokes + p.shift, i32::MAX));
        }
    }
    Some(crate::session::Song {
        name: format!("{}.short", full.name),
        easier: full
            .easier
            .as_ref()
            .map(|versions| versions.each_ref().map(|n| carried(n))),
        heard: full.heard.as_ref().map(|n| carried(n)),
        left: full
            .left
            .as_ref()
            .map(|_| carried(&full.hands().1).iter().map(crate::note::place).collect()),
        easy_left: full
            .easy_left
            .as_ref()
            .zip(full.easier.as_ref())
            .map(|(places, [_, easy])| {
                let (_, left) = crate::note::parted(easy, places);
                carried(&left).iter().map(crate::note::place).collect()
            }),
        stops,
        notes: carried(&full.notes),
        seconds_per_beat: crate::quantize::interval(&cut.beats),
        duration: cut.beats.last()? - cut.beats[0],
        bars: cut.bars,
        tune,
        sections,
        slowing: vec![],
        paces,
        harmony: harmony.collect(),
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
                easy_left: None,
                slowing: vec![],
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
