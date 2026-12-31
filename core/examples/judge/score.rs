//! A version of a song, beside the recording that it was made from.

pub const TICKS: f64 = scoregen_core::note::TICKS as f64;
/// Below this pitch it is accompaniment, whichever hand plays it.
pub const MIDDLE: i32 = 60;
/// Bars that are compared together with what a person plays.
pub const BLOCK: usize = 8;

pub type Lead = scoregen_core::lead::Lead<f32>;
pub type Notes = Vec<scoregen_core::note::Note>;

/// A place that a listener or player would complain about.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Fault {
    /// Of the song, for example "easy".
    pub version: String,
    pub what: String,
    /// As in the score, but with an upbeat at the start in bar 1. No bar stands for the whole song.
    pub bar: usize,
    /// In the recording, in seconds.
    pub at: f64,
    /// How bad it is, in a unit that depends on what it is.
    pub size: f64,
    pub detail: String,
}

/// The beat on which something is, from 0.
pub fn beat(time: f64, beats: &[f64]) -> f64 {
    let i = beats.partition_point(|b| *b <= time).clamp(1, beats.len() - 1);
    (i - 1) as f64 + (time - beats[i - 1]) / (beats[i] - beats[i - 1])
}

/// The other way round.
pub fn time(beat: f64, beats: &[f64]) -> f64 {
    let i = (beat.max(0.0) as usize).min(beats.len() - 2);
    beats[i] + (beat - i as f64) * (beats[i + 1] - beats[i])
}

pub fn start(n: &scoregen_core::note::Note) -> f64 {
    f64::from(n.start) / TICKS
}

pub fn end(n: &scoregen_core::note::Note) -> f64 {
    f64::from(n.start + n.duration) / TICKS
}

/// What a reader calls this bar.
pub fn number(bars: &[scoregen_core::note::Bar], index: usize) -> usize {
    (index + scoregen_core::note::first_number(bars)).max(1)
}

pub struct Score<'a> {
    pub name: &'a str,
    pub lead: &'a Lead,
    pub bars: &'a [scoregen_core::note::Bar],
    pub notes: Notes,
    accompaniment: Notes,
    tune: std::collections::HashSet<(i32, i32)>,
}

impl<'a> Score<'a> {
    pub fn new(
        name: &'a str,
        lead: &'a Lead,
        song: &'a scoregen_core::session::Song,
        hands: &scoregen_core::arrange::HandPair,
    ) -> Self {
        let sung = song.tune.iter().flat_map(|t| &t.notes);
        let mut score = Score {
            name,
            lead,
            bars: &song.bars,
            notes: [&hands.0[..], &hands.1].concat(),
            accompaniment: vec![],
            tune: sung.map(|n| (n.start, n.pitch)).collect(),
        };
        score.accompaniment = score.notes.iter().filter(|n| !score.is_tune(n)).copied().collect();
        score
    }

    pub fn is_tune(&self, n: &scoregen_core::note::Note) -> bool {
        self.tune.contains(&(n.start, n.pitch))
    }

    pub fn bar(&self, beat: f64) -> usize {
        let found = self.bars.partition_point(|b| f64::from(b.start) / TICKS <= beat + 0.01);
        number(self.bars, found.saturating_sub(1))
    }

    pub fn fault(&self, what: &str, beat: f64, size: f64, detail: String) -> Fault {
        Fault {
            version: self.name.to_string(),
            what: what.to_string(),
            bar: self.bar(beat),
            at: time(beat, &self.lead.beats),
            size,
            detail,
        }
    }

    pub fn accompaniment(&self) -> impl Iterator<Item = &scoregen_core::note::Note> {
        self.accompaniment.iter()
    }

    /// Figures that the band plays while nobody sings, of which less than half is played.
    pub fn missing_figures(&self) -> Vec<Fault> {
        const APART: f64 = 1.05;
        let mut heard: Vec<(f64, Vec<i32>)> = vec![];
        let mut fills: Vec<_> = self
            .lead
            .fills
            .iter()
            .filter(|n| (58..=91).contains(&n.pitch))
            .collect();
        fills.sort_by(|a, b| a.onset.total_cmp(&b.onset));
        for n in fills {
            let at = beat(n.onset, &self.lead.beats);
            match heard.last_mut() {
                Some((last, pitches)) if at - *last < 0.12 => pitches.push(n.pitch),
                _ => heard.push((at, vec![n.pitch])),
            }
        }
        // A single tone is often a remainder of the voice.
        heard.retain(|(_, pitches)| pitches.len() > 1);
        let is_played = |(at, pitches): &(f64, Vec<i32>)| {
            let top = pitches.iter().max().unwrap() % 12;
            self.notes
                .iter()
                .any(|n| n.pitch >= 58 && n.pitch % 12 == top && (start(n) - at).abs() < 0.2)
        };
        let mut found = vec![];
        for figure in heard.chunk_by(|a, b| b.0 - a.0 < APART).filter(|f| f.len() > 1) {
            let played = figure.iter().filter(|event| is_played(event)).count();
            if 2 * played < figure.len() {
                let detail = format!("{played} of {} played", figure.len());
                let missing = (figure.len() - played) as f64;
                found.push(self.fault("figure of the band missing", figure[0].0, missing, detail));
            }
        }
        found
    }

