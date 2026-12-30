//! Judges how well a score brings back a recording, to find the places a listener would complain about.
//!
//!     cargo run --release -p scoregen-core --example judge <song.lead.json> [person.piano.json] [--spoil]
//!
//! Both files are written by the example `hear` of `scoregen-listen`: `lead` for the song and `piano` for an arrangement
//! of it that a person plays. With `--spoil`, faults that listeners have complained about are put into the score, and
//! the judge has to find them.

mod person;

const TICKS: f64 = scoregen_core::note::TICKS as f64;
/// Below this pitch it is accompaniment, whichever hand plays it.
const MIDDLE: i32 = 60;
/// Bars that are compared together with what a person plays.
const BLOCK: usize = 8;

type Lead = scoregen_core::lead::Lead<f32>;
type Notes = Vec<scoregen_core::note::Note>;

/// The beat on which something is, from 0.
fn beat(time: f64, beats: &[f64]) -> f64 {
    let i = beats.partition_point(|b| *b <= time).clamp(1, beats.len() - 1);
    (i - 1) as f64 + (time - beats[i - 1]) / (beats[i] - beats[i - 1])
}

struct Score<'a> {
    lead: &'a Lead,
    bars: Vec<scoregen_core::note::Bar>,
    notes: Notes,
    tune: std::collections::BTreeSet<(i32, i32)>,
}

