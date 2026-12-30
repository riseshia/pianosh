//! All that is wrong with a song, from what was heard to what is shown.

/// With less of the time in the same harmony, the places of a person's notes in the song are not known well enough.
const SURE: f64 = 0.7;

/// What there is to compare a song with.
#[derive(Default)]
pub struct Witnesses {
    pub voice: Option<crate::heard::Voice>,
    pub person: Option<crate::person::Played>,
}

#[derive(Default)]
pub struct Judgement {
    pub faults: Vec<crate::score::Fault>,
    pub numbers: std::collections::BTreeMap<String, f64>,
    /// How often a second the left hand strikes, by blocks of bars, for the versions and a person.
    pub bustle: Vec<(String, Vec<f64>)>,
}

/// The one place that makes a score of an analysis, as the app does it.
pub fn converted(lead: crate::score::Lead) -> Option<(crate::score::Lead, scoregen_core::session::Song)> {
    let lead = lead.with_steady_start();
    let song = scoregen_core::build::from_lead("", &lead, true)?;
    Some((lead, song))
}

/// Of the values that both have, without places where the second has nothing.
fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let pairs: Vec<_> = a.iter().zip(b).filter(|(_, y)| **y > 0.0).collect();
    let n = pairs.len() as f64;
    let (a, b) = (
        pairs.iter().map(|p| p.0).sum::<f64>() / n,
        pairs.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let sum = |f: &dyn Fn(f64, f64) -> f64| pairs.iter().map(|p| f(p.0 - a, p.1 - b)).sum::<f64>();
    sum(&|x, y| x * y) / (sum(&|x, _| x * x) * sum(&|_, y| y * y)).sqrt().max(1e-9)
}

/// The faults of one version compared with the recording. A bass alone or a pattern does not promise more.
fn beside_the_recording(score: &crate::score::Score<'_>, is_faithful: bool) -> Vec<crate::score::Fault> {
    let mut found = [score.bad_stops(), score.covered()].concat();
    if is_faithful {
        found.extend(score.missing_figures());
    }
    found
}

pub fn judge(lead: &crate::score::Lead, song: &scoregen_core::session::Song, witnesses: &Witnesses) -> Judgement {
    let session = crate::arranged::session(song);
    let original = crate::arranged::version(&session, 0);
    let mut judgement = Judgement::default();
    let played = session.state().beat_seconds;
    let first = crate::score::Score::new("original", lead, song, &original);

    let mut person = vec![];
    let mut bustle = None;
    let aligned = witnesses.person.as_ref();
    let aligned = aligned.map(|notes| crate::person::on_beats(notes, lead));
    if let Some((_, agreement)) = &aligned {
        judgement
            .numbers
            .insert("time in the same harmony as a person".to_string(), *agreement);
    }
    if let Some((notes, _)) = aligned.filter(|(_, agreement)| *agreement >= SURE) {
        person = notes;
        let low: Vec<_> = person
            .iter()
            .filter(|n| n.1 < crate::score::MIDDLE)
            .map(|n| n.0)
            .collect();
        let theirs = first.by_block(&low);
        judgement.bustle.push(("a person".to_string(), theirs.clone()));
        judgement.numbers.insert(
            "left hand rises and falls with a person's".to_string(),
            correlation(&first.bustle(), &theirs),
        );
        let share = tune_of_a_person(&first, &person);
        judgement
            .numbers
            .insert("notes of the tune that a person plays too".to_string(), share);
        bustle = Some(theirs);
    }
    if let Some(voice) = &witnesses.voice {
        let heard = crate::heard::faults(&first, voice, &person);
        judgement.faults.extend(heard.faults);
        for (name, share) in [
            ("sung notes as the voice alone has them", heard.confirmed),
            ("clear singing that was heard as notes", heard.found),
        ] {
            judgement.numbers.extend(share.map(|s| (name.to_string(), s)));
        }
    }
    judgement.faults.extend(crate::heard::silent_parts(&first));
    judgement
        .numbers
        .insert("rhythm of the bass kept".to_string(), first.bass_rhythm());
    judgement.faults.extend(first.lost_tune());
    judgement.faults.extend(first.empty_bars());
    judgement.faults.extend(first.wrong_pace(&played));
    let credits = scoregen_core::score::Credits {
        title: String::new(),
        composer: String::new(),
    };
    let mut efforts = vec![];
    for (i, (name, stage)) in crate::arranged::VERSIONS.into_iter().enumerate() {
        let hands = crate::arranged::version(&session, stage);
        let score = crate::score::Score::new(name, lead, song, &hands);
        let faults = &mut judgement.faults;
        faults.extend(beside_the_recording(&score, i < crate::arranged::FAITHFUL));
        faults.extend(crate::arranged::unplayable(&score, &hands, song));
        if i > 0 {
            faults.extend(crate::arranged::lost_tune(&score, &original));
            faults.extend(crate::arranged::strange_tones(&score, &original));
            faults.extend(crate::arranged::changed_apart(&score, &original, &hands));
        }
        let shown = scoregen_core::session::Preview {
            section: None,
            stage,
            everywhere: false,
        };
        if i < crate::arranged::FAITHFUL {
            faults.extend(crate::arranged::blurred(&score, &session, shown, &played));
            if i > 0 {
                faults.extend(crate::arranged::lost_line(&score, &original));
                faults.extend(crate::arranged::lost_rhythm(&score, &original, &hands));
                let share = crate::arranged::rhythm_kept(&score, &original, &hands);
                let name = format!("attacks of the left hand kept in {name}");
                judgement.numbers.insert(name, share);
            }
            faults.extend(score.busier_than(bustle.as_deref().unwrap_or_default()));
            judgement.bustle.push((name.to_string(), score.bustle()));
        }
        // The patterns are another way to play, not easier than each other.
        if i <= crate::arranged::FAITHFUL {
            efforts.push(crate::arranged::effort(song, &hands));
            judgement.numbers.insert(format!("effort of {name}"), efforts[i]);
        }
        let (xml, _) = session.musicxml(0, song.bars.len(), Some(shown), &credits, None, false);
        faults.extend(crate::arranged::wrong_lengths(&score, &xml));
    }
    let names = crate::arranged::VERSIONS.map(|v| v.0);
    judgement
        .faults
        .extend(crate::arranged::not_easier(&names, &efforts, &first));
    judgement.faults.extend(proposed(lead, song, &session, &original));
    if let Some(short) = crate::short::Short::new(lead, song) {
        judgement.faults.extend(short.faults());
        judgement
            .numbers
            .insert(crate::short::REPEATED.to_string(), short.repeated());
    }
    judgement
}