    /// The beat after which the recording stays 20 decibels below its usual level.
    pub fn end(&self) -> f64 {
        let faint = 0.1 * self.usual_level();
        let last = self.lead.loudness.iter().rposition(|l| *l > faint);
        last.map_or(0.0, |i| i as f64 + 1.0)
    }

    fn usual_level(&self) -> f32 {
        let mut levels = self.lead.loudness.clone();
        levels.sort_by(f32::total_cmp);
        levels[levels.len() / 2]
    }

    pub fn bad_stops(&self) -> Vec<Fault> {
        let mut found = vec![];
        let end_of_sound = self.end();
        for &(from, to) in &self.lead.stops {
            let (from, to) = (beat(from, &self.lead.beats), beat(to, &self.lead.beats));
            if to > end_of_sound {
                continue;
            }
            let edge = 0.2_f64.min(0.15 * (to - from));
            let struck = self
                .accompaniment()
                .any(|n| (from + edge..to - edge).contains(&start(n)));
            let held = self
                .accompaniment()
                .any(|n| start(n) <= from + 0.2 && end(n) > from + 0.6 * (to - from) + 0.2);
            let returns = self.notes.iter().any(|n| (start(n) - to).abs() < 0.3);
            for (is_so, what) in [
                (struck, "plays into a silence"),
                (held && !struck, "holds on into a silence"),
                (!returns, "no return after a silence"),
            ] {
                if is_so {
                    found.push(self.fault(what, from, to - from, format!("{:.1} beats", to - from)));
                }
            }
        }
        let after: Vec<_> = self
            .accompaniment()
            .map(start)
            .filter(|at| *at > end_of_sound + 0.5)
            .collect();
        if let Some(first) = after.iter().copied().min_by(f64::total_cmp) {
            let detail = format!("{} notes", after.len());
            found.push(self.fault("plays after the end", first, after.len() as f64, detail));
        }
        found
    }

    /// Bars without a note, although the recording is not silent there, or because it is over.
    pub fn empty_bars(&self) -> Vec<Fault> {
        let faint = 0.25 * self.usual_level();
        let sounds = |bar: &scoregen_core::note::Bar| {
            let first = (bar.start / 24) as usize;
            let levels = self.lead.loudness.get(first..first + bar.beats as usize);
            levels.is_some_and(|l| l.iter().sum::<f32>() / l.len() as f32 > faint)
        };
        let is_empty = |bar: &&scoregen_core::note::Bar| {
            let end = bar.start + bar.beats * 24;
            !self
                .notes
                .iter()
                .any(|n| n.start < end && n.start + n.duration > bar.start)
        };
        let last = self.bars.iter().rposition(|b| !is_empty(&b)).map_or(0, |i| i + 1);
        let mut found = vec![];
        for bar in self.bars[..last].iter().filter(is_empty).filter(|b| sounds(b)) {
            let at = f64::from(bar.start) / TICKS;
            found.push(self.fault("empty bar", at, 1.0, String::new()));
        }
        if last < self.bars.len() {
            let count = self.bars.len() - last;
            let at = f64::from(self.bars[last].start) / TICKS;
            found.push(self.fault("empty bars at the end", at, count as f64, format!("{count} bars")));
        }
        found
    }

    /// Bars in which the accompaniment covers the singer more than the band does.
    pub fn covered(&self) -> Vec<Fault> {
        const MARGIN: f64 = 6.0;
        let level = |v: i32| 40.0 * (f64::from(v) / 100.0).log10();
        let sum = |levels: &[f64]| 10.0 * levels.iter().map(|l| 10_f64.powf(l / 10.0)).sum::<f64>().log10();
        let mean = |v: &[f32]| v.iter().map(|x| f64::from(*x)).sum::<f64>() / v.len().max(1) as f64;
        let mut beside = std::collections::HashMap::<i32, Vec<f64>>::new();
        for n in self.accompaniment() {
            beside.entry(n.start).or_default().push(level(n.velocity));
        }
        let mut found = vec![];
        for bar in self.bars {
            let own = |n: &&scoregen_core::note::Note| (bar.start..bar.start + bar.beats * 24).contains(&n.start);
            let beats = (bar.start / 24) as usize..(bar.start / 24 + bar.beats) as usize;
            let (Some(voice), Some(band)) = (self.lead.voice.get(beats.clone()), self.lead.backing.get(beats)) else {
                continue;
            };
            let mut above = vec![];
            for t in self.notes.iter().filter(own).filter(|n| self.is_tune(n)) {
                if let Some(beside) = beside.get(&t.start) {
                    above.push(level(t.velocity) - sum(beside));
                }
            }
            if above.is_empty() {
                continue;
            }
            let ours = above.iter().sum::<f64>() / above.len() as f64;
            let theirs = 20.0 * (mean(voice).max(1e-5) / mean(band).max(1e-5)).log10();
            let least = theirs.min(10.0) - MARGIN;
            if ours < least {
                let detail = format!("{ours:+.0} for {theirs:+.0} dB");
                let at = f64::from(bar.start) / TICKS;
                found.push(self.fault("singer covered", at, least - ours, detail));
            }
        }
        found
    }