impl Score<'_> {
    fn is_tune(&self, n: &scoregen_core::note::Note) -> bool {
        self.tune.contains(&(n.start, n.pitch))
    }

    fn bar(&self, beat: f64) -> usize {
        self.bars.partition_point(|b| f64::from(b.start) / TICKS <= beat + 0.01)
    }

    fn accompaniment(&self) -> impl Iterator<Item = &scoregen_core::note::Note> {
        self.notes.iter().filter(|n| !self.is_tune(n))
    }

    /// Figures that the band plays while nobody sings, of which less than half is played.
    fn missing_figures(&self) -> Vec<String> {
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
                .any(|n| n.pitch >= 58 && n.pitch % 12 == top && (f64::from(n.start) / TICKS - at).abs() < 0.2)
        };
        let mut found = vec![];
        for figure in heard.chunk_by(|a, b| b.0 - a.0 < APART).filter(|f| f.len() > 1) {
            let played = figure.iter().filter(|event| is_played(event)).count();
            if 2 * played < figure.len() {
                found.push(format!("{} ({played} of {})", self.bar(figure[0].0), figure.len()));
            }
        }
        found
    }

    /// The beat after which the recording stays 20 decibels below its usual level.
    fn end(&self) -> f64 {
        let mut levels = self.lead.loudness.clone();
        levels.sort_by(f32::total_cmp);
        let usual = levels[levels.len() / 2];
        self.lead
            .loudness
            .iter()
            .rposition(|l| *l > 0.1 * usual)
            .map_or(0.0, |i| i as f64 + 1.0)
    }

    fn bad_stops(&self) -> Vec<String> {
        let mut found = vec![];
        let end_of_sound = self.end();
        for &(from, to) in &self.lead.stops {
            let (from, to) = (beat(from, &self.lead.beats), beat(to, &self.lead.beats));
            if to > end_of_sound {
                continue;
            }
            let start = |n: &scoregen_core::note::Note| f64::from(n.start) / TICKS;
            let end = |n: &scoregen_core::note::Note| f64::from(n.start + n.duration) / TICKS;
            let struck = self.accompaniment().any(|n| (from + 0.2..to - 0.2).contains(&start(n)));
            let held = self
                .accompaniment()
                .any(|n| start(n) <= from + 0.2 && end(n) > from + 0.6 * (to - from) + 0.2);
            let returns = self.notes.iter().any(|n| (start(n) - to).abs() < 0.3);
            for (is_so, what) in [
                (struck, "plays on"),
                (held && !struck, "holds on"),
                (!returns, "no return"),
            ] {
                if is_so {
                    found.push(format!("{} {what}", self.bar(from.max(0.0))));
                }
            }
        }
        let after = self
            .accompaniment()
            .filter(|n| f64::from(n.start) / TICKS > end_of_sound + 0.5);
        if let Some(n) = after.min_by_key(|n| n.start) {
            found.push(format!("{} plays after the end", self.bar(f64::from(n.start) / TICKS)));
        }
        found
    }

    /// Bars in which the accompaniment covers the singer more than the band does.
    fn covered(&self) -> Vec<String> {
        const MARGIN: f64 = 6.0;
        let level = |v: i32| 40.0 * (f64::from(v) / 100.0).log10();
        let sum = |levels: &[f64]| 10.0 * levels.iter().map(|l| 10_f64.powf(l / 10.0)).sum::<f64>().log10();
        let mean = |v: &[f32]| v.iter().map(|x| f64::from(*x)).sum::<f64>() / v.len().max(1) as f64;
        let mut found = vec![];
        for (i, bar) in self.bars.iter().enumerate() {
            let own = |n: &&scoregen_core::note::Note| (bar.start..bar.start + bar.beats * 24).contains(&n.start);
            let beats = (bar.start / 24) as usize..(bar.start / 24 + bar.beats) as usize;
            let (Some(voice), Some(band)) = (self.lead.voice.get(beats.clone()), self.lead.backing.get(beats)) else {
                continue;
            };
            let mut above = vec![];
            for t in self.notes.iter().filter(own).filter(|n| self.is_tune(n)) {
                let beside: Vec<_> = self
                    .accompaniment()
                    .filter(|n| n.start == t.start)
                    .map(|n| level(n.velocity))
                    .collect();
                if !beside.is_empty() {
                    above.push(level(t.velocity) - sum(&beside));
                }
            }
            if above.is_empty() {
                continue;
            }
            let ours = above.iter().sum::<f64>() / above.len() as f64;
            let theirs = 20.0 * (mean(voice).max(1e-5) / mean(band).max(1e-5)).log10();
            if ours < theirs.min(10.0) - MARGIN {
                found.push(format!("{} ({ours:+.0} for {theirs:+.0} dB)", i + 1));
            }
        }
        found
    }

    /// Sung notes that are not played at all, where a bar lacks a third of them.
    fn lost_tune(&self) -> Vec<String> {
        let mut bars = std::collections::BTreeMap::<usize, (usize, usize)>::new();
        for &(on, _, pitch) in &self.lead.vocal {
            let at = beat(on, &self.lead.beats);
            let is_played = self
                .notes
                .iter()
                .any(|n| (n.pitch - pitch).rem_euclid(12) == 0 && (f64::from(n.start) / TICKS - at).abs() < 0.3);
            let bar = bars.entry(self.bar(at)).or_default();
            bar.0 += usize::from(!is_played);
            bar.1 += 1;
        }
        let bad = bars.into_iter().filter(|(_, (lost, all))| 3 * lost > *all);
        bad.map(|(bar, (lost, all))| format!("{bar} ({lost} of {all})"))
            .collect()
    }

    /// For each block of bars, how often a second something below the tune is struck.
    fn bustle(&self) -> Vec<f64> {
        let low: Vec<_> = self
            .accompaniment()
            .filter(|n| n.pitch < MIDDLE)
            .map(|n| f64::from(n.start) / TICKS)
            .collect();
        self.by_block(&low)
    }

    fn by_block(&self, at: &[f64]) -> Vec<f64> {
        let mut at: Vec<_> = at.iter().map(|b| (b * 4.0).round() as i64).collect();
        at.sort_unstable();
        at.dedup();
        let blocks = self.bars.chunks(BLOCK).map(|bars| {
            let first = f64::from(bars[0].start) / TICKS;
            let last = f64::from(bars[bars.len() - 1].start) / TICKS + f64::from(bars[bars.len() - 1].beats);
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

    fn report(&self, name: &str, person: Option<&[f64]>) {
        println!("== {name}");
        for (what, found) in [
            ("figure of the band missing", self.missing_figures()),
            ("silence of the band", self.bad_stops()),
            ("singer covered", self.covered()),
            ("tune lost", self.lost_tune()),
        ] {
            println!("{:>4}  {what}: {}", found.len(), found.join(", "));
        }
        let ours = self.bustle();
        println!("      left hand a second by {BLOCK} bars: {}", row(&ours));
        if let Some(person) = person {
            let both: Vec<_> = ours.iter().zip(person).filter(|(_, p)| **p > 0.0).collect();
            let busier: Vec<_> = (0..ours.len().min(person.len()))
                .filter(|i| person[*i] > 0.0 && ours[*i] > 1.5 * person[*i] && ours[*i] > person[*i] + 1.0)
                .map(|i| format!("{}-{}", i * BLOCK + 1, (i + 1) * BLOCK))
                .collect();
            println!("{:>4}  busier than a person: {}", busier.len(), busier.join(", "));
            println!("      rises and falls with the person: {:+.2}", correlation(&both));
        }
    }
}

fn row(values: &[f64]) -> String {
    values.iter().map(|v| format!("{v:.1}")).collect::<Vec<_>>().join(" ")
}

fn correlation(pairs: &[(&f64, &f64)]) -> f64 {
    let n = pairs.len() as f64;
    let (a, b) = (
        pairs.iter().map(|p| p.0).sum::<f64>() / n,
        pairs.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let sum = |f: &dyn Fn(f64, f64) -> f64| pairs.iter().map(|p| f(p.0 - a, p.1 - b)).sum::<f64>();
    sum(&|x, y| x * y) / (sum(&|x, _| x * x) * sum(&|_, y| y * y)).sqrt().max(1e-9)
}

fn versions(lead: &Lead) -> Vec<(&'static str, scoregen_core::session::Song, Notes)> {
    let song = scoregen_core::build::from_lead("", lead, true).expect("a song with beats and chords");
    let size = scoregen_core::hand::Size { span: 20.0 };
    let mut session = scoregen_core::session::Session::new(song.clone(), None, size);
    let mut found = vec![];
    for (name, stage) in [
        ("original", 0),
        ("a little easier", scoregen_core::restyle::EASED),
        ("easy", scoregen_core::restyle::EASY),
    ] {
        session.set_stage(stage, None, true);
        let hands = session.hands(None);
        found.push((name, song.clone(), [hands.0, hands.1].concat()));
    }
    found
}

fn main() {
    let (flags, files): (Vec<_>, Vec<_>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let read = |path: &String| std::fs::read_to_string(path).expect("a file written by the example `hear`");
    let lead: Lead = serde_json::from_str(&read(&files[0])).expect("a song");
    let lead = lead.with_steady_start();
    let score = |lead, song: &scoregen_core::session::Song, notes| Score {
        lead,
        bars: song.bars.clone(),
        notes,
        tune: song
            .tune
            .iter()
            .flat_map(|t| &t.notes)
            .map(|n| (n.start, n.pitch))
            .collect(),
    };
    let found = versions(&lead);
    let person = files.get(1).map(|path| {
        let played: Vec<(f64, f64, i32, i32)> = serde_json::from_str(&read(path)).expect("notes");
        let original = score(&lead, &found[0].1, found[0].2.clone());
        let (notes, agreement) = person::on_beats(&played, &original.notes, &lead.beats);
        println!("person: {:.0}% of the time in the same harmony", 100.0 * agreement);
        let low: Vec<_> = notes.iter().filter(|n| n.1 < MIDDLE).map(|n| n.0).collect();
        original.by_block(&low)
    });
    if let Some(person) = &person {
        println!("      person's left hand a second by {BLOCK} bars: {}", row(person));
    }
    for (name, song, notes) in found {
        score(&lead, &song, notes).report(name, person.as_deref());
    }
    if flags.iter().any(|f| f == "--spoil") {
        let spoilt = |change: &dyn Fn(&mut Lead)| {
            let mut changed = lead.clone();
            change(&mut changed);
            let song = scoregen_core::build::from_lead("", &changed, true).expect("a song");
            let notes = song.notes.clone();
            (song, notes)
        };
        let (song, notes) = spoilt(&|l| l.fills.clear());
        score(&lead, &song, notes).report("spoilt: without the figures of the band", None);
        let (song, mut notes) = spoilt(&|_| ());
        for &(from, to) in &lead.stops {
            let start = ((beat(from, &lead.beats) + beat(to, &lead.beats)) / 2.0 * TICKS).round() as i32;
            notes.push(scoregen_core::note::Note {
                start,
                duration: scoregen_core::note::TICKS,
                pitch: 40,
                velocity: 60,
                onset: 0.0,
            });
        }
        score(&lead, &song, notes).report("spoilt: a soft bass in the silences", None);
        let (song, mut notes) = spoilt(&|_| ());
        let tune: std::collections::BTreeSet<_> = song
            .tune
            .iter()
            .flat_map(|t| &t.notes)
            .map(|n| (n.start, n.pitch))
            .collect();
        for n in notes.iter_mut().filter(|n| !tune.contains(&(n.start, n.pitch))) {
            n.velocity = 78;
        }
        score(&lead, &song, notes).report("spoilt: accompaniment as strong as before", None);
    }
}
