//! Which bars of a song make its short version: an introduction, a verse and a chorus, and the last phrase.

const TICKS: i32 = crate::note::TICKS;
/// Most phrases are this many bars long, or twice that.
const PHRASE: usize = 4;
/// In seconds.
const INTRODUCTION: std::ops::RangeInclusive<f64> = 6.0..=12.0;
const LONGEST_ENDING: f64 = 18.0;
/// Below this many seconds, a repeated passage is better than none.
const SHORTEST: f64 = 45.0;
/// Bars that are left of the verses and of the chorus.
const FEWEST: usize = 7;
/// Share of the notes that a passage has in common with one that repeats it. A chorus often comes again with another
/// second half, which would be lost.
const SAME_VERSE: f64 = 0.6;
const SAME_CHORUS: f64 = 0.66;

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
    /// Between these begin the notes of the tune, because an upbeat goes with its phrase.
    pub tune: (i32, i32),
    /// Until here, its last note may be held.
    pub held: i32,
    /// From here to its place in the short version.
    pub shift: i32,
}

impl Passage {
    pub fn carry(&self, notes: &[crate::note::Note]) -> Vec<crate::note::Note> {
        let is_inside = |n: &&crate::note::Note| {
            let (from, to) = if is_tune(n) { self.tune } else { (self.start, self.end) };
            (from..to).contains(&n.start)
        };
        notes
            .iter()
            .filter(is_inside)
            .map(|&n| crate::note::Note {
                start: n.start + self.shift,
                duration: n.duration.min(if is_tune(&n) { self.held } else { self.end } - n.start),
                ..n
            })
            .collect()
    }
}

/// A last chord for a song whose recording does not give one.
#[derive(Clone, Debug)]
pub struct Closing {
    pub bar: crate::note::Bar,
    chord: crate::lead::ChordSpan,
}

impl Closing {
    /// The notes with only this chord below the tune of the last bar. The tune's last note is on top of it, tied or
    /// struck again.
    pub fn end(&self, notes: &mut Vec<crate::note::Note>) {
        let start = self.bar.start;
        notes.retain(|n| n.start < start || is_tune(n));
        let line = notes.iter().filter(|n| is_tune(n));
        let sounds = |n: &&crate::note::Note| n.start + n.duration > start;
        let above = line.clone().filter(sounds).map(|n| n.pitch).min();
        let latest = line.max_by_key(|n| n.start).map_or(72, |n| n.pitch);
        let top = above.unwrap_or(latest + 1);
        let is_tone = |pitch: &i32| self.chord.tones.iter().take(3).any(|t| (pitch - t) % 12 == 0);
        let bass = 36 + self.chord.bass.rem_euclid(12);
        let low = [bass, bass + 12];
        let high = (bass + 13..top).rev().filter(is_tone).take(3);
        let pitches = high.filter(|p| top - p <= 12).chain(low).filter(|p| *p < top);
        // As strong as the accompaniment before it.
        let before = notes.iter().filter(|n| !is_tune(n)).max_by_key(|n| n.start);
        let velocity = before.map_or(60, |n| n.velocity);
        let held: Vec<_> = pitches
            .map(|pitch| crate::note::Note {
                start,
                duration: self.bar.beats * TICKS,
                pitch,
                velocity,
                onset: 0.0,
            })
            .collect();
        notes.extend(held);
    }
}

/// How a player slows down before a last chord at `end`: as a runner comes to a stop, whose speed falls evenly with
/// the time (Friberg and Sundberg, 1999).
fn slowing(end: i32, seconds_per_beat: f64) -> Vec<(i32, f64)> {
    const SECONDS: f64 = 3.0;
    /// Share of the tempo that is left at the last chord.
    const LAST: f64 = 0.6;
    const STEP: i32 = TICKS / 2;
    let steps = ((SECONDS / seconds_per_beat) as i32 * TICKS / STEP).min(end / STEP);
    let share = |i: i32| (1.0 - f64::from(i) / f64::from(steps) * (1.0 - LAST * LAST)).sqrt();
    (1..=steps).map(|i| (end - (steps - i) * STEP, share(i))).collect()
}

#[derive(Debug)]
pub struct Short {
    pub bars: Vec<crate::note::Bar>,
    pub beats: Vec<f64>,
    pub passages: Vec<Passage>,
    /// Where the last phrase of the recording begins in the song, if it follows a jump.
    pub ending: Option<i32>,
    /// None where the recording gives the end. Nothing is added to that.
    pub closing: Option<Closing>,
    pub slowing: Vec<(i32, f64)>,
}