    /// Whether the recording has strokes of this pitch from one time to another, but no more than are played.
    fn has_its_strokes(&self, (from, to): (f64, f64), pitch: i32) -> bool {
        const NEAR: f64 = 0.25;
        /// Notes struck together.
        const APART: f64 = 0.1;
        let range = from - NEAR..to + NEAR;
        let played = self.notes.iter().filter(|n| n.pitch == pitch);
        let played = played.filter(|n| range.contains(&start(n))).count();
        let recorded = self.lead.band.others.iter().chain(&self.lead.fills);
        let recorded = recorded.filter(|n| (n.pitch - pitch) % 12 == 0);
        let mut strokes: Vec<_> = recorded.map(|n| beat(n.onset, &self.lead.beats)).collect();
        strokes.retain(|s| range.contains(s));
        strokes.sort_by(f64::total_cmp);
        strokes.dedup_by(|b, a| *b - *a < APART);
        (1..=played).contains(&strokes.len())
    }

    /// Notes of the tune that were heard and are not played, or in another octave than the others.
    pub fn lost_tune(&self) -> Vec<Fault> {
        let beats = &self.lead.beats;
        let near = |at: f64| self.notes.iter().filter(move |n| (start(n) - at).abs() < 0.3);
        // Two notes may be written as one only if they are nearly at once.
        let mut taken = std::collections::BTreeMap::<(i32, i32), f64>::new();
        // The whole tune may be written some octaves away from where it was sung.
        let mut shifts = std::collections::BTreeMap::<i32, usize>::new();
        let sung: Vec<_> = self.lead.vocal.iter().map(|n| (beat(n.0, beats), n.2, true)).collect();
        // The instruments make way for a singer, also shortly before and after.
        let is_sung = |from: f64, to: f64| {
            let mut spans = self.lead.vocal.iter().map(|n| (beat(n.0, beats), beat(n.1, beats)));
            spans.any(|(a, b)| a < to + 1.3 && b > from - 1.3)
        };
        let played = self.lead.instrumental.iter();
        let played = played.map(|n| (beat(n.0, beats), beat(n.1, beats), n.2));
        let played = played.filter(|n| !is_sung(n.0, n.1)).map(|n| (n.0, n.2, false));
        let line: Vec<_> = sung.into_iter().chain(played).collect();
        for &(at, pitch, _) in &line {
            for n in near(at).filter(|n| (n.pitch - pitch) % 12 == 0) {
                *shifts.entry(n.pitch - pitch).or_default() += usize::from(n.velocity == 96);
            }
        }
        let shift = shifts.into_iter().max_by_key(|s| s.1).map_or(0, |s| s.0);
        // The song model may write one stroke of an instrument on two or three sixteenths.
        let is_again = |a: &(f64, i32, bool), b: &(f64, i32, bool)| a.1 == b.1 && !a.2 && !b.2 && b.0 - a.0 < 0.3;
        let runs = line.chunk_by(is_again).filter(|run| run.len() > 1);
        let runs = runs.map(|run| (run[0].0, run[run.len() - 1].0, run[0].1));
        let repeats: Vec<_> = runs.filter(|r| self.has_its_strokes((r.0, r.1), r.2 + shift)).collect();
        let mut bars = std::collections::BTreeMap::<(usize, &str), (f64, usize)>::new();
        for &(at, pitch, is_sung) in &line {
            if repeats.iter().any(|r| r.2 == pitch && (r.0..=r.1).contains(&at)) {
                continue;
            }
            let own = near(at)
                .filter(|n| n.pitch == pitch + shift)
                .map(|n| (n.start, n.pitch));
            let free = own
                .filter(|k| taken.get(k).is_none_or(|by| at - by < 0.2))
                .min_by_key(|k| (k.0 - (at * TICKS) as i32).abs());
            if let Some(note) = free {
                taken.entry(note).or_insert(at);
                continue;
            }
            let is_elsewhere = near(at).any(|n| (n.pitch - pitch) % 12 == 0);
            let what = match (is_elsewhere, is_sung) {
                (true, _) => "tune in another octave",
                (false, true) => "sung note lost",
                (false, false) => "note of the tune lost",
            };
            bars.entry((self.bar(at), what)).or_insert((at, 0)).1 += 1;
        }
        bars.into_iter()
            .map(|((_, what), (at, count))| self.fault(what, at, count as f64, format!("{count} notes")))
            .collect()
    }

