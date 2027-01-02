//! Protects what a stored song, a piano recording and the levels that a change doesn't mean to touch open with: the same
//! notes as before.
//!
//! Each bar is one character made of the notes that begin in it, which shows where something changed. One change in 62
//! leaves it as it was, so the number before the characters is made of the whole level. After a change that is meant,
//! take the lines that the failed test prints, and only for the songs and levels that it was meant for.

type Song = scoregen_core::session::Song;

const LEVELS: [(&str, usize); 3] = [
    ("original", 0),
    ("a little easier", scoregen_core::restyle::EASED),
    ("easy", scoregen_core::restyle::EASY),
];

const MARKS: &str = "
new, original: 8562a5370ce887a6 Hx6BM3bBXx6BaqSa4x6BM3Sf
new, a little easier: 7466a109e7e04852 2NQRONQQM9lrIllrONQR2NQj
new, easy: c28a48c531a6229e 2wI72wI72wI77wI72wI72wI7
short, original: 5189423ebb9d70ae zGHqJkpRtHidRNTxVtp0RNTzzmtqdNQBzGHL
short, a little easier: 9a774f2fef4f1349 4ki1ORaL27EHjy8Fi5zhjy8PWNx1MRZr4kig
short, easy: 419a018b090a1668 pxUX1BpjN45NPj8FD2DGPj8xLsEXVEwjpxU9
three beats, original: 5b213a48b60bf6e5 akGWtypDkaAzuXF2QbStgkWkR2VFdjMj
three beats, a little easier: 63a0115dd763d663 3Oupt7aMV45lWDF6VDklllPkUSA1mlSF
three beats, easy: 8d3563b1c468e404 sgXlk3T8s4al93o8svXlk3T8s4al93o8
stored, original: 8562a5370ce887a6 Hx6BM3bBXx6BaqSa4x6BM3Sf
stored, a little easier: 7466a109e7e04852 2NQRONQQM9lrIllrONQR2NQj
stored, easy: c28a48c531a6229e 2wI72wI72wI77wI72wI72wI7
stored, older, original: d1cfd109cb5afc60 gNOSqNO5GbaUDSaUqNOSgNOu
stored, older, a little easier: ce6cf519a77913cf 2NQRONQQE808d808ONQR2NQj
stored, older, easy: c28a48c531a6229e 2wI72wI72wI77wI72wI72wI7
not composed, original: d1cfd109cb5afc60 gNOSqNO5GbaUDSaUqNOSgNOu
not composed, a little easier: ce6cf519a77913cf 2NQRONQQE808d808ONQR2NQj
not composed, easy: c28a48c531a6229e 2wI72wI72wI77wI72wI72wI7
piano, original: 3c396e4f3e683649 u6yGvCQF
piano, a little easier: 05625269891218eb 8bh6yCQ6
piano, easy: 05625269891218eb 8bh6yCQ6
";

/// The song in bars of three beats.
fn waltz() -> crate::score::Lead {
    let mut lead = crate::complaints::song();
    lead.downbeats = lead.beats.iter().step_by(3).copied().collect();
    let bar = lead.downbeats[1];
    let chords = lead.chords.iter().cycle().zip(&lead.downbeats);
    lead.chords = chords
        .map(|(chord, &start)| scoregen_core::lead::ChordSpan {
            start,
            end: start + bar,
            ..chord.clone()
        })
        .collect();
    lead
}

fn songs() -> [(&'static str, Song); 7] {
    let made = |lead| crate::judged::converted(lead).expect("a song");
    let (_, quick) = made(crate::complaints::hurried());
    let (lead, long) = made(crate::complaints::repeating_song());
    // Before the hands of Easy were known.
    let stored = Song {
        easy_left: None,
        ..quick.clone()
    };
    // Before the Original was composed.
    let older = Song {
        notes: stored.heard.clone().expect("what the band played"),
        heard: None,
        left: None,
        ..stored.clone()
    };
    let not_composed = Song {
        easy_left: quick.easy_left.clone(),
        ..older.clone()
    };
    [
        ("new", quick),
        (
            "short",
            scoregen_core::build::short_version(&long, &lead).expect("a short version"),
        ),
        ("three beats", made(waltz()).1),
        ("stored", stored),
        ("stored, older", older),
        ("not composed", not_composed),
        ("piano", crate::analysis::piano_recording()),
    ]
}

fn bar(hands: &scoregen_core::arrange::HandPair, bar: scoregen_core::note::Bar) -> [Vec<[i32; 4]>; 2] {
    [&hands.0, &hands.1].map(|hand| {
        let inside = scoregen_core::restyle::in_bar(hand, bar).into_iter();
        inside
            .map(|n| [n.start - bar.start, n.pitch, n.duration, n.velocity])
            .collect()
    })
}

fn digest<'a>(bars: impl IntoIterator<Item = &'a [Vec<[i32; 4]>; 2]>) -> u64 {
    let hands = bars.into_iter().flatten();
    let numbers = hands.flat_map(|hand| hand.iter().flatten().chain(&[-1]));
    numbers.fold(0xcbf2_9ce4_8422_2325, |sum, n| {
        (sum ^ u64::from(n.cast_unsigned())).wrapping_mul(0x0100_0000_01b3)
    })
}

fn mark(bar: &[Vec<[i32; 4]>; 2]) -> char {
    const SIGNS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    char::from(SIGNS[(digest([bar]) % SIGNS.len() as u64) as usize])
}

#[test]
fn every_level_has_the_notes_it_had() {
    let mut before = MARKS.trim().lines();
    let (mut now, mut changed) = (String::new(), String::new());
    for (name, song) in songs() {
        let session = crate::arranged::session(&song);
        for (level, stage) in LEVELS {
            let hands = crate::arranged::version(&session, stage);
            let bars: Vec<_> = song.bars.iter().map(|b| bar(&hands, *b)).collect();
            let marks: String = bars.iter().map(mark).collect();
            let line = format!("{name}, {level}: {:016x} {marks}", digest(&bars));
            let old = before.next().unwrap_or_default();
            if old != line {
                let marks = |line: &str| line.rsplit(' ').next().unwrap_or_default().to_string();
                let (old, new) = (marks(old), marks(&line));
                let same = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).count();
                changed += &format!("{name}, {level}: ");
                changed += &bars.get(same).map_or("one of the bars whose character is the same\n".to_string(), |[right, left]| {
                    format!(
                        "first in bar {} from 1. [beat in 24ths, pitch, length, loudness] now\n  right {right:?}\n  left {left:?}\n",
                        same + 1
                    )
                });
            }
            now += &line;
            now.push('\n');
        }
    }
    assert!(changed.is_empty(), "{changed}\nAll lines now:\n{now}");
}
