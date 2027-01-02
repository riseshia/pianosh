//! All that is wrong with a song, from what was heard to what is shown.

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
    let lead = lead.with_steady_start().with_played_fifths().with_sung_thirds();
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

/// The faults of one version compared with the recording. A pattern does not promise more.
fn beside_the_recording(score: &crate::score::Score<'_>, is_faithful: bool) -> Vec<crate::score::Fault> {
    let mut found = [score.bad_stops(), score.covered()].concat();
    if is_faithful {
        found.extend(score.missing_figures());
    }
    found
}

/// An ending in free time has no beats that could be heard. Where the notes of the score were really struck shows when
/// its beats are. This puts what was heard on them, and gives the seconds of each beat. If one of the notes was not
/// struck, the beats that were guessed stay, and show what is wrong.
fn in_free_time(
    lead: &crate::score::Lead,
    song: &scoregen_core::session::Song,
) -> Option<(crate::score::Lead, Vec<f64>)> {
    let closes = song.slowing.first()?.0;
    let alone = song.notes.iter().filter(|n| n.start > closes);
    let first = f64::from(closes) / crate::score::TICKS;
    let mut places = vec![(first, crate::score::time(first, &lead.beats))];
    let mut others = lead.band.others.clone();
    others.sort_by(|a, b| a.onset.total_cmp(&b.onset));
    for n in alone {
        let after = places[places.len() - 1].1;
        let stroke = others.iter().find(|h| h.onset > after && h.pitch == n.pitch)?;
        places.push((crate::score::start(n), stroke.onset));
    }
    // The last note is held until the sound has died away, and for a bar at least.
    let (last, struck) = places[places.len() - 1];
    let end = song
        .bars
        .last()
        .map(|b| f64::from(b.start) / crate::score::TICKS + f64::from(b.beats))?;
    let sounds = others.iter().chain(&lead.band.bass).map(|n| n.offset);
    let bar = struck + (end - last) * song.seconds_per_beat;
    places.push((end, sounds.fold(bar, f64::max)));
    let recorded = |beat: f64| {
        let next = places.partition_point(|p| p.0 < beat);
        let (Some((from, a)), Some((to, b))) = (places.get(next.wrapping_sub(1)), places.get(next)) else {
            return crate::score::time(beat, &lead.beats);
        };
        a + (beat - from) * (b - a) / (to - from)
    };
    let beats = (0..lead.beats.len().max(end as usize + 1)).map(|i| recorded(i as f64));
    let on_beats = |time: &mut f64| {
        let next = places.partition_point(|p| p.1 <= *time);
        if let (Some((from, a)), Some((to, b))) = (places.get(next.wrapping_sub(1)), places.get(next)) {
            *time = crate::score::time(from + (*time - a) * (to - from) / (b - a), &lead.beats);
        }
    };
    let mut placed = lead.clone();
    for n in &mut placed.instrumental {
        on_beats(&mut n.0);
        on_beats(&mut n.1);
    }
    let band = &mut placed.band;
    for n in band.others.iter_mut().chain(&mut band.bass).chain(&mut placed.fills) {
        on_beats(&mut n.onset);
        on_beats(&mut n.offset);
    }
    Some((placed, beats.collect()))
}

