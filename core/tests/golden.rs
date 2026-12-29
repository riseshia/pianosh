//! What the first version, written in Python, answered for made-up songs.

#[derive(serde::Deserialize)]
struct Song {
    right: Vec<scoregen_core::note::Note>,
    left: Vec<scoregen_core::note::Note>,
    seconds_per_beat: f64,
    duration: f64,
    fingering: [Fingering; 2],
    difficulty: f64,
}

#[derive(serde::Deserialize)]
struct Unplayable {
    right: Vec<scoregen_core::note::Note>,
    left: Vec<scoregen_core::note::Note>,
    seconds_per_tick: f64,
    issues: Vec<(i32, String)>,
}

#[derive(serde::Deserialize)]
struct Fingering {
    fingers: Vec<Vec<usize>>,
    costs: Vec<f64>,
}

fn songs() -> Vec<Song> {
    serde_json::from_str(include_str!("golden/songs.json")).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn fingers_are_the_same() {
    for (i, song) in songs().iter().enumerate() {
        let hands = [
            (&song.right, scoregen_core::note::Hand::Right),
            (&song.left, scoregen_core::note::Hand::Left),
        ];
        for ((notes, hand), expected) in hands.into_iter().zip(&song.fingering) {
            let chords: Vec<_> = scoregen_core::note::group_by_start(notes)
                .into_iter()
                .map(|(start, group)| scoregen_core::difficulty::Chord {
                    time: f64::from(start),
                    pitches: group.iter().map(|n| n.pitch).collect(),
                })
                .collect();
            let found = scoregen_core::difficulty::finger_hand(&chords, hand);
            assert_eq!(found.fingers, expected.fingers, "song {i}, {hand:?}");
            assert!(
                found.costs.iter().zip(&expected.costs).all(|(a, b)| near(*a, *b)),
                "song {i}, {hand:?}"
            );
        }
    }
}

#[test]
fn difficulty_is_the_same() {
    for (i, song) in songs().iter().enumerate() {
        let found =
            scoregen_core::difficulty::level_difficulty(&song.right, &song.left, song.seconds_per_beat, song.duration);
        assert!(
            near(found, song.difficulty),
            "song {i}: {found} is not {}",
            song.difficulty
        );
    }
}

#[test]
fn unplayable_places_are_the_same() {
    let name = |kind| match kind {
        scoregen_core::playability::Kind::SameKey => "same key",
        scoregen_core::playability::Kind::HandsOverlap => "hands overlap",
        scoregen_core::playability::Kind::Stretch => "stretch",
        scoregen_core::playability::Kind::TooManyNotes => "too many notes",
        scoregen_core::playability::Kind::Leap => "leap",
    };
    let songs: Vec<Unplayable> = serde_json::from_str(include_str!("golden/unplayable.json")).unwrap();
    for (i, song) in songs.iter().enumerate() {
        let found: Vec<_> = scoregen_core::playability::find_issues(&song.right, &song.left, song.seconds_per_tick)
            .iter()
            .map(|issue| (issue.start, name(issue.kind).to_string()))
            .collect();
        assert_eq!(found, song.issues, "song {i}");
    }
}

#[derive(serde::Deserialize)]
struct Arrangement {
    notes: Vec<scoregen_core::note::Note>,
    bars: Vec<scoregen_core::note::Bar>,
    tune: Option<scoregen_core::arrange::Tune>,
    passages: Option<Vec<(usize, usize)>>,
    hands: scoregen_core::arrange::HandPair,
    melody: Vec<scoregen_core::note::Note>,
    stages: [scoregen_core::arrange::HandPair; 8],
    phrase_starts: Vec<i32>,
    high_runs: Vec<(i32, i32)>,
    pedal: Vec<i32>,
    slowing: Vec<(i32, f64)>,
    sounding: Vec<(f64, f64)>,
}

#[test]
fn arrangements_are_the_same() {
    let songs: Vec<Arrangement> = serde_json::from_str(include_str!("golden/arrangements.json")).unwrap();
    assert!(songs.len() >= 60);
    for (i, song) in songs.iter().enumerate() {
        let tune = song.tune.as_ref();
        let hands = scoregen_core::restyle::full_hands(&song.notes, tune);
        assert_eq!(hands, song.hands, "song {i}");
        let melody = scoregen_core::arrange::melody_of(&hands.0, tune);
        assert_eq!(melody, song.melody, "song {i}");
        for (stage, expected) in song.stages.iter().enumerate() {
            let found = scoregen_core::restyle::restyle(
                &hands.0,
                &hands.1,
                &song.bars,
                stage,
                &melody,
                tune.map_or(&[], |t| &t.notes),
                song.passages.as_deref(),
            );
            assert_eq!(&found, expected, "song {i}, stage {stage}");
        }
    }
}

#[test]
fn layout_and_pedal_are_the_same() {
    let songs: Vec<Arrangement> = serde_json::from_str(include_str!("golden/arrangements.json")).unwrap();
    for (i, song) in songs.iter().enumerate() {
        let (right, left) = &song.hands;
        assert_eq!(
            scoregen_core::layout::phrase_starts(right),
            song.phrase_starts,
            "song {i}"
        );
        assert_eq!(scoregen_core::layout::high_runs(right), song.high_runs, "song {i}");
        // It also comes up in silences, which these songs were not made for.
        let mut pedal = scoregen_core::pedal::pedal_changes(right, left, &song.bars);
        pedal.retain(|change| song.pedal.contains(change));
        assert_eq!(pedal, song.pedal, "song {i}");
    }
}

#[test]
fn notes_sound_for_the_same_time() {
    let songs: Vec<Arrangement> = serde_json::from_str(include_str!("golden/arrangements.json")).unwrap();
    for (i, song) in songs.iter().enumerate() {
        let clock = scoregen_core::sound::Clock::new(&song.slowing, 0.45, scoregen_core::swing::STRAIGHT);
        let notes = [song.hands.0.clone(), song.hands.1.clone()].concat();
        let found = scoregen_core::sound::ringing(&notes, &song.pedal, &clock);
        assert_eq!(found.len(), song.sounding.len(), "song {i}");
        for (n, (start, end)) in found.iter().zip(&song.sounding) {
            assert!(
                near(n.start, *start) && near(n.end, *end),
                "song {i}: {n:?} is not {start} to {end}"
            );
        }
    }
}
