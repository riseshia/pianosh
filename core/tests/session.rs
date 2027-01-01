//! The same choices as in the first version, which was written in Python.

#[derive(serde::Deserialize)]
struct Recording {
    song: scoregen_core::session::Song,
    steps: Vec<Step>,
    saved: scoregen_core::session::Saved,
}

#[derive(serde::Deserialize)]
struct Step {
    what: Vec<serde_json::Value>,
    state: serde_json::Value,
    hands: scoregen_core::arrange::HandPair,
}

const HAND: scoregen_core::hand::Size = scoregen_core::hand::Size { span: 20.0 };
/// Stages that the first version did not have. Its proposals were numbered on from fewer.
const NEW_STAGES: usize = 3;
const EASY: usize = scoregen_core::restyle::EASY;

fn recordings() -> Vec<Recording> {
    serde_json::from_str(include_str!("golden/sessions.json")).unwrap()
}

fn renumbered(stage: usize) -> usize {
    if stage < 8 { stage } else { stage + NEW_STAGES }
}

fn act(session: &mut scoregen_core::session::Session, what: &[serde_json::Value]) {
    let number = |i: usize| what[i].as_u64().map(|n| usize::try_from(n).unwrap());
    match what[0].as_str().unwrap() {
        "open" => {}
        "set_stage" => session.set_stage(renumbered(number(1).unwrap()), number(2), what[3] == true),
        "match_others" => session.match_others(),
        "undo_match" if session.state().matched => session.undo(),
        "undo_match" => {}
        "propose" => session.propose(number(1).unwrap(), number(2)).unwrap(),
        other => panic!("unknown step {other}"),
    }
}

/// Everything that is in `expected` is in `found`, where whole numbers may be written as fractions.
fn assert_same(found: &serde_json::Value, expected: &serde_json::Value, place: &str) {
    match (found, expected) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
            for (key, value) in b {
                // Difficulty is measured in another way now, for other stages.
                if key == "stages" || key.to_lowercase().contains("difficult") {
                    continue;
                }
                // Sections have no names any more.
                if key == "name" && a.contains_key("same") {
                    continue;
                }
                if key == "stage" {
                    let stage = value.as_u64().map(|n| renumbered(usize::try_from(n).unwrap()) as u64);
                    assert_eq!(a[key].as_u64(), stage, "{place}.{key}");
                    continue;
                }
                assert_same(&a[key], value, &format!("{place}.{key}"));
            }
        }
        (serde_json::Value::Array(a), serde_json::Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{place}");
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                assert_same(a, b, &format!("{place}[{i}]"));
            }
        }
        (serde_json::Value::Number(a), serde_json::Value::Number(b)) => assert_eq!(a.as_f64(), b.as_f64(), "{place}"),
        _ => assert_eq!(found, expected, "{place}"),
    }
}

#[test]
fn choices_lead_to_the_same_notes() {
    let mut compared = 0;
    for recording in recordings() {
        let mut session = scoregen_core::session::Session::new(recording.song, None, HAND);
        // The first version kept sections with the same melody apart if their names differed.
        let state = serde_json::to_value(session.state()).unwrap();
        let same = |state: &serde_json::Value| -> Vec<serde_json::Value> {
            state["sections"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["same"].clone())
                .collect()
        };
        if same(&state) != same(&recording.steps[0].state) {
            continue;
        }
        compared += 1;
        for step in recording.steps {
            // Later proposals keep away from the new stages too.
            if step.what[0] == "propose" && step.what[1] == 1 {
                break;
            }
            act(&mut session, &step.what);
            // It chooses from the stages there are.
            if step.what[0] == "match_others" {
                continue;
            }
            let sections = step.state["sections"].as_array().unwrap();
            // The first version had one of the former stages, and proposals from 8 on.
            if sections.iter().any(|s| s["stage"] == scoregen_core::restyle::FORMER[0]) {
                continue;
            }
            let state = serde_json::to_value(session.state()).unwrap();
            assert_same(&state, &step.state, &format!("{:?}", step.what));
            assert_eq!(session.hands(None), step.hands, "{:?}", step.what);
        }
    }
    assert!(compared > 0);
}

