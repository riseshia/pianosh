//! Looks at the short version of a song: what comes again, where it jumps, and how it ends.

type Notes = crate::score::Notes;

pub const REPEATED: &str = "share of the short version that has been heard before";
const NAME: &str = "short version";
const TICKS: i32 = scoregen_core::note::TICKS;
const PHRASE: usize = 4;
/// Share of the notes that two phrases have in common.
const SAME: f64 = 0.66;

pub struct Short<'a> {
    lead: &'a crate::score::Lead,
    full: &'a scoregen_core::session::Song,
    pub song: scoregen_core::session::Song,
    pub passages: Vec<scoregen_core::shorten::Passage>,
}

/// Also what an instrument plays in the place of a singer.
fn tune(song: &scoregen_core::session::Song) -> Notes {
    song.notes.iter().filter(|n| n.velocity == 96).copied().collect()
}

fn end(bar: &scoregen_core::note::Bar) -> i32 {
    bar.start + bar.beats * TICKS
}

impl<'a> Short<'a> {
    pub fn new(lead: &'a crate::score::Lead, full: &'a scoregen_core::session::Song) -> Option<Self> {
        let cut = scoregen_core::build::shortened(full, lead)?;
        Some(Short {
            lead,
            full,
            song: scoregen_core::build::short_version(full, lead)?,
            passages: cut.passages,
        })
    }

    /// The place is one of the short version, and the time one of the recording.
    fn fault(&self, what: &str, at: i32, size: f64, detail: String) -> crate::score::Fault {
        let own = |p: &&scoregen_core::shorten::Passage| p.start + p.shift <= at;
        let passage = self.passages.iter().rfind(own).unwrap_or(&self.passages[0]);
        let beat = f64::from(at - passage.shift) / crate::score::TICKS;
        let bars = &self.song.bars;
        crate::score::Fault {
            version: NAME.to_string(),
            what: what.to_string(),
            bar: crate::score::number(bars, bars.partition_point(|b| b.start <= at).saturating_sub(1)),
            at: crate::score::time(beat, &self.lead.beats),
            size,
            detail,
        }
    }

    /// Bars that are part of a phrase that came before, with that phrase.
    fn again(&self) -> Vec<Option<usize>> {
        let bars = &self.song.bars;
        let tune = tune(&self.song);
        let events = |first: usize| -> Vec<(i32, i32)> {
            let (from, to) = (bars[first].start, end(&bars[first + PHRASE - 1]));
            let own = tune.iter().filter(|n| (from..to).contains(&n.start));
            own.map(|n| (n.start - from, n.pitch % 12)).collect()
        };
        let phrases: Vec<_> = (0..(bars.len() + 1).saturating_sub(PHRASE)).map(events).collect();
        let mut again = vec![None; bars.len()];
        for (i, phrase) in phrases.iter().enumerate().skip(PHRASE) {
            let is_same = |other: &Vec<(i32, i32)>| {
                let near = |a: &&(i32, i32)| other.iter().any(|b| a.1 == b.1 && (a.0 - b.0).abs() <= 3);
                let shared = phrase.iter().filter(near).count();
                !phrase.is_empty() && 2.0 * shared as f64 >= SAME * (phrase.len() + other.len()) as f64
            };
            if let Some(first) = phrases[..=i - PHRASE].iter().position(is_same) {
                for (k, bar) in again[i..i + PHRASE].iter_mut().enumerate() {
                    bar.get_or_insert(first + k);
                }
            }
        }
        again
    }

    pub fn repeated(&self) -> f64 {
        let again = self.again();
        again.iter().flatten().count() as f64 / again.len() as f64
    }

    pub fn faults(&self) -> Vec<crate::score::Fault> {
        let mut found = vec![];
        let again = self.again();
        for (i, first) in again.iter().enumerate() {
            let Some(first) = first else { continue };
            if i == 0 || again[i - 1].is_none() {
                let count = again[i..].iter().take_while(|a| a.is_some()).count();
                let detail = format!(
                    "{count} bars as from bar {}",
                    crate::score::number(&self.song.bars, *first)
                );
                found.push(self.fault("the same phrase again", self.song.bars[i].start, count as f64, detail));
            }
        }
        found.extend(self.cut_phrases());
        found.extend(self.cut_notes());
        found.extend(self.bad_end());
        // Elsewhere the full song has the same faults.
        let edges = self.passages.iter().flat_map(|p| [p.start + p.shift, p.end + p.shift]);
        let edges: Vec<_> = edges.collect();
        let is_joined = |bar: &scoregen_core::note::Bar| edges.iter().any(|e| (bar.start..=end(bar)).contains(e));
        let session = scoregen_core::session::Session::with_stages(self.song.clone(), crate::arranged::SIZE);
        for (name, stage) in crate::arranged::VERSIONS {
            let hands = crate::arranged::version(&session, stage);
            let score = crate::score::Score::new(name, self.lead, &self.song, &hands);
            for f in crate::arranged::unplayable(&score, &hands, &self.song) {
                let bar = &self.song.bars[f.bar.saturating_sub(1)];
                if is_joined(bar) {
                    found.push(self.fault(&f.what, bar.start, f.size, format!("{name}, {}", f.detail)));
                }
            }
            let last = self.song.bars[self.song.bars.len() - 1];
            if !score.notes.iter().any(|n| n.start + n.duration > last.start) {
                found.push(self.fault("nothing in the last bar", last.start, 1.0, name.to_string()));
            }
        }
        found
    }