/// `compose` gives this strength to the singer, and to an instrument that has the tune.
fn is_tune(n: &crate::note::Note) -> bool {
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

    /// The longest wait between two notes of the tune near a bar line, as length and the note after it. The first note
    /// has to be within two beats after the bar line, or the second one within two beats before it.
    fn wait(&self, line: i32, is_after: bool) -> Option<(i32, i32)> {
        let waits = self.line.windows(2).map(|w| (w[0].start, w[1].start));
        let near = waits.filter(|&(last, next)| {
            if is_after {
                (line..line + 2 * TICKS).contains(&last)
            } else {
                last < line && next >= line - 2 * TICKS
            }
        });
        near.map(|(last, next)| (next - last, next)).max()
    }

    /// Where the phrase of a bar begins, with its upbeat.
    fn upbeat(&self, line: i32) -> i32 {
        // A long note at the end of the last phrase leads nowhere.
        let leads = self.line.iter().any(|n| (line - TICKS..line).contains(&n.start));
        let wait = self.wait(line, false).filter(|w| leads && w.0 >= TICKS);
        wait.map_or(line, |w| w.1.min(line))
    }

    /// Where the phrase before a bar line ends if it comes to rest only after it.
    fn rest(&self, line: i32) -> Option<i32> {
        let before = self.wait(line, false)?.0;
        let after = self.wait(line, true)?;
        (after.0 > before && before <= 3 * TICKS / 2).then_some(after.1)
    }

    /// The bars from which the song goes on after the chorus, and how the recording ends from there.
    fn ending(&self, chorus: usize, stop: usize) -> Option<Ending> {
        let count = self.bars.len();
        let last = self.bars[count - 1].start;
        // Where the sound fades out in the middle of a phrase, there is no end.
        if !self.is_same_chord(last, self.bars[count.checked_sub(2)?].start) && self.tonic(last, count - 1).is_none() {
            return None;
        }
        let mut best: Option<(f64, Ending)> = None;
        let mut offer = |leave: usize, land: usize, is_same: bool| {
            let length = self.seconds(land, count);
            if land + PHRASE > count || length > LONGEST_ENDING || land <= leave {
                return;
            }
            let (from, to) = (self.bars[leave].start, self.bars[land].start);
            let next = [(from, to), (end(&self.bars[leave]), end(&self.bars[land]))];
            let followed = next.iter().filter(|(a, b)| self.is_same_chord(*a, *b)).count();
            let led = usize::from(self.is_same_chord(from - TICKS, to - TICKS));
            let is_in_key = (self.keys[leave - 1] - self.keys[land]).abs() <= 1;
            if !is_in_key && followed + led < 2 {
                return;
            }
            let own = (land..count).filter(|&i| {
                let heard = (chorus..leave).chain(land..i);
                heard.into_iter().any(|j| self.likeness(i, j, 1) >= 0.6)
            });
            let again = own.count() as f64;
            let score = (followed + led) as f64 + f64::from(u8::from(is_same)) - 0.25 * again - 0.02 * length;
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, Ending { leave, land, is_same }));
            }
        };
        let whole = stop + usize::from(self.rest(self.bars[stop].start).is_some());
        for land in (stop + 1..count).filter(|&i| self.is_phrase(i)) {
            // The recording ends with the last phrase of its chorus, or goes on in the same way.
            for leave in [stop, stop.saturating_sub(PHRASE), stop.saturating_sub(PHRASE - 1)] {
                if leave >= chorus + PHRASE - 1 && self.likeness(leave, land, PHRASE) >= SAME_CHORUS {
                    offer(leave, land, true);
                }
            }
            let is_answered = whole > stop && self.likeness(stop, land, 1) >= 0.6;
            offer(if is_answered { stop } else { whole }, land, is_answered);
        }
        best.map(|b| b.1)
    }

    fn is_phrase(&self, bar: usize) -> bool {
        let section = self.sections.iter().rev().find(|s| s.0 <= bar);
        section.is_some_and(|s| (bar - s.0).is_multiple_of(PHRASE))
    }

    /// The chord at a place if the song can rest on it.
    fn tonic(&self, at: i32, bar: usize) -> Option<&crate::lead::ChordSpan> {
        let major = (self.keys[bar] * 7).rem_euclid(12);
        let is_minor = |c: &crate::lead::ChordSpan| (c.tones[1] - c.tones[0]).rem_euclid(12) == 3;
        self.chord(at)
            .filter(|c| c.tones[0] == if is_minor(c) { (major + 9) % 12 } else { major })
    }

    /// The chord that the song is at home in.
    fn home(&self, bars: std::ops::Range<usize>) -> crate::lead::ChordSpan {
        let last = bars.end - 1;
        let beats = self.bars[bars.start].start / TICKS..end(&self.bars[last]) / TICKS;
        let own: Vec<_> = beats.filter_map(|b| self.tonic(b * TICKS, last)).collect();
        let often = |c: &&crate::lead::ChordSpan| own.iter().filter(|o| o.tones[0] == c.tones[0]).count();
        let major = (self.keys[last] * 7).rem_euclid(12);
        own.iter().min_by_key(|c| std::cmp::Reverse(often(c))).map_or_else(
            || crate::lead::ChordSpan {
                start: 0.0,
                end: 0.0,
                tones: vec![major, (major + 4) % 12, (major + 7) % 12],
                bass: major,
            },
            |c| crate::lead::ChordSpan {
                bass: c.tones[0],
                ..(**c).clone()
            },
        )
    }

    /// Where the tune ends that a jump or the end leaves at a bar line, without what leads on to other bars.
    fn last_note(&self, stop: usize, leave: usize) -> i32 {
        let line = end(&self.bars[leave - 1]);
        let rest = if leave > stop {
            self.rest(self.bars[stop].start)
        } else {
            None
        };
        rest.unwrap_or(line).min(self.upbeat(line))
    }

    /// Where to begin before the verse, which is not where the recording does if it takes its time.
    fn beginning(&self, verse: usize) -> usize {
        let before = self.sections.iter().rev().filter(|s| s.0 < verse);
        let own = before.take_while(|s| !["verse", "chorus", "pre-chorus", "bridge"].contains(&s.1));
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
    fn repeats(&self, part: std::ops::Range<usize>, same: f64) -> Vec<std::ops::Range<usize>> {
        let mut found = vec![];
        for a in part.clone().filter(|&i| self.is_phrase(i)) {
            for b in (a + PHRASE..part.end).filter(|&i| self.is_phrase(i)) {
                let count = (b - a).min(part.end - b);
                let is_verse = same == SAME_VERSE && b - a >= 2 * PHRASE && self.likeness(a, b, PHRASE) >= same;
                if count >= PHRASE && 10 * count >= 6 * (b - a) && (is_verse || self.likeness(a, b, count) >= same) {
                    found.push(a..b);
                }
            }
        }
        found.sort_by_key(|r| std::cmp::Reverse(r.len()));
        found
    }
}