#[test]
fn choices_are_found_again() {
    for recording in recordings() {
        // Files from the Python version have more in them.
        let last = recording.steps.last().unwrap();
        let opened = scoregen_core::session::Session::new(recording.song.clone(), Some(recording.saved), HAND);
        assert_eq!(opened.hands(None), last.hands);
        let again = scoregen_core::session::Session::new(recording.song, Some(opened.saved()), HAND);
        assert_eq!(again.state(), opened.state());
    }
}

#[test]
fn preview_changes_nothing() {
    let song = recordings().remove(0).song;
    let session = scoregen_core::session::Session::new(song, None, HAND);
    let before = session.hands(None);
    let preview = scoregen_core::session::Preview {
        section: Some(0),
        stage: EASY,
        everywhere: false,
    };
    assert_ne!(session.hands(Some(preview)), before);
    assert_eq!(session.hands(None), before);
}

#[test]
fn excerpt_starts_at_zero_and_ends_with_its_bars() {
    let song = recordings().remove(0).song;
    let excerpt = scoregen_core::session::Session::new(song, None, HAND).excerpt(6, 4, None);
    assert_eq!((excerpt.bars.len(), excerpt.bars[0].start), (2, 0));
    let end = scoregen_core::restyle::bar_end(excerpt.bars[1]);
    assert!(
        excerpt
            .right
            .iter()
            .chain(&excerpt.left)
            .all(|n| n.start >= 0 && n.start + n.duration <= end)
    );
}

/// The open arrangement, and of each its name and its stage.
type Shelf = (Option<usize>, Vec<(Option<String>, Option<usize>)>);

fn shelf(session: &scoregen_core::session::Session) -> Shelf {
    let found = session.arrangements();
    (found.open, found.all.into_iter().map(|a| (a.name, a.stage)).collect())
}

#[test]
fn arrangements_do_not_change_each_other() {
    let song = recordings().remove(0).song;
    let mut session = scoregen_core::session::Session::new(song.clone(), None, HAND);
    let original = session.hands(None);
    assert_eq!(shelf(&session), (None, vec![]));

    session.set_stage(EASY, None, true);
    let easy = session.hands(None);
    session.save_as_new(Some("Mine".to_string()));
    session.save_as_new(None);
    session.set_stage(5, None, true);
    session.save();
    let numbers = |session: &scoregen_core::session::Session| {
        session.arrangements().all.iter().map(|a| a.number).collect::<Vec<_>>()
    };
    assert_eq!(numbers(&session), [1, 2]);
    let both = vec![(Some("Mine".to_string()), Some(EASY)), (None, Some(5))];
    assert_eq!(shelf(&session), (Some(1), both.clone()));

    session.open(Some(0));
    assert_eq!(session.hands(None), easy);
    let mut again = scoregen_core::session::Session::new(song, Some(session.saved()), HAND);
    assert_eq!(shelf(&again), (Some(0), both.clone()));
    assert_eq!(again.hands(None), easy);

    again.open(None);
    assert_eq!(again.hands(None), original);
    assert_eq!(shelf(&again), (None, both.clone()));
    again.open(Some(0));
    again.delete();
    assert_eq!(shelf(&again), (None, both[1..].to_vec()));
    again.number_after(4);
    assert_eq!(again.arrangements().next, 5);
    again.save_as_new(None);
    assert_eq!(numbers(&again), [2, 5]);
}

#[test]
fn choices_from_before_there_were_arrangements_become_one() {
    let song = recordings().remove(0).song;
    let mut session = scoregen_core::session::Session::new(song.clone(), None, HAND);
    session.set_stage(EASY, None, true);
    let mut old = serde_json::to_value(session.saved()).unwrap();
    old.as_object_mut()
        .unwrap()
        .retain(|key, _| !["arrangements", "open"].contains(&key.as_str()));
    let opened = scoregen_core::session::Session::new(song, Some(serde_json::from_value(old).unwrap()), HAND);
    assert_eq!(shelf(&opened), (Some(0), vec![(None, Some(EASY))]));
    assert!(!opened.arrangements().unsaved);
    assert_eq!(opened.hands(None), session.hands(None));
}