    /// Jumps between two notes that follow each other within a beat, unless the tune goes on as it does from one of them.
    fn cut_phrases(&self) -> Vec<crate::score::Fault> {
        let (full, short) = (tune(self.full), tune(&self.song));
        let mut found = vec![];
        let is_there =
            |n: &scoregen_core::note::Note, shift: i32| short.iter().any(|s| (s.start - n.start - shift).abs() <= 3);
        let mut goes_on = true;
        for p in &self.passages {
            let inside: Vec<_> = full
                .iter()
                .filter(|n| (p.tune.0..p.tune.1).contains(&n.start))
                .collect();
            let [Some(first), Some(last)] = [inside.first(), inside.last()] else {
                continue;
            };
            let before = full.iter().rfind(|n| n.start < first.start);
            let after = full.iter().find(|n| n.start > last.start);
            let is_cut = |edge: &scoregen_core::note::Note, next: Option<&scoregen_core::note::Note>| {
                next.is_some_and(|n| (n.start - edge.start).abs() < TICKS && !is_there(n, p.shift))
            };
            if !goes_on && is_cut(first, before) {
                found.push(self.fault("cut inside a phrase", first.start + p.shift, 1.0, String::new()));
            }
            if is_cut(last, after) {
                found.push(self.fault("cut inside a phrase", last.start + p.shift, 1.0, String::new()));
            }
            goes_on = after.is_some_and(|n| is_there(n, p.shift));
        }
        found
    }

    fn cut_notes(&self) -> Vec<crate::score::Fault> {
        let sung = self.full.tune.iter().flat_map(|t| &t.notes);
        let sung: std::collections::BTreeMap<_, _> = sung.map(|n| ((n.start, n.pitch), n.duration)).collect();
        let kept = self.song.tune.iter().flat_map(|t| &t.notes);
        let cut = kept.filter(|n| {
            let own = |p: &&scoregen_core::shorten::Passage| {
                (p.tune.0..p.tune.1).contains(&(n.start - p.shift)) && sung.contains_key(&(n.start - p.shift, n.pitch))
            };
            let passage = self.passages.iter().find(own);
            passage.is_none_or(|p| n.duration < sung[&(n.start - p.shift, n.pitch)])
        });
        cut.map(|n| self.fault("sung note cut", n.start, 1.0, String::new()))
            .collect()
    }

    /// A last bar, or the last one that is not only the sound of the ones before, that is not a chord to rest on, or that is struck harder than what goes before.
    fn bad_end(&self) -> Option<crate::score::Fault> {
        let struck = self.song.notes.iter().map(|n| n.start).max()?;
        let bar = *self.song.bars.iter().rfind(|b| b.start <= struck)?;
        let (last, earlier): (Vec<&scoregen_core::note::Note>, Vec<_>) =
            self.song.notes.iter().partition(|n| n.start >= bar.start);
        // It may have been struck before the last note of the tune.
        let sounds = |n: &&scoregen_core::note::Note| n.velocity != 96 && n.start + n.duration > bar.start;
        let bass = self.song.notes.iter().filter(sounds).map(|n| n.pitch).min();
        let bass = bass.map(|p| p % 12);
        let own = self.lead.chords.last().map(|c| c.bass % 12);
        // The tonics of the major key and of its relative minor.
        let key = *scoregen_core::key::key_signatures(&self.song.notes, &self.song.bars).last()?;
        let home = [(key * 7).rem_euclid(12), (key * 7 + 9).rem_euclid(12)];
        let loudest = |notes: &mut dyn Iterator<Item = &&scoregen_core::note::Note>| {
            notes.filter(|n| n.velocity != 96).map(|n| n.velocity).max()
        };
        /// Three decibels. Less is not noticed.
        const LOUDER: f64 = 1.19;
        let near = bar.start - 4 * TICKS;
        let before = loudest(&mut earlier.iter().filter(|n| n.start >= near));
        let rings = self
            .song
            .notes
            .iter()
            .any(|n| n.start + n.duration > self.song.bars[self.song.bars.len() - 1].start);
        // The recording may end as loud as it likes.
        let is_own = self.passages.last()?.end >= end(self.full.bars.last()?);
        let what = if !rings {
            "does not come to rest at the end"
        } else if bass.is_some_and(|b| own != Some(b) && !home.contains(&b)) {
            "ends away from home"
        } else if !is_own
            && before.is_some_and(|b| loudest(&mut last.iter()).is_some_and(|l| f64::from(l) > LOUDER * f64::from(b)))
        {
            "ends louder than before"
        } else {
            return None;
        };
        Some(self.fault(what, bar.start, 1.0, String::new()))
    }
}