struct Ending {
    leave: usize,
    land: usize,
    /// Whether the tune goes on as it does in the recording, so that upbeats fit.
    is_same: bool,
}

/// The first verse, the first chorus after it and its end, as bars.
fn verse_and_chorus(sections: &[(usize, &str)], count: usize) -> Option<(usize, usize, usize)> {
    let first = sections.iter().position(|s| s.1 == "verse")?;
    let chorus = first + sections[first..].iter().position(|s| s.1 == "chorus")?;
    let after = sections[chorus..].iter().find(|s| s.1 != "chorus");
    // Verses that an interlude separates from the chorus are others.
    let mut verse = chorus;
    for i in (first..chorus).rev() {
        let is_part = !["intro", "interlude", "outro", "silence"].contains(&sections[i].1);
        if !is_part && sections[verse..chorus].iter().any(|s| s.1 == "verse") {
            break;
        }
        verse = i;
    }
    Some((sections[verse].0, sections[chorus].0, after.map_or(count, |s| s.0)))
}

pub fn shorten(full: &crate::session::Song, heard: &Heard<'_>) -> Option<Short> {
    let last_sound = full.notes.iter().map(|n| n.start).max()?;
    let bars = &full.bars[..full.bars.partition_point(|b| b.start <= last_sound)];
    let interval = crate::quantize::interval(heard.beats);
    if interval <= 0.0 || !interval.is_finite() || heard.chords.iter().any(|c| c.tones.len() < 2) {
        return None;
    }
    let mut beats = heard.beats.to_vec();
    let final_time = *beats.last()?;
    // One bar more, in which the last chord may ring.
    let missing = (end(bars.last()?) / TICKS + bars.last()?.beats + 1) as usize;
    beats.extend((1..=missing.saturating_sub(beats.len())).map(|i| final_time + interval * i as f64));
    let mut sections: Vec<(usize, &str)> = vec![];
    for (start, _, name) in heard.sections {
        let ticks = crate::quantize::ticks(start.clamp(0.0, final_time), &beats);
        let distance = |i: usize| (bars[i].start as f64 - ticks).abs();
        let bar = (0..bars.len()).min_by(|&i, &j| distance(i).total_cmp(&distance(j)))?;
        sections.retain(|s| s.0 < bar);
        sections.push((bar, name));
    }
    let mut song = Song {
        bars,
        line: full.notes.iter().filter(|n| is_tune(n)).copied().collect(),
        heard,
        beats,
        sections,
        keys: crate::key::key_signatures(&full.notes, bars),
    };
    // The last chord may ring on for many bars. One is enough, and that is the last one, in which it rests.
    while let [.., before, last] = song.bars
        && song.is_same_chord(before.start, last.start)
        && song.line.iter().all(|n| n.start < before.start)
        && song.sections.last().is_some_and(|s| s.0 + 1 < song.bars.len())
    {
        song.bars = &song.bars[..song.bars.len() - 1];
    }
    let (all, bars) = (bars, song.bars);
    let (verse, chorus, stop) = verse_and_chorus(&song.sections, bars.len())?;
    let sounds = full.notes.iter().map(|n| n.start).min()?;
    let first = song.beginning(verse).max(bars.partition_point(|b| end(b) <= sounds));

    // What is left after a chorus at the end is its ending.
    let goes_on = stop < bars.len() && song.seconds(stop, bars.len()) > LONGEST_ENDING;
    let ending = if goes_on { song.ending(chorus, stop) } else { None };
    let leave = match &ending {
        Some(e) => e.leave,
        None if goes_on => stop + usize::from(song.rest(bars[stop].start).is_some()),
        None => bars.len(),
    };

    let mut left_out: Vec<std::ops::Range<usize>> = vec![];
    let tail = ending.as_ref().map_or(0, |e| bars.len() - e.land);
    let mut length = song.seconds(first, leave) + song.seconds(bars.len() - tail, bars.len());
    let own = |same: bool| if same { tail } else { 0 };
    let chorus_tail = own(ending.as_ref().is_some_and(|e| e.is_same && e.leave < stop));
    for (part, same, more) in [
        (chorus..leave.min(stop), SAME_CHORUS, chorus_tail),
        (verse..chorus, SAME_VERSE, 0),
    ] {
        let mut bars_left = part.len() + more;
        for repeat in song.repeats(part, same) {
            let seconds = song.seconds(repeat.start, repeat.end);
            let is_free = left_out.iter().all(|r| r.end <= repeat.start || repeat.end <= r.start);
            if is_free && bars_left >= FEWEST + repeat.len() && length - seconds >= SHORTEST {
                bars_left -= repeat.len();
                length -= seconds;
                left_out.push(repeat);
            }
        }
    }
    left_out.sort_by_key(|r| r.start);

    let mut parts = vec![];
    let mut from = first;
    for r in left_out {
        parts.push(from..r.start);
        from = r.end;
    }
    parts.push(from..leave);
    parts.extend(ending.as_ref().map(|e| e.land..bars.len()));
    parts.retain(|p| !p.is_empty());
    let last = parts.last_mut()?;
    let has_own_end = last.end == bars.len();
    if has_own_end && bars.len() < all.len() && last.len() > 1 {
        last.end -= 1;
        parts.push(all.len() - 1..all.len());
    }
    let bars = all;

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
        if let (Some(previous), Some(e)) = (passages.last_mut(), &ending)
            && e.land == part.start
            && !e.is_same
        {
            let line = &song.line;
            previous.tune.1 = song.last_note(stop, e.leave);
            let upbeat = song.upbeat(start);
            // It would cut the last note of the chorus.
            let sounds = line
                .iter()
                .filter(|n| (previous.start..previous.tune.1).contains(&n.start));
            let rings = sounds.map(|n| n.start + n.duration).max().unwrap_or(0);
            if rings - previous.end <= upbeat - start {
                tune.0 = upbeat;
            }
        }
        if let Some(previous) = passages.last_mut() {
            let next = song.line.iter().find(|n| n.start >= tune.0).map_or(until, |n| n.start);
            previous.held += (next - start).max(0);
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
            tune,
            held: until,
            shift,
        });
    }

    let closing = if has_own_end {
        None
    } else {
        let last = passages.last_mut()?;
        last.tune.1 = song.last_note(stop, leave);
        let mut bar = *kept.last()?;
        let here = bars[leave - 1].start;
        let resting = song.tonic(here, leave - 1).cloned();
        let half = here + bar.beats * TICKS / 2;
        let is_busy = song.line.iter().any(|n| (half..last.tune.1).contains(&n.start));
        if is_busy || resting.is_none() {
            last.held += bar.beats * TICKS;
            bar.start = at;
            kept.push(bar);
            let until = times[times.len() - 1];
            times.extend((1..=bar.beats).map(|i| until + interval * f64::from(i)));
        }
        let chord = resting.unwrap_or_else(|| song.home(chorus..stop));
        Some(Closing { bar, chord })
    };
    if kept.len() >= full.bars.len() {
        return None;
    }
    let slowing = closing.as_ref().map_or(vec![], |c| slowing(c.bar.start, interval));
    Some(Short {
        bars: kept,
        beats: times,
        passages,
        ending: ending.map(|e| all[e.land].start),
        closing,
        slowing,
    })
}