/// What a version that still had this stage wrote for a song: one section with a proposal and the others with the stage.
fn saved_with(session: &mut scoregen_core::session::Session, stage: usize) -> scoregen_core::session::Saved {
    session.set_stage(stage, None, true);
    session.rename(Some("Mine".to_string()));
    session.propose(0, None).unwrap();
    session.set_stage(scoregen_core::restyle::STAGES.len() + 1, Some(0), false);
    session.saved()
}

#[test]
fn choices_of_a_former_stage_become_easy_and_nothing_else_changes() {
    let song = recordings().remove(0).song;
    for former in [&[scoregen_core::restyle::SPARSE][..], &scoregen_core::restyle::FORMER].concat() {
        let mut session = scoregen_core::session::Session::new(song.clone(), None, HAND);
        let opened = scoregen_core::session::Session::new(song.clone(), Some(saved_with(&mut session, former)), HAND);
        let mut wanted = scoregen_core::session::Session::new(song.clone(), None, HAND);
        saved_with(&mut wanted, EASY);
        assert!(wanted.state().sections.iter().any(|s| s.stage == EASY));
        assert_eq!(opened.state(), wanted.state(), "stage {former}");
        assert_eq!(opened.hands(None), wanted.hands(None), "stage {former}");
        assert_eq!(shelf(&opened), shelf(&wanted), "stage {former}");
    }
}

#[test]
fn a_proposal_that_had_the_number_of_a_former_stage_is_still_that_proposal() {
    let song = recordings().remove(0).song;
    let mut session = scoregen_core::session::Session::new(song.clone(), None, HAND);
    let saved = saved_with(&mut session, EASY);
    let mut old = serde_json::to_value(&saved).unwrap();
    old["stages"] = 8.into();
    old["arrangements"] = serde_json::json!([]);
    old["open"] = serde_json::Value::Null;
    let levels = old["levels"].as_array_mut().unwrap();
    levels.fill(0.into());
    levels[0] = 9.into();
    let opened = scoregen_core::session::Session::new(song, Some(serde_json::from_value(old).unwrap()), HAND);
    let second = scoregen_core::restyle::STAGES.len() + 1;
    assert_eq!(opened.state().sections[0].stage, second);
}

#[test]
fn file_name_is_allowed_by_windows() {
    let mut song = recordings().remove(0).song;
    song.name = "A/B?".to_string();
    let session = scoregen_core::session::Session::new(song, None, HAND);
    assert_eq!(session.file_name("Easy: 10.3."), "A_B_ - Easy_ 10.3");
}

#[test]
fn a_change_is_saved_when_that_is_asked_for() {
    let song = recordings().remove(0).song;
    let mut session = scoregen_core::session::Session::new(song, None, HAND);
    session.set_stage(EASY, None, true);
    // The original cannot be saved over.
    session.save();
    assert_eq!(shelf(&session), (None, vec![]));
    assert!(session.arrangements().unsaved);
    session.save_as_new(None);
    assert_eq!(shelf(&session), (Some(0), vec![(None, Some(EASY))]));
    assert!(!session.arrangements().unsaved);

    session.set_stage(5, None, true);
    session.rename(Some("Mine".to_string()));
    assert_eq!(shelf(&session), (Some(0), vec![(Some("Mine".to_string()), Some(EASY))]));
    assert!(session.arrangements().unsaved);
    session.save();
    assert_eq!(shelf(&session), (Some(0), vec![(Some("Mine".to_string()), Some(5))]));
    assert!(!session.arrangements().unsaved);

    // What is unsaved goes into the new one only.
    session.set_stage(6, None, true);
    session.save_as_new(None);
    let both = vec![(Some("Mine".to_string()), Some(5)), (None, Some(6))];
    assert_eq!(shelf(&session), (Some(1), both.clone()));
    session.set_stage(7, None, true);
    session.open(Some(1));
    assert_eq!(session.state().sections[0].stage, 6);
    assert_eq!(shelf(&session), (Some(1), both));
}

