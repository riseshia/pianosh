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

/// The ends of what is asked for.
const AIMS: [f64; 2] = [0.5, 0.75];

fn eased(song: &Song, span: f64, aim: f64) -> scoregen_core::arrange::HandPair {
    let player = scoregen_core::ease::Player {
        size: scoregen_core::hand::Size { span },
        seconds_per_beat: 0.5,
        aim,
        place: scoregen_core::ease::Place::Chord,
    };
    let sung = song.tune.as_ref().map_or(&[][..], |t| &t.notes);
    scoregen_core::ease::ease(&player, &song.hands.0, &song.hands.1, &song.bars, sung, &[])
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
        place: scoregen_core::ease::Place::Chord,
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
    let now = scoregen_core::ease::ease(&player(0.6), &right, &left, &four_bars(), &[], &[]);
    assert_eq!(now, (right, left));
}

/// Chords in quick eighths, which one hand can hardly repeat.
#[test]
fn hurried_chords_keep_their_rhythm_and_harmony() {
    let left: Vec<_> = (0..32)
        .flat_map(|i| [48, 52, 55].map(|p| note(i * 12, 12, p)))
        .collect();
    let now = scoregen_core::ease::ease(&player(0.3), &[], &left, &four_bars(), &[], &[]).1;
    let groups = scoregen_core::note::group_by_start(&now);
    assert_eq!(groups.len(), 32);
    assert!(now.len() < left.len());
    for beat in groups.chunks(2) {
        let tones: std::collections::BTreeSet<_> = beat.iter().flat_map(|(_, g)| g).map(|n| n.pitch).collect();
        assert_eq!(tones, [48, 52, 55].into());
    }
}

/// A slow way costs little effort, but it is still a way.
#[test]
fn the_left_hand_stays_in_one_place() {
    let bar = [(0, 36), (24, 52), (24, 55), (48, 43), (72, 57), (72, 60)];
    let left: Vec<_> = (0..4)
        .flat_map(|i| bar.map(|(start, pitch)| note(i * 96 + start, 24, pitch)))
        .collect();
    let player = scoregen_core::ease::Player {
        place: scoregen_core::ease::Place::Bar,
        ..player(1.0)
    };
    let now = scoregen_core::ease::ease(&player, &[], &left, &four_bars(), &[], &[]).1;
    let struck = |notes: &[scoregen_core::note::Note]| -> Vec<i32> {
        scoregen_core::note::group_by_start(notes)
            .into_iter()
            .map(|(start, _)| start)
            .collect()
    };
    assert_eq!(struck(&now), struck(&left));
    for bar in four_bars() {
        let pitches = now
            .iter()
            .filter(|n| (bar.start..bar.start + 96).contains(&n.start))
            .map(|n| n.pitch);
        let (low, high) = (pitches.clone().min().unwrap(), pitches.max().unwrap());
        assert!(low % 12 == 0 && high - low <= 12, "{low} to {high}");
    }
}

#[test]
fn the_left_hand_moves_with_the_chord_or_with_the_bar() {
    let left: Vec<_> = (0..4)
        .flat_map(|i| [(0, 36), (24, 43), (48, 53), (72, 57)].map(|(start, pitch)| note(i * 96 + start, 24, pitch)))
        .collect();
    let harmony: Vec<_> = (0..8)
        .map(|i| scoregen_core::restyle::Change {
            start: i * 48,
            end: (i + 1) * 48,
            bass: [0, 5][i as usize % 2],
            chord: [vec![0, 4, 7], vec![0, 5, 9]][i as usize % 2].clone(),
        })
        .collect();
    let eased = |place| {
        let player = scoregen_core::ease::Player { place, ..player(1.0) };
        scoregen_core::ease::ease(&player, &[], &left, &four_bars(), &[], &harmony).1
    };
    assert_eq!(eased(scoregen_core::ease::Place::Chord), left);
    let pitches: Vec<i32> = eased(scoregen_core::ease::Place::Bar)
        .iter()
        .take(4)
        .map(|n| n.pitch)
        .collect();
    assert_eq!(pitches, [36, 43, 41, 45]);
}

/// Octaves in turn would become the same key twice as fast.
#[test]
fn a_nearer_left_hand_does_not_repeat_keys() {
    let left: Vec<_> = (0..4)
        .flat_map(|i| {
            [(0, 41), (12, 48), (24, 60), (36, 57), (48, 48)].map(|(start, pitch)| note(i * 96 + start, 12, pitch))
        })
        .collect();
    let player = scoregen_core::ease::Player {
        place: scoregen_core::ease::Place::Bar,
        ..player(1.0)
    };
    let now = scoregen_core::ease::ease(&player, &[], &left, &four_bars(), &[], &[]).1;
    assert!(now.windows(2).all(|w| w[0].pitch != w[1].pitch), "{now:?}");
    assert_eq!(now[0].pitch, 41);
}

