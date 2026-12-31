//! Which bars of a song make its short version: an introduction, the first verse, and all from the last chorus on.

const TICKS: i32 = crate::note::TICKS;
/// Most phrases are this many bars long, or twice that.
const PHRASE: usize = 4;
/// In seconds.
const INTRODUCTION: std::ops::RangeInclusive<f64> = 6.0..=12.0;
/// In seconds. Songs for television last some ninety. Below, a repeated passage is better than none.
const LENGTH: std::ops::RangeInclusive<f64> = 70.0..=120.0;
/// Share of the notes that a passage has in common with one that repeats it.
const SAME: f64 = 0.6;

/// What the analysis calls a passage that is sung, alone or with another one, as in "verse and pre-chorus".
const SUNG: [&str; 6] = ["verse", "rap", "pre-chorus", "chorus", "post-chorus", "bridge"];

fn is_any(name: &str, kinds: &[&str]) -> bool {
    name.split(" and ").any(|n| kinds.contains(&n))
}

/// What is heard of a song beside its notes.
pub struct Heard<'a> {
    /// In seconds, and one more for the end of the last beat.
    pub beats: &'a [f64],
    pub sections: &'a [(f64, f64, String)],
    pub chords: &'a [crate::lead::ChordSpan],
    /// By beat.
    pub loudness: Vec<f64>,
}

/// Bars of the song that stay together.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub start: i32,
    pub end: i32,
    /// Between these begin the notes of the tune. Before a jump, the upbeat to what the song goes on with there stays.
    pub tune: (i32, i32),
    /// Until here, the accompaniment is struck. What is struck last is held if that is before the end.
    pub strokes: i32,
    /// Until here, the last note of the tune may be held.
    pub held: i32,
    /// From here to its place in the short version.
    pub shift: i32,
}

impl Passage {
    pub fn carry(&self, notes: &[crate::note::Note]) -> Vec<crate::note::Note> {
        let is_inside = |n: &&crate::note::Note| {
            let (from, to) = if is_tune(n) {
                self.tune
            } else {
                (self.start, self.strokes)
            };
            (from..to).contains(&n.start)
        };
        // The band may begin something new with the chord that closes the song here.
        let closing = self.strokes - 1;
        let before = notes
            .iter()
            .filter(|n| !is_tune(n) && (closing - 4 * TICKS..closing).contains(&n.start));
        let loudest = before.map(|n| n.velocity).max().unwrap_or(i32::MAX);
        notes
            .iter()
            .filter(is_inside)
            .map(|&n| {
                let room = if is_tune(&n) { self.held } else { self.end } - n.start;
                let is_last = n.start + 1 == if is_tune(&n) { self.tune.1 } else { self.strokes };
                crate::note::Note {
                    start: n.start + self.shift,
                    duration: if is_last { room } else { n.duration.min(room) },
                    velocity: if is_last && !is_tune(&n) {
                        n.velocity.min(loudest)
                    } else {
                        n.velocity
                    },
                    ..n
                }
            })
            .collect()
    }
}

#[derive(Debug)]
pub struct Short {
    pub bars: Vec<crate::note::Bar>,
    pub beats: Vec<f64>,
    pub passages: Vec<Passage>,
}

/// `compose` gives this strength to the singer, and to an instrument that has the tune.
pub(crate) fn is_tune(n: &crate::note::Note) -> bool {
    n.velocity == 96
}

fn end(bar: &crate::note::Bar) -> i32 {
    bar.start + bar.beats * TICKS
}

struct Song<'a> {
    bars: &'a [crate::note::Bar],
    line: Vec<crate::note::Note>,
    heard: &'a Heard<'a>,
    beats: Vec<f64>,
    /// First bar and name.
    sections: Vec<(usize, &'a str)>,
    keys: Vec<i32>,
}