#[test]
fn undoing_past_a_save_leaves_what_was_saved() {
    let song = recordings().remove(0).song;
    let mut session = scoregen_core::session::Session::new(song, None, HAND);
    let original = session.hands(None);
    session.set_stage(EASY, None, true);
    session.save_as_new(None);
    session.set_stage(5, None, true);
    session.save();
    let saved = shelf(&session);
    session.undo();
    assert_eq!(session.state().sections[0].stage, EASY);
    session.undo();
    assert_eq!(session.hands(None), original);
    assert!(session.arrangements().unsaved && !session.arrangements().undoable);
    assert_eq!(shelf(&session), saved);
    session.redo();
    session.redo();
    assert!(!session.arrangements().unsaved);
    assert_eq!(shelf(&session), saved);
}

#[test]
fn unsaved_changes_are_found_again() {
    let song = recordings().remove(0).song;
    let again = |session: &scoregen_core::session::Session| {
        // As it is written into a file.
        let text = serde_json::to_string(&session.saved()).unwrap();
        let opened = scoregen_core::session::Session::new(song.clone(), serde_json::from_str(&text).unwrap(), HAND);
        assert_eq!(opened.hands(None), session.hands(None));
        assert_eq!(shelf(&opened), shelf(session));
        assert_eq!(opened.arrangements().unsaved, session.arrangements().unsaved);
        opened
    };
    let mut session = scoregen_core::session::Session::new(song.clone(), None, HAND);
    session.set_stage(EASY, None, true);
    let mut session = again(&session);
    assert!(session.arrangements().unsaved);
    session.save_as_new(None);
    let mut session = again(&session);
    assert!(!session.arrangements().unsaved);
    session.set_stage(5, Some(0), false);
    assert!(again(&session).arrangements().unsaved);
}

#[test]
fn of_an_overwritten_score_only_the_arrangements_are_left() {
    let song = recordings().remove(0).song;
    let mut session = scoregen_core::session::Session::new(song.clone(), None, HAND);
    assert!(!session.saved().is_unsaved());
    session.set_stage(5, None, true);
    assert!(session.saved().is_unsaved());
    assert!(session.saved().without_original().is_none());
    session.save_as_new(None);
    let arrangement = session.hands(None);
    assert!(!session.saved().is_unsaved());

    session.open(None);
    session.set_stage(EASY, None, true);
    assert!(session.saved().is_unsaved());
    let left = scoregen_core::session::Session::new(song, session.saved().without_original(), HAND);
    assert_eq!(left.arrangements().open, Some(0));
    assert!(!left.arrangements().unsaved);
    assert_eq!(left.hands(None), arrangement);
}

#[test]
fn a_change_can_be_taken_back() {
    let recording = recordings().remove(0);
    let mut session = scoregen_core::session::Session::new(recording.song, None, HAND);
    assert!(!session.arrangements().undoable);
    session.set_stage(3, None, true);
    let easy = session.hands(None);
    session.set_stage(5, Some(0), false);
    assert_ne!(session.hands(None), easy);
    session.undo();
    assert_eq!(session.hands(None), easy);
    session.undo();
    assert!(!session.arrangements().undoable);
    session.redo();
    assert_eq!(session.hands(None), easy);
    assert!(session.arrangements().redoable);
    // Another change leaves nothing to go on to.
    session.set_stage(EASY, None, true);
    assert!(!session.arrangements().redoable);
}

#[test]
fn a_preview_can_be_of_the_whole_song() {
    let recording = recordings().remove(0);
    let mut session = scoregen_core::session::Session::new(recording.song, None, HAND);
    let preview = scoregen_core::session::Preview {
        section: None,
        stage: 3,
        everywhere: false,
    };
    let heard = session.hands(Some(preview));
    session.set_stage(3, None, true);
    assert_eq!(heard, session.hands(None));
}

