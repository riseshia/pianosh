//! Compares the tune as it was heard with two other witnesses: the pitch of the singer's voice alone, measured without
//! a network that knows music, and what a person plays. Without them a note that was never heard cannot be missed.

const VERSION: &str = "heard";
/// Seconds. Slides and breath are shorter.
const SHORTEST: f64 = 0.12;
/// Shares of the usual loud level. What never gets clear is an echo or what the separation leaves of the band.
const CLEAR: f64 = 0.25;
const FAINT: f64 = 0.1;
/// Semitones above the middle of the singer's notes. A cry that high is noticed when it is missing.
const HIGH: f64 = 7.0;

/// The pitch of the voice alone, at regular times from the start of the recording.
#[derive(serde::Deserialize)]
pub struct Voice {
    /// Seconds from one to the next.
    pub step: f64,
    /// In semitones, as in MIDI. None where there is no pitch.
    pub pitch: Vec<Option<f64>>,
    /// Compared with the loud parts of the voice.
    pub level: Vec<f64>,
}

impl Voice {
    pub fn is_whole(&self) -> bool {
        self.step > 0.0 && self.pitch.len() == self.level.len()
    }

    fn at(&self, time: f64) -> usize {
        ((time / self.step).round().max(0.0) as usize).min(self.pitch.len())
    }

    /// The middle pitch between two times, if there is enough of it.
    fn between(&self, from: f64, to: f64) -> Option<f64> {
        let (first, last) = (self.at(from), self.at(to));
        let clear = (first..last).filter(|i| self.level[*i] > FAINT);
        let found: Vec<f64> = clear.filter_map(|i| self.pitch[i]).collect();
        (found.len() >= 3).then(|| middle(found))
    }
}

fn middle(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or_default()
}

/// Semitones to the nearest octave of the other pitch.
fn apart(a: f64, b: f64) -> f64 {
    ((a - b + 6.0).rem_euclid(12.0) - 6.0).abs()
}

pub struct Heard {
    pub faults: Vec<crate::score::Fault>,
    /// The share of the sung notes that the voice confirms, if there are any.
    pub confirmed: Option<f64>,
    /// The share of the clear singing in which a sung note was heard. Without it, a tune of which much is missing would
    /// only seem to have fewer faults.
    pub found: Option<f64>,
}

/// A separation that fails leaves nothing behind.
pub fn silent_parts(score: &crate::score::Score<'_>) -> Option<crate::score::Fault> {
    let lead = score.lead;
    let silent = lead.voice.iter().chain(&lead.backing).all(|l| *l == 0.0);
    (silent || lead.bass_onsets.is_empty()).then(|| crate::score::Fault {
        version: VERSION.to_string(),
        ..score.fault("a part is silent", 0.0, 1.0, String::new())
    })
}