pub fn judge(lead: &crate::score::Lead, song: &scoregen_core::session::Song, witnesses: &Witnesses) -> Judgement {
    let free = in_free_time(lead, song);
    let (lead, recorded) = free.as_ref().map_or((lead, &lead.beats), |(lead, beats)| (lead, beats));
    let session = crate::arranged::session(song);
    let original = crate::arranged::version(&session, 0);
    let mut judgement = Judgement::default();
    let played = session.state().beat_seconds;
    let first = crate::score::Score::new("original", lead, song, &original);

    let person = witnesses.person.as_ref();
    let person = person.map(|notes| crate::person::on_beats(notes, lead));
    if person.as_ref().is_some_and(|p| !p.is_sure()) {
        judgement.faults.push(crate::score::Fault {
            version: "heard".to_string(),
            ..first.fault("a person's notes find no place in the song", 0.0, 1.0, String::new())
        });
    }
    let person = person.filter(crate::person::Aligned::is_sure);
    let mut bustle = vec![];
    if let Some(person) = &person {
        bustle = first.bustle_of(person);
        judgement.bustle.push(("a person".to_string(), bustle.clone()));
        judgement.numbers.insert(
            "left hand rises and falls with a person's".to_string(),
            correlation(&first.bustle(), &bustle),
        );
        let share = tune_of_a_person(&first, person);
        judgement
            .numbers
            .insert("notes of the tune that a person plays too".to_string(), share);
    }
    let person = person.map_or(vec![], |p| p.notes);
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
    judgement
        .faults
        .extend(crate::arranged::jumps(&first, &original.1, song));
    judgement.faults.extend(first.wrong_pace(&played, recorded));
    let mut efforts = vec![];
    let heard = song.heard.as_ref().unwrap_or(&song.notes);
    let heard = scoregen_core::restyle::full_hands(heard, song.tune.as_ref());
    for (i, (name, stage)) in crate::arranged::VERSIONS.into_iter().enumerate() {
        let hands = crate::arranged::version(&session, stage);
        // The easier versions are made of what was heard.
        let before = if (1..crate::arranged::FAITHFUL).contains(&i) {
            &heard
        } else {
            &original
        };
        let score = crate::score::Score::new(name, lead, song, &hands);
        let faults = &mut judgement.faults;
        faults.extend(beside_the_recording(&score, i < crate::arranged::FAITHFUL));
        faults.extend(crate::arranged::unplayable(&score, &hands, song));
        if i > 0 {
            faults.extend(crate::arranged::lost_tune(&score, before));
            faults.extend(crate::arranged::strange_tones(&score, before));
            faults.extend(crate::arranged::changed_apart(&score, before, &hands));
        }
        let shown = scoregen_core::session::Preview {
            section: None,
            stage,
            everywhere: false,
        };
        if i < crate::arranged::FAITHFUL {
            faults.extend(crate::arranged::blurred(&score, &session, shown, &played));
            if i > 0 {
                let clock = scoregen_core::sound::Clock::new(&song.slowing, song.seconds_per_beat, song.swing);
                let seconds = |at: i32| clock.seconds_at(at);
                let is_easy = stage == scoregen_core::restyle::EASY;
                let easy = is_easy.then_some((&hands.0[..], &seconds as &dyn Fn(i32) -> f64));
                faults.extend(crate::arranged::lost_line(&score, before, easy));
                faults.extend(crate::arranged::lost_rhythm(&score, before, &hands));
                let share = crate::arranged::rhythm_kept(&score, before, &hands);
                let name = format!("attacks of the left hand kept in {name}");
                judgement.numbers.insert(name, share);
            }
            faults.extend(score.busier_than(&bustle));
            judgement.bustle.push((name.to_string(), score.bustle()));
        }
        // The patterns are another way to play, not easier than each other.
        if i < crate::arranged::FAITHFUL {
            efforts.push(crate::arranged::effort(song, &hands));
            judgement.numbers.insert(format!("effort of {name}"), efforts[i]);
        }
        let (xml, _) = session.musicxml(0, song.bars.len(), Some(shown), None, Default::default());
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
            let number = |bar| crate::score::number(&song.bars, bar);
            // The other sections are those of the original.
            let inside = |f: &crate::score::Fault| (number(of.first)..=number(of.end - 1)).contains(&f.bar);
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

fn tune_of_a_person(score: &crate::score::Score<'_>, person: &crate::person::Aligned) -> f64 {
    let is_played = |at: f64| person.passages.iter().any(|p| (p.0..p.1).contains(&at));
    let tune = score.notes.iter().filter(|n| score.is_tune(n));
    let tune: Vec<_> = tune.filter(|n| is_played(crate::score::start(n))).collect();
    let too = tune.iter().filter(|n| {
        let same = |p: &(f64, i32)| (p.0 - crate::score::start(n)).abs() < 0.25 && (p.1 - n.pitch) % 12 == 0;
        person.notes.iter().any(same)
    });
    too.count() as f64 / tune.len().max(1) as f64
}