#[test]
fn a_preview_shows_what_will_be_changed() {
    for recording in recordings() {
        let mut session = scoregen_core::session::Session::new(recording.song, None, HAND);
        let state = session.state();
        let Some(section) = state.sections.iter().position(|s| !s.same.is_empty()) else {
            continue;
        };
        for stage in [3, state.stages.len()] {
            let preview = scoregen_core::session::Preview {
                section: Some(section),
                stage,
                everywhere: true,
            };
            let heard = session.hands(Some(preview));
            session.set_stage(stage, Some(section), true);
            assert_eq!(heard, session.hands(None));
            session.undo();
        }
    }
}

#[test]
fn a_figure_made_for_a_bar_is_silent_with_the_band() {
    let mut song = recordings().remove(0).song;
    let held = |song: &scoregen_core::session::Song| {
        let mut session = scoregen_core::session::Session::new(song.clone(), None, HAND);
        session.set_stage(5, None, true);
        session.hands(None).1
    };
    let before = held(&song);
    let long = before.iter().find(|n| n.duration >= 48).unwrap();
    let (from, to) = (long.start + 12, long.start + 24);
    song.stops = vec![(from, to)];
    let after = held(&song);
    assert!(after.iter().all(|n| n.start + n.duration <= from || n.start >= to));
    let back = after.iter().find(|n| (n.start, n.pitch) == (to, long.pitch)).unwrap();
    assert_eq!(back.start + back.duration, long.start + long.duration);
    // After the end there is no return.
    song.stops = vec![(from, i32::MAX)];
    let after = held(&song);
    dbg!(
        long,
        from,
        after.contains(long),
        after.iter().filter(|n| n.start >= from).take(4).collect::<Vec<_>>(),
        song.tune.as_ref().map(|t| t.notes.len())
    );
    let tune = song.tune.map(|t| t.notes).unwrap_or_default();
    assert!(after.contains(long) && after.iter().all(|n| n.start < from || tune.contains(n)));
}

#[test]
fn a_bar_is_not_held_into_its_stop_because_another_is_longer() {
    let mut song = recordings().remove(0).song;
    let bar = |start, duration| {
        [43, 72, 76].map(|pitch| scoregen_core::note::Note {
            start,
            duration,
            pitch,
            velocity: 80,
            onset: 0.0,
        })
    };
    song.notes = [bar(0, 96), bar(96, 60)].concat();
    song.bars = [0, 96]
        .map(|start| scoregen_core::note::Bar { start, beats: 4 })
        .to_vec();
    song.sections = vec![];
    song.tune = None;
    song.stops = vec![(156, 192)];
    let session = scoregen_core::session::Session::new(song, None, HAND);
    for stage in 0..session.state().stages.len() {
        let hands = session.hands(Some(scoregen_core::session::Preview {
            section: None,
            stage,
            everywhere: true,
        }));
        let mut all = hands.0.iter().chain(&hands.1);
        assert!(
            all.all(|n| n.start >= 192 || n.start + n.duration <= 156 || n.start + n.duration <= 96),
            "stage {stage}: {hands:?}"
        );
    }
}