pub fn faults(
    score: &crate::score::Score<'_>,
    voice: &Voice,
    // Beats and pitches.
    person: &[(f64, i32)],
) -> Heard {
    let lead = score.lead;
    let on = |time: f64| crate::score::beat(time, &lead.beats);
    let person_strikes = |time: f64, pitch: f64| {
        let near = |n: &&(f64, i32)| (-0.2..0.3).contains(&(crate::score::time(n.0, &lead.beats) - time));
        let same = person
            .iter()
            .filter(near)
            .filter(|n| apart(f64::from(n.1), pitch) < 1.0);
        same.map(|n| n.1).max().map(f64::from)
    };
    let mut found = vec![];
    let mut add = |what: &str, time: f64, size: f64, detail: String| {
        let fault = score.fault(what, on(time), size, detail);
        found.push(crate::score::Fault {
            version: VERSION.to_string(),
            ..fault
        });
    };
    let sung: Vec<_> = lead
        .vocal
        .iter()
        .map(|n| (n, voice.between(n.0 + 0.02, n.1.min(n.0 + 0.6))))
        .collect();
    let usual = middle(sung.iter().filter_map(|(_, pitch)| *pitch).collect());
    let mut octaves: Vec<f64> = vec![];
    let (mut same, mut all) = (0, 0);
    for (n, pitch) in &sung {
        let Some(pitch) = pitch else { continue };
        all += 1;
        if apart(*pitch, f64::from(n.2)) < 0.7 {
            same += 1;
            octaves.push(((f64::from(n.2) - pitch) / 12.0).round());
        } else if person_strikes(n.0, pitch.round()).is_some() && person_strikes(n.0, f64::from(n.2)).is_none() {
            let detail = format!("{} for {}", name(f64::from(n.2)), name(*pitch));
            add("sung at another pitch", n.0, apart(*pitch, f64::from(n.2)), detail);
        }
    }
    let octave = middle(octaves);
    for (n, pitch) in &sung {
        let Some(pitch) = pitch.filter(|p| apart(*p, f64::from(n.2)) < 0.7) else {
            continue;
        };
        let away = ((f64::from(n.2) - pitch) / 12.0).round() - octave;
        // The voice alone may show an overtone for a moment.
        if away != 0.0 && n.1 - n.0 >= 2.0 * SHORTEST {
            let detail = format!("{away:+.0} octaves from the others");
            add("sung in another octave", n.0, away.abs(), detail);
        }
    }
    let mut covered = vec![false; voice.pitch.len()];
    for n in &lead.vocal {
        covered[voice.at(n.0 - 0.08)..voice.at(n.1 + 0.08)].fill(true);
    }
    let clear = (0..covered.len()).filter(|i| voice.pitch[*i].is_some() && voice.level[*i] >= CLEAR);
    let clear: Vec<bool> = clear.map(|i| covered[i]).collect();
    let is_found = clear.iter().filter(|c| **c).count() as f64 / clear.len().max(1) as f64;
    // The voice may have been taken for an instrument.
    for n in &lead.instrumental {
        for i in voice.at(n.0 - 0.05)..voice.at(n.1 + 0.05) {
            covered[i] |= voice.pitch[i].is_some_and(|p| apart(p, f64::from(n.2)) < 1.5);
        }
    }
    let is_missed = |i: &usize| voice.pitch[*i].is_some() && voice.level[*i] > FAINT && !covered[*i];
    let missed: Vec<usize> = (0..voice.pitch.len()).filter(is_missed).collect();
    for run in missed.chunk_by(|a, b| b - a == 1) {
        let (from, length) = (run[0] as f64 * voice.step, run.len() as f64 * voice.step);
        if length < SHORTEST || run.iter().all(|i| voice.level[*i] < CLEAR) {
            continue;
        }
        // A note that slides down is written as the one it comes from.
        let pitch = middle(run.iter().filter_map(|i| voice.pitch[*i]).collect());
        let top = run.iter().filter_map(|i| voice.pitch[*i]).fold(f64::MIN, f64::max);
        let played = [pitch, top].iter().find_map(|p| person_strikes(from, *p));
        if played.is_none() && pitch < usual + HIGH {
            continue;
        }
        // It may have been added when the score was made.
        let at = on(from);
        let is_written = |n: &scoregen_core::note::Note| {
            score.is_tune(n)
                && (crate::score::start(n) - at).abs() < 0.3
                && [pitch, top].iter().any(|p| apart(f64::from(n.pitch), *p) < 1.0)
        };
        if score.notes.iter().any(is_written) {
            continue;
        }
        let witness = played.map_or(String::new(), |p| format!(", a person plays {}", name(p)));
        let detail = format!("from {} for {length:.2} s{witness}", name(top));
        add("sung note not heard", from, length, detail);
    }
    Heard {
        faults: found,
        confirmed: (all > 0).then(|| f64::from(same) / f64::from(all)),
        found: (!clear.is_empty()).then_some(is_found),
    }
}

fn name(pitch: f64) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let pitch = pitch.round() as i32;
    format!("{}{}", NAMES[pitch.rem_euclid(12) as usize], pitch.div_euclid(12) - 1)
}