impl Song<'_> {
    fn seconds(&self, first: usize, stop: usize) -> f64 {
        let bars = &self.bars[first..stop];
        let [Some(a), Some(b)] = [bars.first(), bars.last()] else {
            return 0.0;
        };
        self.beats[(end(b) / TICKS) as usize] - self.beats[(a.start / TICKS) as usize]
    }

    fn chord(&self, at: i32) -> Option<&crate::lead::ChordSpan> {
        let time = self.beats.get((at / TICKS) as usize)? + 0.25 * crate::quantize::interval(&self.beats);
        self.heard.chords.iter().find(|c| c.start <= time && time < c.end)
    }

    fn is_same_chord(&self, a: i32, b: i32) -> bool {
        let triad = |at: i32| self.chord(at).map(|c| &c.tones[..c.tones.len().min(3)]);
        triad(a).is_some() && triad(a) == triad(b)
    }

    /// The share of the notes that the tune has in common in bars from `a` and from `b`.
    fn likeness(&self, a: usize, b: usize, count: usize) -> f64 {
        let (Some(first), Some(second)) = (self.bars.get(a..a + count), self.bars.get(b..b + count)) else {
            return 0.0;
        };
        if first.iter().zip(second).any(|(a, b)| a.beats != b.beats) {
            return 0.0;
        }
        let events = |bars: &[crate::note::Bar]| -> Vec<(i32, i32)> {
            let from = bars[0].start;
            let inside = self
                .line
                .iter()
                .filter(|n| from <= n.start && n.start < end(&bars[count - 1]));
            inside.map(|n| (n.start - from, n.pitch.rem_euclid(12))).collect()
        };
        let (first, second) = (events(first), events(second));
        let is_near = |a: &(i32, i32), b: &(i32, i32)| a.1 == b.1 && (a.0 - b.0).abs() <= TICKS / 8;
        let shared = first.iter().filter(|a| second.iter().any(|b| is_near(a, b))).count();
        2.0 * shared as f64 / (first.len() + second.len()).max(1) as f64
    }

    /// Whether two choruses are the same one in the same key. Of a chorus that is moved, neither chords nor notes are.
    fn is_same_chorus(&self, a: usize, b: usize) -> bool {
        let start = |i: usize| self.bars.get(i).map(|b| b.start);
        let is_same = |i: &usize| {
            let places = start(a + i).zip(start(b + i));
            places.is_some_and(|(a, b)| self.is_same_chord(a, b))
        };
        let chords = (0..PHRASE).filter(is_same).count() as f64 / PHRASE as f64;
        chords >= SAME || self.likeness(a, b, PHRASE) >= SAME
    }

    /// Where the phrase of a bar begins, with its upbeat.
    fn upbeat(&self, line: i32) -> i32 {
        // A long note at the end of the last phrase leads nowhere.
        let leads = self.line.iter().any(|n| (line - TICKS..line).contains(&n.start));
        let waits = self.line.windows(2).map(|w| (w[1].start - w[0].start, w[1].start));
        let near = waits.filter(|(wait, next)| next - wait < line && *next >= line - 2 * TICKS);
        let wait = near.max().filter(|w| leads && w.0 >= TICKS);
        wait.map_or(line, |w| w.1.min(line))
    }

    /// Whether a bar has a chord to rest on. The last one of a sound that fades out within a phrase has none.
    fn rests(&self, last: usize) -> bool {
        let start = self.bars[last].start;
        let is_held = last > 0 && self.is_same_chord(start, self.bars[last - 1].start);
        let major = (self.keys[last] * 7).rem_euclid(12);
        let is_home = |c: &crate::lead::ChordSpan| {
            let is_minor = (c.tones[1] - c.tones[0]).rem_euclid(12) == 3;
            c.tones[0] == if is_minor { (major + 9) % 12 } else { major }
        };
        is_held || self.chord(start).is_some_and(is_home)
    }

    fn is_phrase(&self, bar: usize) -> bool {
        let section = self.sections.iter().rev().find(|s| s.0 <= bar);
        section.is_some_and(|s| (bar - s.0).is_multiple_of(PHRASE))
    }

    /// Where the last note before a place ends.
    fn rings(&self, before: i32) -> i32 {
        let last = self.line.iter().rfind(|n| n.start < before);
        last.map_or(0, |n| n.start + n.duration)
    }

    /// How long the tune may ring on over the bar line in a jump to a bar.
    fn room(&self, land: usize) -> i32 {
        let start = self.bars[land].start;
        let next = self.line.iter().find(|n| n.start >= start);
        next.map_or(i32::MAX, |n| n.start - start)
    }

    /// Where to begin before the verse, which is not where the recording does if it takes its time.
    fn beginning(&self, verse: usize) -> usize {
        let before = self.sections.iter().rev().filter(|s| s.0 < verse);
        let own = before.take_while(|s| !is_any(s.1, &SUNG));
        let Some(first) = own.map(|s| s.0).last() else {
            return verse;
        };
        let is_all = !self.sections.iter().any(|s| s.0 < first);
        if self.seconds(if is_all { 0 } else { first }, verse) <= *INTRODUCTION.end() {
            return if is_all { 0 } else { first };
        }
        let level = |bars: std::ops::Range<usize>| {
            let beats = self.bars[bars.start].start / TICKS..end(&self.bars[bars.end - 1]) / TICKS;
            let levels = &self.heard.loudness;
            let own = &levels[(beats.start as usize).min(levels.len())..(beats.end as usize).min(levels.len())];
            own.iter().sum::<f64>() / own.len().max(1) as f64
        };
        // Phrases are counted from the start of the introduction or back from the verse. The band often comes in there.
        let phrases = (first + 2..verse).filter(|s| {
            let is_phrase = self.is_phrase(*s) || (verse - s).is_multiple_of(PHRASE);
            is_phrase && verse - s >= PHRASE && INTRODUCTION.contains(&self.seconds(*s, verse))
        });
        let rise = |s: &usize| level(*s..s + 2) / level(s - 2..*s).max(1e-9);
        phrases
            .max_by(|a, b| rise(a).total_cmp(&rise(b)))
            .unwrap_or(verse.saturating_sub(PHRASE).max(first))
    }

    /// Passages that come again right after themselves. The second one stays, because it leads on.
    fn repeats(&self, part: std::ops::Range<usize>) -> Vec<std::ops::Range<usize>> {
        let mut found = vec![];
        for a in part.clone().filter(|&i| self.is_phrase(i)) {
            for b in (a + PHRASE..part.end).filter(|&i| self.is_phrase(i)) {
                let count = (b - a).min(part.end - b);
                let is_same = 10 * count >= 6 * (b - a) && self.likeness(a, b, count) >= SAME;
                // What goes before leads to the first one.
                if count >= PHRASE && is_same && self.is_same_chord(self.bars[a].start, self.bars[b].start) {
                    found.push(a..b);
                }
            }
        }
        found.sort_by_key(|r| std::cmp::Reverse(r.len()));
        found
    }
}