/// The same for what is proposed for each section.
fn proposed(
    lead: &crate::score::Lead,
    song: &scoregen_core::session::Song,
    session: &scoregen_core::session::Session,
    original: &scoregen_core::arrange::HandPair,
) -> Vec<crate::score::Fault> {
    let state = session.state();
    let mut found = vec![];
    for (section, of) in state.sections.iter().enumerate() {
        for i in 0..of.proposals.len() {
            let hands = session.hands(Some(scoregen_core::session::Preview {
                section: Some(section),
                stage: state.stages.len() + i,
                everywhere: false,
            }));
            let score = crate::score::Score::new("proposals", lead, song, &hands);
            found.extend(crate::arranged::lost_tune(&score, original));
            // The other sections are those of the original.
            let inside = |f: &crate::score::Fault| (of.first + 1..=of.end).contains(&f.bar);
            let faults = [crate::arranged::unplayable(&score, &hands, song), score.bad_stops()].concat();
            found.extend(faults.into_iter().filter(inside));
        }
    }
    // Several proposals may have the same fault in the same bar. One more of them is worse.
    let mut together = std::collections::BTreeMap::<(usize, String), (crate::score::Fault, usize)>::new();
    for fault in found {
        let kind = (fault.bar, fault.what.clone());
        match together.entry(kind) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert((fault, 1));
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let (known, count) = entry.get_mut();
                known.size += fault.size;
                *count += 1;
            }
        }
    }
    let all = together.into_values();
    all.map(|(fault, count)| crate::score::Fault {
        detail: format!("{}, in {count} proposals", fault.detail),
        ..fault
    })
    .collect()
}

fn tune_of_a_person(score: &crate::score::Score<'_>, person: &[(f64, i32)]) -> f64 {
    let (first, last) = person
        .iter()
        .fold((f64::MAX, 0.0_f64), |(a, b), n| (a.min(n.0), b.max(n.0)));
    let tune: Vec<_> = score.notes.iter().filter(|n| score.is_tune(n)).collect();
    let within: Vec<_> = tune
        .into_iter()
        .filter(|n| (first..=last).contains(&crate::score::start(n)))
        .collect();
    let too = within.iter().filter(|n| {
        let same = |p: &&(f64, i32)| (p.0 - crate::score::start(n)).abs() < 0.25 && (p.1 - n.pitch) % 12 == 0;
        person.iter().any(|p| same(&p))
    });
    too.count() as f64 / within.len().max(1) as f64
}