#[test]
fn a_nearer_left_hand_does_not_leap_to_the_next_bar() {
    let bars = [vec![(0, 40), (24, 56), (84, 52)], vec![(0, 37), (24, 56)]];
    let left: Vec<_> = (0..4)
        .flat_map(|i| {
            bars[i as usize % 2]
                .clone()
                .into_iter()
                .map(move |(start, pitch)| note(i * 96 + start, 12, pitch))
        })
        .collect();
    let player = scoregen_core::ease::Player {
        place: scoregen_core::ease::Place::Bar,
        ..player(1.0)
    };
    let now = scoregen_core::ease::ease(&player, &[], &left, &four_bars(), &[], &[]).1;
    let quick = now.windows(2).filter(|w| w[1].start - w[0].start <= 12);
    assert!(quick.clone().count() > 0);
    assert!(
        quick.into_iter().all(|w| (w[1].pitch - w[0].pitch).abs() <= 12),
        "{now:?}"
    );
}

/// The two chords that the right hand plays at the start of each bar an eighth apart, far from each other, when they
/// are made easier over a note of the left hand.
fn leaps(tune: &[i32], below: i32) -> Vec<[Vec<i32>; 2]> {
    let chords = [(0, 55), (0, 60), (0, 64), (12, 79), (12, 84), (12, 88)];
    let right: Vec<_> = (0..4)
        .flat_map(|i| chords.map(|(start, pitch)| note(i * 96 + start, 12, pitch)))
        .collect();
    let left: Vec<_> = (0..4).map(|i| note(i * 96, 96, below)).collect();
    let tune: Vec<_> = right.iter().filter(|n| tune.contains(&n.pitch)).copied().collect();
    let now = scoregen_core::ease::ease(&player(0.4), &right, &left, &four_bars(), &tune, &[]).0;
    let at = |start| now.iter().filter(|n| n.start == start).map(|n| n.pitch).collect();
    (0..4).map(|i| [at(i * 96), at(i * 96 + 12)]).collect()
}

#[test]
fn a_leap_in_a_hurry_is_made_shorter_each_time_it_is_played() {
    let (near, high) = (vec![67, 72, 76], vec![79, 84, 88]);
    assert_eq!(leaps(&[], 36), vec![[near, high]; 4]);
}

#[test]
fn the_end_of_a_leap_that_has_the_tune_stays() {
    let (low, near) = (vec![55, 60, 64], vec![67, 72, 76]);
    assert_eq!(leaps(&[55, 60, 64], 36), vec![[low.clone(), near]; 4]);
    assert_eq!(leaps(&[55, 60, 64, 79, 84, 88], 36), vec![[low, vec![79, 84, 88]]; 4]);
}

#[test]
fn a_shorter_leap_does_not_go_below_the_left_hand() {
    for [_, high] in leaps(&[55, 60, 64], 70) {
        assert!(high.iter().all(|p| *p > 70), "{high:?}");
    }
}

/// A left hand in a major key that goes far up in each bar, brought nearer under a note of the right hand.
fn nearer(key: i32, lowest: i32) -> Vec<scoregen_core::note::Note> {
    let bar = [(0, 0), (24, 16), (24, 19), (48, 7), (72, 21), (72, 24)];
    let left: Vec<_> = (0..4)
        .flat_map(|i| bar.map(|(start, step)| note(i * 96 + start, 24, key + step)))
        .collect();
    let right: Vec<_> = (0..4).map(|i| note(i * 96, 96, lowest)).collect();
    let player = scoregen_core::ease::Player {
        place: scoregen_core::ease::Place::Bar,
        ..player(1.0)
    };
    scoregen_core::ease::ease(&player, &right, &left, &four_bars(), &[], &[]).1
}

#[test]
fn a_nearer_left_hand_stays_below_the_right_hand() {
    for lowest in [50, 53, 57] {
        let now = nearer(48, lowest);
        assert!(now.iter().all(|n| n.pitch < lowest), "{lowest}: {now:?}");
    }
}

#[test]
fn where_a_low_chord_has_too_many_tones_the_third_stays() {
    let now = nearer(52, 54);
    let chord: Vec<i32> = now.iter().filter(|n| n.start == 24).map(|n| n.pitch).collect();
    assert_eq!(chord, [44]);
}

#[test]
fn the_left_hand_does_not_go_to_another_place_and_back_within_a_bar() {
    let bar = [(0, 36), (24, 53), (36, 57), (48, 36), (72, 43)];
    let left: Vec<_> = (0..4)
        .flat_map(|i| bar.map(|(start, pitch)| note(i * 96 + start, 12, pitch)))
        .collect();
    let chords = [
        (0, 24, 0, vec![0, 4, 7]),
        (24, 48, 5, vec![0, 5, 9]),
        (48, 96, 0, vec![0, 4, 7]),
    ];
    let harmony: Vec<_> = (0..4)
        .flat_map(|i| {
            chords
                .clone()
                .map(|(start, end, bass, chord)| scoregen_core::restyle::Change {
                    start: i * 96 + start,
                    end: i * 96 + end,
                    bass,
                    chord,
                })
        })
        .collect();
    let now = scoregen_core::ease::ease(&player(1.0), &[], &left, &four_bars(), &[], &harmony).1;
    let pitches: Vec<i32> = now.iter().map(|n| n.pitch).collect();
    assert_eq!(pitches, [36, 41, 45, 36, 43].repeat(4));
}