    /// Bars that are played much faster or slower than the recording, such as an introduction counted at double speed.
    /// `played` has the seconds at which each beat of the score is, and `recorded` those in the recording.
    pub fn wrong_pace(&self, played: &[f64], recorded: &[f64]) -> Vec<Fault> {
        const CLEAR: f64 = 1.25;
        let bars = self.bars.iter().filter_map(|bar| {
            let (first, last) = ((bar.start / 24) as usize, (bar.start / 24 + bar.beats) as usize);
            let (ours, theirs) = (
                played.get(last)? - played[first],
                recorded.get(last)? - recorded.get(first)?,
            );
            let ratio = theirs / ours;
            let detail = format!("{ratio:.2} times as fast as recorded");
            let is_wrong = !(1.0 / CLEAR..CLEAR).contains(&ratio);
            is_wrong.then(|| self.fault("another speed", first as f64, ratio.ln().abs(), detail))
        });
        bars.collect()
    }

    /// For each block of bars, how often a second something below the tune is struck.
    pub fn bustle(&self) -> Vec<f64> {
        let low: Vec<_> = self.accompaniment().filter(|n| n.pitch < MIDDLE).map(start).collect();
        self.by_block(&low)
    }

    /// The same for what a person plays below the middle. 0 where the person leaves out some of the block.
    pub fn bustle_of(&self, person: &crate::person::Aligned) -> Vec<f64> {
        let low = person.notes.iter().filter(|n| n.1 < MIDDLE).map(|n| n.0);
        let mut bustle = self.by_block(&low.collect::<Vec<_>>());
        for (block, (first, last)) in bustle.iter_mut().zip(self.blocks()) {
            if !person.plays(first, last) {
                *block = 0.0;
            }
        }
        bustle
    }

    /// From which beat to which.
    fn blocks(&self) -> impl Iterator<Item = (f64, f64)> {
        self.bars.chunks(BLOCK).map(|bars| {
            let last = bars[bars.len() - 1];
            let end = f64::from(last.start) / TICKS + f64::from(last.beats);
            (f64::from(bars[0].start) / TICKS, end)
        })
    }

    fn by_block(&self, at: &[f64]) -> Vec<f64> {
        let mut at: Vec<_> = at.iter().map(|b| (b * 4.0).round() as i64).collect();
        at.sort_unstable();
        at.dedup();
        let blocks = self.blocks().map(|(first, last)| {
            let struck = at
                .iter()
                .filter(|b| (first..last).contains(&(**b as f64 / 4.0)))
                .count();
            struck as f64 / ((last - first) * self.seconds_per_beat())
        });
        blocks.collect()
    }

    fn seconds_per_beat(&self) -> f64 {
        let beats = &self.lead.beats;
        (beats[beats.len() - 1] - beats[0]) / (beats.len() - 1) as f64
    }

    /// Blocks in which the left hand has clearly more to do than that of a person.
    pub fn busier_than(&self, person: &[f64]) -> Vec<Fault> {
        let ours = self.bustle();
        let pairs = ours.iter().zip(person).enumerate();
        let busier = pairs.filter(|(_, (o, p))| **p > 0.0 && **o > 1.5 * **p && **o > **p + 1.0);
        busier
            .map(|(i, (o, p))| {
                let at = f64::from(self.bars[i * BLOCK].start) / TICKS;
                let detail = format!("{BLOCK} bars, {o:.1} for {p:.1} a second");
                self.fault("busier than a person", at, o - p, detail)
            })
            .collect()
    }

    /// The share of what the bass strikes in loud bars that the left hand strikes too.
    pub fn bass_rhythm(&self) -> f64 {
        let usual = self.usual_level();
        let low: std::collections::BTreeSet<i32> = self
            .accompaniment()
            .filter(|n| n.pitch < MIDDLE)
            .map(|n| n.start.div_euclid(12))
            .collect();
        let heard = self.lead.bass_onsets.iter().map(|t| beat(*t, &self.lead.beats));
        let loud: Vec<_> = heard
            .filter(|b| *b >= 0.0 && self.lead.loudness.get(*b as usize).is_some_and(|l| *l > usual))
            .collect();
        let struck = loud.iter().filter(|b| low.contains(&((**b * 2.0).round() as i32)));
        struck.count() as f64 / loud.len().max(1) as f64
    }
}