#[test]
fn what_an_earlier_version_stored_can_be_opened() {
    let mut song = serde_json::to_value(&recordings()[0].song).unwrap();
    song.as_object_mut().unwrap().remove("harmony");
    // Only where they begin, as it was kept for a while.
    song["chords"] = serde_json::json!([0, 96]);
    song["slowing"] = serde_json::json!([[12, 0.9], [24, 0.7]]);
    let open = |saved| {
        let song = serde_json::from_value(song.clone()).unwrap();
        scoregen_core::session::Session::new(song, saved, HAND)
    };
    let mut session = open(None);
    session.propose(0, None).unwrap();
    let first = scoregen_core::restyle::STAGES.len();
    session.set_stage(first, Some(0), false);
    let hands = session.hands(None);
    let mut saved = serde_json::to_value(session.saved()).unwrap();
    for spec in saved["proposals"][0].as_array_mut().unwrap() {
        spec["color"] = "seventh".into();
        spec["bass"] = "walking".into();
        spec["ending"] = "turn".into();
        spec["fills"] = serde_json::json!([{ "bar": 0, "at": 12, "length": 12, "pitch": 72 }]);
    }
    let session = open(Some(serde_json::from_value(saved.clone()).unwrap()));
    assert_eq!(session.hands(None), hands);
    let levels = serde_json::to_value(session.saved()).unwrap()["levels"].clone();
    assert_eq!(levels, saved["levels"]);
    assert_eq!(levels[0], first);
    let excerpt = session.excerpt(0, session.song().bars.len(), None);
    assert!(!excerpt.pedal.is_empty() && !session.sounding(&excerpt).is_empty());
}

#[test]
fn chords_are_named_where_they_were_heard_and_change() {
    let mut song = recordings().swap_remove(0).song;
    let written = |song: &scoregen_core::session::Song, chord_names| {
        let session = scoregen_core::session::Session::with_stages(song.clone(), HAND);
        let extras = scoregen_core::session::Extras {
            chord_names,
            ..Default::default()
        };
        session.musicxml(0, song.bars.len(), None, None, extras).0
    };
    // What is guessed from the notes is not printed.
    assert!(song.harmony.is_empty() && !written(&song, true).contains("<harmony"));
    let change = |start: i32, end: i32, chord: [i32; 3], bass| scoregen_core::restyle::Change {
        start,
        end,
        bass,
        chord: chord.to_vec(),
    };
    let (c, g) = ([0, 4, 7], [7, 11, 2]);
    song.harmony = vec![
        change(0, 96, c, 0),
        change(96, 144, c, 0),
        change(144, 192, g, 11),
        change(192, 240, c, 0),
        // Nothing was heard before the next.
        change(264, 288, c, 0),
    ];
    let (without, with) = (written(&song, false), written(&song, true));
    let names: Vec<_> = with.split("<harmony").skip(1).collect();
    assert_eq!(names.len(), 4);
    assert!(names[1].contains("<root-step>G</root-step>") && names[1].contains("<bass-step>B</bass-step>"));
    assert_eq!(names[1].split("<offset>").nth(1).unwrap().split('<').next(), Some("48"));
    // Nothing else is changed by them.
    let mut left_out = with.clone();
    while let Some((before, rest)) = left_out.split_once("<harmony") {
        left_out = [before, rest.split_once("</harmony>").unwrap().1].concat();
    }
    assert_eq!(left_out, without);
}

#[test]
fn sections_that_were_heard_have_the_letters_of_the_map() {
    let mut song = recordings().swap_remove(0).song;
    let marks = |song: &scoregen_core::session::Song, section_letters| {
        let session = scoregen_core::session::Session::with_stages(song.clone(), HAND);
        let extras = scoregen_core::session::Extras {
            section_letters,
            ..Default::default()
        };
        let xml = session.musicxml(0, song.bars.len(), None, None, extras).0;
        let measures = xml.split("<measure ").skip(1).enumerate();
        let marked = measures.filter_map(|(bar, measure)| {
            let (_, rest) = measure.split_once("<rehearsal enclosure=\"square\">")?;
            Some((bar, rest.split('<').next()?.to_string()))
        });
        let sections = session.state().sections;
        let map: Vec<_> = sections.into_iter().map(|s| (s.first, s.letter)).collect();
        (marked.collect::<Vec<_>>(), map)
    };
    let (marked, map) = marks(&song, true);
    assert!(!marked.is_empty() && marked == map);
    assert!(marks(&song, false).0.is_empty());
    // The map then shows eight bars each, which are no sections of the music.
    song.sections.clear();
    let (marked, map) = marks(&song, true);
    assert!(marked.is_empty() && !map.is_empty());
}