/// The first verse, and the choruses from the first one after it, by those in a row.
fn verse_and_choruses(sections: &[(usize, &str)]) -> Option<(usize, Vec<Vec<usize>>)> {
    let is_verse = |s: &(usize, &str)| is_any(s.1, &["verse", "rap"]);
    let is_chorus = |s: &(usize, &str)| is_any(s.1, &["chorus"]);
    let first = sections.iter().position(is_verse)?;
    let chorus = first + sections[first..].iter().position(is_chorus)?;
    // Verses that an interlude separates from the chorus are others.
    let mut verse = chorus;
    for i in (first..chorus).rev() {
        if !is_any(sections[i].1, &SUNG) && sections[verse..chorus].iter().any(is_verse) {
            break;
        }
        verse = i;
    }
    let rows = sections[chorus..].chunk_by(|a, b| is_chorus(a) == is_chorus(b));
    let choruses = rows.filter(|r| is_chorus(&r[0]));
    Some((
        sections[verse].0,
        choruses.map(|r| r.iter().map(|s| s.0).collect()).collect(),
    ))
}

pub fn shorten(full: &crate::session::Song, heard: &Heard<'_>) -> Option<Short> {
    let last_sound = full.notes.iter().map(|n| n.start).max()?;
    // The run over a last chord in free time would be long for so short a piece.
    let closes = full.slowing.first().map_or(i32::MAX, |s| s.0);
    let bars = &full.bars[..full.bars.partition_point(|b| b.start <= closes)];
    let interval = crate::quantize::interval(heard.beats);
    if interval <= 0.0 || !interval.is_finite() || heard.chords.iter().any(|c| c.tones.len() < 2) {
        return None;
    }
    let mut beats = heard.beats.to_vec();
    let final_time = *beats.last()?;
    let missing = (end(bars.last()?) / TICKS + 1) as usize;
    beats.extend((1..=missing.saturating_sub(beats.len())).map(|i| final_time + interval * i as f64));
    let mut sections: Vec<(usize, &str)> = vec![];
    for (start, _, name) in heard.sections {
        let Some(bar) = crate::quantize::nearest_bar(*start, &beats, bars) else {
            continue;
        };
        sections.retain(|s| s.0 < bar);
        sections.push((bar, name));
    }
    let song = Song {
        bars,
        line: full.notes.iter().filter(|n| is_tune(n)).copied().collect(),
        heard,
        beats,
        sections,
        keys: crate::key::key_signatures(&full.notes, bars),
    };
    let (verse, choruses) = verse_and_choruses(&song.sections)?;
    let (chorus, last) = (choruses[0][0], *choruses.last()?.last()?);
    let sounds = full.notes.iter().map(|n| n.start).min()?;
    let first = song.beginning(verse).max(bars.partition_point(|b| end(b) <= sounds));
    if first >= chorus {
        return None;
    }
    // Where the recording fades out in a phrase, the one before is the last.
    let is_whole = |&i: &usize| song.is_phrase(i) && song.rings(song.upbeat(bars[i].start)) <= bars[i].start;
    let own_end = if closes < i32::MAX || song.rests(bars.partition_point(|b| b.start <= last_sound) - 1) {
        bars.len()
    } else {
        (last + 1..bars.len()).rfind(is_whole).unwrap_or(bars.len())
    };

    // What is played if these bars are left out, unless a jump would cut a note.
    let without = |left_out: &[std::ops::Range<usize>], stop: usize| {
        let mut parts: Vec<std::ops::Range<usize>> = vec![];
        for i in (first..stop).filter(|i| left_out.iter().all(|r| !r.contains(i))) {
            match parts.last_mut().filter(|p| p.end == i) {
                Some(part) => part.end += 1,
                None => parts.push(i..i + 1),
            }
        }
        let is_whole = parts.windows(2).all(|w| {
            let line = end(&bars[w[0].end - 1]);
            song.rings(line) - line <= song.room(w[1].start)
        });
        is_whole.then_some(parts)
    };
    let length = |parts: &[std::ops::Range<usize>]| -> f64 { parts.iter().map(|p| song.seconds(p.start, p.end)).sum() };
    // From the verse on to the chorus at `land`, without what is played twice.
    let from_chorus = |land: usize, stop: usize| {
        let between = chorus..land;
        let mut left_out = vec![between];
        let mut parts = without(&left_out, stop)?;
        for repeat in song.repeats(verse..chorus) {
            // Two that overlap would together leave out more than what comes again.
            if left_out.iter().any(|r| r.start < repeat.end && repeat.start < r.end) {
                continue;
            }
            left_out.push(repeat);
            match without(&left_out, stop).filter(|parts| length(parts) >= *LENGTH.start()) {
                Some(shorter) => parts = shorter,
                None => {
                    left_out.pop();
                }
            }
        }
        Some(parts)
    };
    let end_of = |run: &[usize]| {
        let after = song.sections.iter().find(|s| Some(&s.0) > run.last());
        after.map_or(own_end, |s| s.0)
    };
    let usual = end_of(&choruses[0]) - chorus;
    // A chorus that has moved to another key would come unprepared after the verse. One that is sung more often than
    // the first time is not begun until about as much of it is left.
    let later = choruses[1..].iter().rev().filter_map(|run| {
        let same = run.iter().filter(|&&c| song.is_same_chorus(chorus, c));
        same.min_by_key(|&&c| end_of(run).abs_diff(c + usual)).copied()
    });
    // Without the end of the recording, a chord of the band closes the song, the next one if this does not rest.
    let is_struck = |at: i32| full.notes.iter().any(|n| !is_tune(n) && n.start == at);
    let with_chord = |stop: usize| {
        let next = bars.get(stop).filter(|b| !song.rests(stop - 1) && is_struck(b.start));
        stop + usize::from(next.is_some())
    };
    let plays_on = later
        .chain([chorus])
        .filter_map(|c| from_chorus(c, with_chord(own_end)))
        .find(|parts| length(parts) <= *LENGTH.end());
    let (parts, stop) = if let Some(parts) = plays_on {
        (parts, own_end)
    } else {
        let stop = end_of(&choruses[0]);
        (from_chorus(chorus, with_chord(stop))?, stop)
    };

    let mut kept = vec![];
    let mut times = vec![0.0];
    let mut passages: Vec<Passage> = vec![];
    let mut at = 0;
    for part in &parts {
        let (start, until) = (bars[part.start].start, end(&bars[part.end - 1]));
        let mut tune = (start, until);
        let mut lead_in = 0;
        if passages.is_empty() && start > 0 {
            tune.0 = song.upbeat(start);
            lead_in = (start - tune.0 + TICKS - 1) / TICKS;
            if lead_in > 0 {
                kept.push(crate::note::Bar {
                    start: 0,
                    beats: lead_in,
                });
                at = lead_in * TICKS;
            }
        }
        if let Some(previous) = passages.last_mut() {
            previous.held += song.room(part.start).min(until - start);
        }
        let shift = at - start;
        for beat in start / TICKS - lead_in..until / TICKS {
            let length = song.beats[beat as usize + 1] - song.beats[beat as usize];
            times.push(times[times.len() - 1] + length);
        }
        kept.extend(bars[part.clone()].iter().map(|&b| crate::note::Bar {
            start: b.start + shift,
            ..b
        }));
        at = end(kept.last()?);
        passages.push(Passage {
            start,
            end: until,
            strokes: until,
            tune,
            held: until,
            shift,
        });
    }

    if let (Some(next), Some(passage)) = (bars.get(stop), passages.last_mut()) {
        passage.tune.1 = song.upbeat(next.start);
        let closing = bars[parts.last()?.end - 1].start;
        if is_struck(closing) {
            passage.strokes = closing + 1;
        }
    } else if let Some(passage) = passages.last_mut().filter(|p| closes < p.end) {
        passage.tune.1 = closes + 1;
        passage.strokes = closes + 1;
    }
    if kept.len() >= full.bars.len() {
        return None;
    }
    Some(Short {
        bars: kept,
        beats: times,
        passages,
    })
}
