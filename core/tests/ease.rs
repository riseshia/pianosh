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

/// The ends of what `a_little_below` asks for.
const AIMS: [f64; 2] = [0.6, 0.75];

fn eased(song: &Song, span: f64, aim: f64) -> scoregen_core::arrange::HandPair {
    let player = scoregen_core::ease::Player {
        size: scoregen_core::hand::Size { span },
        seconds_per_beat: 0.5,
        aim,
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

type Places = std::collections::BTreeSet<(i32, i32)>;

fn places(hands: &scoregen_core::arrange::HandPair) -> Places {
    let notes = hands.0.iter().chain(&hands.1);
    notes.map(|n| (n.start, n.pitch)).collect()
}

#[test]
fn no_sung_note_is_lost() {
    for (i, song) in songs().iter().enumerate() {
        for aim in AIMS {
            let (played, sung) = (places(&eased(song, 20.0, aim)), sung(song));
            for place in places(&song.hands).intersection(&sung) {
                assert!(played.contains(place), "song {i}: {place:?}");
            }
        }
    }
}

#[test]
fn the_bass_that_opens_a_bar_stays() {
    for (i, song) in songs().iter().enumerate() {
        let (now, sung) = (eased(song, 20.0, AIMS[0]), sung(song));
        for bar in &song.bars {
            // What is sung comes before the bass.
            let own = scoregen_core::restyle::in_bar(&song.hands.1, *bar);
            if own.iter().any(|n| sung.contains(&(n.start, n.pitch))) {
                continue;
            }
            let first = |notes: &[scoregen_core::note::Note]| {
                let own = scoregen_core::restyle::in_bar(notes, *bar);
                let first = own.iter().min_by_key(|n| (n.start, n.pitch)).copied();
                // Where the hands are in each other's way it goes down an octave.
                first.map(|n| (n.start, n.pitch % 12))
            };
            assert_eq!(first(&now.1), first(&song.hands.1), "song {i} at {}", bar.start);
        }
    }
}

#[test]
fn no_grip_is_out_of_reach() {
    for span in [17.0, 20.0] {
        let size = scoregen_core::hand::Size { span };
        for (i, song) in songs().iter().enumerate() {
            let (now, sung) = (eased(song, span, AIMS[1]), sung(song));
            for (notes, hand) in [
                (&now.0, scoregen_core::note::Hand::Right),
                (&now.1, scoregen_core::note::Hand::Left),
            ] {
                let attacks = scoregen_core::hand::attacks(notes, 0.5);
                let grips = scoregen_core::playing::play(&attacks, hand, size);
                for ((start, group), grip) in scoregen_core::note::group_by_start(notes).iter().zip(grips) {
                    // Two sung notes at once both stay.
                    if group.iter().all(|n| !sung.contains(&(n.start, n.pitch))) {
                        assert!(
                            grip.effort.joints <= scoregen_core::pose::REACHED,
                            "song {i} at {start}, span {span}: {:?}",
                            grip.keys
                        );
                    }
                }
            }
        }
    }
}

fn note(start: i32, duration: i32, pitch: i32) -> scoregen_core::note::Note {
    scoregen_core::note::Note {
        start,
        duration,
        pitch,
        velocity: 80,
        onset: 0.0,
    }
}

fn four_bars() -> Vec<scoregen_core::note::Bar> {
    (0..4)
        .map(|i| scoregen_core::note::Bar {
            start: i * 96,
            beats: 4,
        })
        .collect()
}

fn player(seconds_per_beat: f64) -> scoregen_core::ease::Player {
    scoregen_core::ease::Player {
        size: scoregen_core::hand::Size { span: 20.0 },
        seconds_per_beat,
        aim: AIMS[1],
    }
}

#[test]
fn what_is_comfortable_stays_whole() {
    let right: Vec<_> = (0..16)
        .flat_map(|i| [72, 76, 79].map(|p| note(i * 24, 24, p)))
        .collect();
    let left: Vec<_> = (0..16)
        .flat_map(|i| [48, 52, 55].map(|p| note(i * 24, 24, p)))
        .collect();
    let now = scoregen_core::ease::ease(&player(0.6), &right, &left, &four_bars(), &[]);
    assert_eq!(now, (right, left));
}

/// Chords in quick eighths, which one hand can hardly repeat.
#[test]
fn hurried_chords_keep_their_rhythm_and_harmony() {
    let left: Vec<_> = (0..32)
        .flat_map(|i| [48, 52, 55].map(|p| note(i * 12, 12, p)))
        .collect();
    let now = scoregen_core::ease::ease(&player(0.3), &[], &left, &four_bars(), &[]).1;
    let groups = scoregen_core::note::group_by_start(&now);
    assert_eq!(groups.len(), 32);
    assert!(now.len() < left.len());
    for beat in groups.chunks(2) {
        let tones: std::collections::BTreeSet<_> = beat.iter().flat_map(|(_, g)| g).map(|n| n.pitch).collect();
        assert_eq!(tones, [48, 52, 55].into());
    }
}
