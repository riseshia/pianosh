//! What a player can count on in the versions that are made for a hand.

#[derive(serde::Deserialize)]
struct Song {
    bars: Vec<scoregen_core::note::Bar>,
    tune: Option<scoregen_core::arrange::Tune>,
    hands: scoregen_core::arrange::HandPair,
}

fn songs() -> Vec<Song> {
    serde_json::from_str(include_str!("golden/arrangements.json")).unwrap()
}

fn eased(song: &Song, reach: f64) -> scoregen_core::arrange::HandPair {
    let player = scoregen_core::ease::Player {
        reach: scoregen_core::hand::Reach(reach),
        seconds_per_beat: 0.5,
    };
    let sung = song.tune.as_ref().map_or(&[][..], |t| &t.notes);
    scoregen_core::ease::ease(&player, &song.hands.0, &song.hands.1, &song.bars, sung)
}

/// Starts and pitches of what is sung.
fn sung(song: &Song) -> std::collections::BTreeSet<(i32, i32)> {
    song.tune
        .iter()
        .flat_map(|t| &t.notes)
        .map(|n| (n.start, n.pitch))
        .collect()
}

#[test]
fn no_sung_note_is_lost() {
    for (i, song) in songs().iter().enumerate() {
        let (now, sung) = (eased(song, 11.0), sung(song));
        let places = |hands: &scoregen_core::arrange::HandPair| -> std::collections::BTreeSet<(i32, i32)> {
            let notes = hands.0.iter().chain(&hands.1);
            notes.map(|n| (n.start, n.pitch)).collect()
        };
        let played = places(&now);
        let before = song.hands.0.iter().chain(&song.hands.1);
        for n in before.filter(|n| sung.contains(&(n.start, n.pitch))) {
            assert!(played.contains(&(n.start, n.pitch)), "song {i}: {n:?}");
        }
    }
}

#[test]
fn no_grip_is_wider_than_the_hand() {
    for reach in [9.0, 11.0, 12.3, 14.0, 16.0] {
        for (i, song) in songs().iter().enumerate() {
            let (now, sung) = (eased(song, reach), sung(song));
            for (start, grip) in [&now.0, &now.1]
                .into_iter()
                .flat_map(|h| scoregen_core::note::group_by_start(h))
            {
                // Two sung notes at once both stay.
                if grip.iter().any(|n| sung.contains(&(n.start, n.pitch))) {
                    continue;
                }
                assert!(
                    f64::from(grip[grip.len() - 1].pitch - grip[0].pitch) <= reach,
                    "song {i} at {start}, reach {reach}"
                );
            }
        }
    }
}

#[test]
fn a_comfortable_chord_stays_whole() {
    let note = |start, pitch| scoregen_core::note::Note {
        start,
        duration: 24,
        pitch,
        velocity: 80,
        onset: 0.0,
    };
    let bars: Vec<_> = (0..4)
        .map(|i| scoregen_core::note::Bar {
            start: i * 96,
            beats: 4,
        })
        .collect();
    let right: Vec<_> = (0..16).flat_map(|i| [72, 76, 79].map(|p| note(i * 24, p))).collect();
    let left: Vec<_> = (0..16)
        .flat_map(|i| {
            if i % 4 == 0 {
                vec![note(i * 24, 36), note(i * 24, 48)]
            } else {
                [48, 52, 55].map(|p| note(i * 24, p)).to_vec()
            }
        })
        .collect();
    let player = scoregen_core::ease::Player {
        reach: scoregen_core::hand::Reach(11.0),
        seconds_per_beat: 0.6,
    };
    let (now_right, now_left) = scoregen_core::ease::ease(&player, &right, &left, &bars, &[]);
    assert_eq!(now_right, right);
    // Only the upper end of each octave is gone.
    let expected: Vec<_> = left
        .into_iter()
        .filter(|n| n.start % 96 != 0 || n.pitch != 48)
        .collect();
    assert_eq!(now_left, expected);
}

#[test]
fn a_hand_of_20_cm_just_misses_a_comfortable_octave() {
    let reach = |span| scoregen_core::hand::Reach::from(scoregen_core::hand::Size { span }).0;
    assert_eq!(reach(20.0), 11.0);
    assert!(reach(21.0) < 12.0 && reach(21.5) > 12.0);
}
