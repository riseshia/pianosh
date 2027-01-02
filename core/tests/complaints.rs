//! What listeners and players have complained about, each with a made-up song in which it would happen again.
//!
//! The judge is the same as for real songs. Here it is also tested itself: it has to find each fault that is put into a
//! score on purpose, or its silence would mean nothing.

type Song = scoregen_core::session::Song;

/// Seconds for a beat.
const BEAT: f64 = 0.5;
const BARS: usize = 24;
/// The tune of two bars, as beats and pitches. The second bar leaves two beats and a half to the band.
const LINE: [(f64, f64, i32); 6] = [
    (0.0, 1.0, 67),
    (1.0, 1.5, 69),
    (1.5, 2.0, 71),
    (2.0, 4.0, 72),
    (4.0, 5.0, 71),
    (5.0, 5.5, 67),
];

/// Quiet, loud, quiet, with eight bars each: a singer over C, A minor, F and G, and a bass that plays quarters.
pub fn song() -> crate::score::Lead {
    let beats: Vec<f64> = (0..4 * BARS).map(|i| i as f64 * BEAT).collect();
    let end = beats.len() as f64 * BEAT;
    let bar = 4.0 * BEAT;
    let chords = [([0, 4, 7], 0), ([9, 0, 4], 9), ([5, 9, 0], 5), ([7, 11, 2], 7)];
    let chord = |i: usize| {
        let (tones, bass) = chords[i % 4];
        serde_json::json!({"start": i as f64 * bar, "end": (i + 1) as f64 * bar, "tones": tones, "bass": bass})
    };
    let part = |i: usize| BARS / 3 * i;
    let is_loud = |beat: usize| (part(1)..part(2)).contains(&(beat / 4));
    let vocal: Vec<_> = (0..BARS / 2)
        .flat_map(|i| {
            let at = move |beat: f64| (8.0 * i as f64 + beat) * BEAT;
            LINE.map(|(from, to, pitch)| (at(from), at(to) - 0.02, pitch))
        })
        .collect();
    let heard = |beat: usize, pitch: i32| {
        let onset = beat as f64 * BEAT;
        serde_json::json!({"onset": onset, "offset": onset + 0.9 * BEAT, "pitch": pitch, "velocity": 80})
    };
    let root = |beat: usize| 24 + [12, 9, 5, 7][beat / 4 % 4];
    let every = |first: usize| {
        (first..beats.len())
            .step_by(2)
            .map(|b| b as f64 * BEAT)
            .collect::<Vec<_>>()
    };
    // Read as the app reads it, so that a conversion that needs to hear more finds it here.
    serde_json::from_value(serde_json::json!({
        "vocal": vocal,
        "instrumental": [],
        "chords": (0..BARS).map(chord).collect::<Vec<_>>(),
        "downbeats": beats.iter().step_by(4).collect::<Vec<_>>(),
        "sections": [(0.0, end / 3.0, "verse"), (end / 3.0, end / 1.5, "chorus"), (end / 1.5, end, "verse")],
        "bass_onsets": beats,
        "loudness": (0..beats.len()).map(|b| if is_loud(b) { 0.3 } else { 0.1 }).collect::<Vec<_>>(),
        "voice": vec![0.1; beats.len()],
        "backing": vec![0.05; beats.len()],
        "band": {
            "bass": (0..beats.len()).map(|b| heard(b, root(b))).collect::<Vec<_>>(),
            "kicks": every(0),
            "snares": every(1),
            "others": (0..beats.len()).step_by(2).map(|b| heard(b, 36 + root(b))).collect::<Vec<_>>(),
        },
        "beats": beats,
    }))
    .expect("a song")
}

fn heard(bar: usize, beat: f64, pitch: i32) -> scoregen_core::quantize::PerformedNote {
    let onset = (4.0 * (bar - 1) as f64 + beat) * BEAT;
    scoregen_core::quantize::PerformedNote {
        onset,
        offset: onset + 0.3,
        pitch,
        velocity: 80,
    }
}

fn converted(lead: crate::score::Lead) -> (crate::score::Lead, Song) {
    crate::judged::converted(lead).expect("beats and chords")
}

/// The arrangement that the easier versions are made of.
fn heard_by_the_band(lead: crate::score::Lead) -> (crate::score::Lead, Song) {
    let (lead, mut song) = converted(lead);
    song.notes = song.heard.take().expect("what the band played");
    song.left = None;
    (lead, song)
}

fn judge(lead: crate::score::Lead) -> crate::judged::Judgement {
    let (lead, song) = converted(lead);
    crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default())
}

/// What is known and not corrected yet.
const OPEN: [(&str, &str); 2] = [
    // The made-up song has the same line from its start to its end.
    ("short version", "the same phrase again"),
    ("proposals", "out of reach"),
];

/// One line for each fault of these kinds, or of all kinds.
fn faults(judgement: &crate::judged::Judgement, kinds: &[&str]) -> Vec<String> {
    let wanted = judgement
        .faults
        .iter()
        .filter(|f| kinds.is_empty() || kinds.contains(&&*f.what))
        .filter(|f| !OPEN.contains(&(&f.version, &f.what)));
    let text = |f: &crate::score::Fault| format!("{}: {} in bar {}, {}", f.version, f.what, f.bar, f.detail);
    wanted.map(text).collect()
}

fn assert_none(judgement: &crate::judged::Judgement, kinds: &[&str]) {
    assert_eq!(faults(judgement, kinds), [""; 0]);
}

/// Notes of a version that start between these beats of a bar.
fn between(hands: &scoregen_core::arrange::HandPair, bar: usize, from: f64, to: f64) -> crate::score::Notes {
    let at = |beat: f64| 4.0 * (bar - 1) as f64 + beat;
    let mut notes = [&hands.0[..], &hands.1].concat();
    notes.retain(|n| (at(from) - 0.01..at(to) - 0.01).contains(&crate::score::start(n)));
    notes
}

#[test]
fn a_plain_song_has_no_fault() {
    assert_none(&judge(song()), &[]);
}

const SILENCES: [&str; 5] = [
    "plays into a silence",
    "holds on into a silence",
    "no return after a silence",
    "rings into a silence",
    "plays after the end",
];

#[test]
fn nothing_is_played_where_the_band_is_silent() {
    let mut lead = song();
    let at = |bar: usize, beat: f64| (4.0 * (bar - 1) as f64 + beat) * BEAT;
    // While nobody sings, for two beats and for less than half of one, in a quiet and in a loud passage.
    lead.stops = vec![
        (at(4, 2.0), at(5, 0.0)),
        (at(10, 2.0), at(11, 0.0)),
        (at(14, 2.45), at(14, 2.72)),
    ];
    let (lead, song) = converted(lead);
    let session = crate::arranged::session(&song);
    for (name, stage) in crate::arranged::VERSIONS {
        let hands = crate::arranged::version(&session, stage);
        assert_eq!(between(&hands, 4, 2.0, 4.0), [], "{name}");
        assert_eq!(between(&hands, 10, 2.0, 4.0), [], "{name}");
        assert_eq!(between(&hands, 14, 2.5, 3.0), [], "{name}");
    }
    let judgement = crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default());
    // Patterns have too few notes to mark a silence of half a beat.
    let own = ["original", "a little easier", "easy"];
    let mut found = faults(&judgement, &SILENCES);
    found.retain(|f| own.iter().any(|name| f.starts_with(name)));
    assert_eq!(found, [""; 0]);
}

#[test]
fn nothing_is_played_after_the_recording_has_died_away() {
    let mut lead = song();
    lead.vocal.retain(|n| n.0 < 4.0 * 20.0 * BEAT);
    lead.loudness[4 * 20 + 2..].fill(0.001);
    // The fading end looks like a silence of the band.
    lead.stops = vec![((4.0 * 20.0 + 2.0) * BEAT, 4.0 * 21.0 * BEAT)];
    let (lead, song) = converted(lead);
    let late = song.notes.iter().filter(|n| crate::score::start(n) > 4.0 * 20.0 + 3.0);
    assert_eq!(late.count(), 0);
    let mut judgement = crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default());
    judgement.faults.retain(|f| {
        crate::arranged::VERSIONS[..crate::arranged::FAITHFUL]
            .iter()
            .any(|v| v.0 == f.version)
    });
    assert_none(&judgement, &["plays after the end"]);
}

#[test]
fn no_empty_bars_are_left_at_the_end() {
    let mut lead = song();
    lead.vocal.retain(|n| n.0 < 4.0 * 20.0 * BEAT);
    lead.loudness[4 * 20..].fill(0.001);
    assert_none(&judge(lead), &["empty bars at the end"]);
}

#[test]
fn figures_of_the_band_are_played_where_nobody_sings() {
    let mut lead = song();
    // An introduction, and two chords that answer the singer.
    lead.vocal.retain(|n| n.0 > 4.0 * 4.0 * BEAT);
    for (beat, pitch) in [(0.0, 76), (1.0, 79), (2.0, 84), (3.0, 79)] {
        lead.fills.extend([heard(2, beat, pitch), heard(2, beat, pitch - 5)]);
    }
    for (beat, pitch) in [(2.0, 77), (2.5, 81)] {
        lead.fills.extend([heard(10, beat, pitch), heard(10, beat, pitch - 5)]);
    }
    let (lead, song) = converted(lead);
    let judgement = crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default());
    assert_none(&judgement, &["figure of the band missing", "empty bar"]);
    let session = crate::arranged::session(&song);
    for (name, stage) in &crate::arranged::VERSIONS[..crate::arranged::FAITHFUL] {
        let hands = crate::arranged::version(&session, *stage);
        for (bar, beat, pitch) in [(2, 0.0, 76), (2, 2.0, 84), (10, 2.0, 77), (10, 2.5, 81)] {
            let there = between(&hands, bar, beat, beat + 0.1);
            assert!(there.iter().any(|n| n.pitch == pitch), "{name}: {pitch} in bar {bar}");
        }
    }
}

#[test]
fn a_figure_that_was_heard_once_is_played_each_time_its_line_returns() {
    let mut lead = song();
    let figure = |bar: usize| [(2.0, 77), (2.0, 72), (2.5, 81), (2.5, 77)].map(|(beat, p)| heard(bar, beat, p));
    lead.fills.extend(figure(10));
    lead.fills.extend(&figure(14)[..2]);
    let (_, song) = converted(lead);
    let high = |bar: usize| -> Vec<i32> {
        let notes = between(&(song.notes.clone(), vec![]), bar, 2.0, 3.0);
        notes.iter().map(|n| n.pitch).filter(|p| *p >= 70).collect()
    };
    assert!([77, 81].iter().all(|p| high(10).contains(p)));
    assert_eq!(high(14), high(10));
}

/// The song with other seconds for each of its beats.
fn at_beats(mut lead: crate::score::Lead, beats: Vec<f64>) -> crate::score::Lead {
    let moved = |time: f64| crate::score::time(time / BEAT, &beats);
    for n in lead.vocal.iter_mut().chain(&mut lead.instrumental) {
        (n.0, n.1) = (moved(n.0), moved(n.1));
    }
    for c in &mut lead.chords {
        (c.start, c.end) = (moved(c.start), moved(c.end));
    }
    for s in &mut lead.sections {
        (s.0, s.1) = (moved(s.0), moved(s.1));
    }
    for t in lead.downbeats.iter_mut().chain(&mut lead.bass_onsets) {
        *t = moved(*t);
    }
    lead.beats = beats;
    lead
}

#[test]
fn a_slow_introduction_is_played_slowly() {
    let lengths = (0..4 * BARS).map(|i| if i < 32 { 0.5 } else { 0.33 });
    let beats = lengths.scan(0.0, |at, length| {
        *at += length;
        Some(*at - length)
    });
    let judgement = judge(at_beats(song(), beats.collect()));
    assert_none(&judgement, &["another speed"]);
}

#[test]
fn a_pickup_is_not_written_at_half_its_speed() {
    let mut lead = song();
    // The model counts twice as fast until the first bar is clear.
    let doubled = (0..8).map(|i| 0.5 * BEAT * f64::from(i));
    let later = lead.beats.iter().map(|t| t + 4.0 * BEAT);
    let beats: Vec<_> = doubled.chain(later).collect();
    let move_on = 4.0 * BEAT;
    for n in &mut lead.vocal {
        (n.0, n.1) = (n.0 + move_on, n.1 + move_on);
    }
    for c in &mut lead.chords {
        (c.start, c.end) = (c.start + move_on, c.end + move_on);
    }
    for levels in [&mut lead.loudness, &mut lead.voice, &mut lead.backing] {
        levels.splice(0..0, [levels[0]; 8]);
    }
    lead.downbeats.iter_mut().for_each(|t| *t += move_on);
    lead.bass_onsets.iter_mut().for_each(|t| *t += move_on);
    lead.vocal.insert(0, (3.0 * BEAT, 4.0 * BEAT - 0.02, 67));
    lead.beats = beats;
    let judgement = judge(lead);
    assert_none(&judgement, &["another speed", "sung note lost"]);
}

const LOST: [&str; 3] = ["sung note lost", "note of the tune lost", "tune in another octave"];

#[test]
fn no_sung_note_is_lost() {
    let mut lead = song();
    // Sixteenths, a cry far above the line, a murmur far below it, and a note that overlaps the next.
    let at = |bar: usize, beat: f64| (4.0 * (bar - 1) as f64 + beat) * BEAT;
    let is_free = |n: &(f64, f64, i32)| ![4, 6, 12, 18].contains(&((n.0 / BEAT / 4.0) as usize + 1));
    lead.vocal.retain(is_free);
    for i in 0..12 {
        let beat = f64::from(i) / 4.0;
        lead.vocal
            .push((at(4, beat), at(4, beat + 0.25), [67, 69, 71, 72][i as usize % 4]));
    }
    lead.vocal
        .extend([(at(6, 0.0), at(6, 1.0), 94), (at(6, 1.0), at(6, 2.0), 67)]);
    lead.vocal
        .extend([(at(12, 0.0), at(12, 1.0), 48), (at(12, 1.0), at(12, 2.0), 60)]);
    lead.vocal
        .extend([(at(18, 0.0), at(18, 1.6), 79), (at(18, 1.0), at(18, 2.0), 76)]);
    lead.vocal.sort_by(|a, b| a.0.total_cmp(&b.0));
    let count = lead.vocal.len();
    let (lead, song) = converted(lead);
    assert_eq!(song.tune.as_ref().map(|t| t.notes.len()), Some(count));
    assert_none(
        &crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default()),
        &LOST,
    );
}

/// The pitches of a tune of four bars.
type Phrase = [i32; 9];
const VERSE: [Phrase; 3] = [
    [67, 64, 65, 67, 69, 67, 64, 62, 60],
    [64, 65, 67, 69, 67, 65, 64, 65, 62],
    [64, 65, 67, 71, 72, 71, 69, 67, 67],
];
const CHORUS: [Phrase; 3] = [
    [72, 74, 76, 74, 72, 71, 72, 69, 67],
    [76, 77, 79, 76, 74, 72, 69, 71, 74],
    [79, 76, 77, 74, 76, 72, 74, 71, 72],
];
const BAND: [Phrase; 2] = [
    [84, 83, 79, 81, 79, 76, 77, 76, 74],
    [76, 79, 81, 83, 81, 79, 77, 74, 72],
];

/// Sections of a song by name, with their phrases. The chorus has an upbeat.
fn song_of(parts: &[(&str, &[Phrase])]) -> crate::score::Lead {
    let mut lead = song();
    let mut beat = 0.0;
    let mut sections = vec![];
    (lead.vocal, lead.instrumental) = (vec![], vec![]);
    for (name, phrases) in parts {
        let from = beat;
        for phrase in *phrases {
            const PLACES: [(f64, f64); 9] = [
                (0.0, 1.0),
                (1.0, 2.0),
                (2.0, 3.5),
                (4.0, 5.0),
                (5.0, 6.0),
                (6.0, 7.5),
                (8.0, 10.0),
                (10.0, 12.0),
                (12.0, 14.0),
            ];
            let notes = PLACES
                .iter()
                .zip(phrase)
                .map(|((a, b), p)| ((beat + a) * BEAT, (beat + b) * BEAT - 0.02, *p));
            if BAND.contains(phrase) {
                lead.instrumental.extend(notes);
            } else {
                if *name == "chorus" {
                    for (at, pitch) in [(beat - 1.0, phrase[0] - 3), (beat - 0.5, phrase[0] - 2)] {
                        lead.vocal.push((at * BEAT, (at + 0.5) * BEAT - 0.02, pitch));
                    }
                }
                lead.vocal.extend(notes);
            }
            beat += 16.0;
        }
        sections.push((from * BEAT, beat * BEAT, (*name).to_string()));
    }
    let count = beat as usize;
    lead.beats = (0..count).map(|i| i as f64 * BEAT).collect();
    lead.downbeats = lead.beats.iter().step_by(4).copied().collect();
    lead.bass_onsets.clone_from(&lead.beats);
    let chords = lead.chords[..4].to_vec();
    lead.chords = (0..count / 4)
        .map(|i| {
            let start = i as f64 * 4.0 * BEAT;
            let is_last = i + 1 == count / 4;
            scoregen_core::lead::ChordSpan {
                start,
                end: start + 4.0 * BEAT,
                ..chords[if is_last { 0 } else { i % 4 }].clone()
            }
        })
        .collect();
    for (levels, level) in [
        (&mut lead.loudness, 0.2),
        (&mut lead.voice, 0.1),
        (&mut lead.backing, 0.05),
    ] {
        *levels = vec![level; count];
    }
    lead.band = scoregen_core::lead::Band::default();
    lead.sections = sections;
    lead
}

/// Everything comes twice in a row, the second time with another end.
pub fn repeating_song() -> crate::score::Lead {
    let [a, b, c] = VERSE;
    let [d, e, f] = CHORUS;
    let [i, o] = BAND;
    song_of(&[
        ("intro", &[i, i, i, o]),
        ("verse", &[a, b]),
        ("verse", &[a, c]),
        ("chorus", &[d, e, d, f]),
        ("interlude", &[i, o]),
        ("verse", &[a, b]),
        ("chorus", &[d, e, d, f]),
        ("outro", &[i, o]),
    ])
}

/// The bars of the song that its short version has, each part from its first to its last, from 1.
fn kept_bars(lead: &crate::score::Lead, song: &Song) -> Vec<(usize, usize)> {
    let cut = scoregen_core::build::shortened(song, lead).expect("a short version");
    let passages = cut.passages.iter();
    passages
        .map(|p| ((p.start / 96) as usize + 1, (p.end / 96) as usize))
        .collect()
}

#[test]
fn the_short_version_goes_from_the_verse_to_the_last_chorus_and_the_end() {
    let (lead, song) = converted(repeating_song());
    // The end of the introduction, the second verse, and all from a chorus whose halves differ.
    assert_eq!(kept_bars(&lead, &song), [(13, 16), (25, 32), (65, 88)]);
    let short = crate::short::Short::new(&lead, &song).expect("a short version");
    let found = short.faults();
    let kinds: Vec<_> = found.iter().map(|f| &*f.what).collect();
    // The introduction comes back as the end.
    assert!(kinds.iter().all(|k| *k == "the same phrase again"), "{found:?}");
    assert!(short.repeated() < 0.5);
    // The recording ends the song. Nothing is added to it.
    let end = |song: &scoregen_core::session::Song| -> Vec<_> {
        let last = song.bars[song.bars.len() - 1].start;
        let notes = song.notes.iter().filter(|n| n.start >= last);
        notes
            .map(|n| (n.start - last, n.duration, n.pitch, n.velocity))
            .collect()
    };
    assert!(!end(&song).is_empty());
    assert_eq!(end(&short.song), end(&song));
}

#[test]
fn the_last_chord_is_not_louder_than_what_it_closes() {
    let mut lead = song();
    let last = lead.beats[lead.beats.len() - 1];
    // The singer stops two bars before the band does, which only holds a chord.
    let held = lead.chords[BARS - 1].clone();
    lead.chords[BARS - 2] = scoregen_core::lead::ChordSpan {
        start: held.start - 4.0 * BEAT,
        end: held.start,
        ..held
    };
    lead.vocal.retain(|n| n.0 < last - 8.0 * BEAT);
    lead.backing.clone_from(&lead.voice);
    let (_, song) = converted(lead);
    let loudest = |from: usize, to: usize| {
        let (from, to) = (song.bars[from].start, song.bars[to - 1].start + 96);
        let notes = song.notes.iter().filter(|n| (from..to).contains(&n.start));
        notes
            .filter(|n| n.velocity != 96)
            .map(|n| n.velocity)
            .max()
            .expect("an accompaniment")
    };
    let bars = song.bars.len();
    assert!(loudest(bars - 1, bars) <= loudest(bars - 6, bars - 3));
}

/// The accompaniment of these bars, counted from 0.
fn accompaniment(song: &Song, bars: std::ops::Range<i32>) -> Vec<scoregen_core::note::Note> {
    let own = |n: &&scoregen_core::note::Note| n.velocity != 96 && (bars.start * 96..bars.end * 96).contains(&n.start);
    song.notes.iter().filter(own).copied().collect()
}

/// The band strikes nothing between these times, over one chord.
fn resting(mut lead: crate::score::Lead, from: f64, to: f64) -> crate::score::Lead {
    let rests = |at: f64| from < at && at < to;
    lead.band.bass.retain(|n| !rests(n.onset));
    lead.band.others.retain(|n| !rests(n.onset));
    lead.band.kicks.retain(|t| !rests(*t));
    lead.band.snares.retain(|t| !rests(*t));
    let chord = lead.chords.iter().find(|c| c.end > from).expect("a chord").clone();
    for c in lead.chords.iter_mut().filter(|c| from < c.start && c.start < to) {
        c.tones.clone_from(&chord.tones);
        c.bass = chord.bass;
    }
    lead
}

#[test]
fn a_chord_rings_while_the_band_rests() {
    let bar = 4.0 * BEAT;
    let lead = resting(song(), 9.0 * bar, 12.0 * bar - 0.1);
    let mut unknown = lead.clone();
    unknown.band = scoregen_core::lead::Band::default();
    let (_, song) = converted(lead);
    let struck = accompaniment(&song, 9..12);
    assert!(!struck.is_empty());
    assert!(struck.iter().all(|n| n.start == 9 * 96), "{struck:?}");
    let low = struck.iter().min_by_key(|n| n.pitch).expect("a bass");
    assert_eq!(low.duration, 3 * 96);
    assert!(!accompaniment(&song, 12..13).is_empty());
    // Nobody knows whether it rests.
    let (_, song) = converted(unknown);
    assert!(!accompaniment(&song, 10..12).is_empty());
}

#[test]
fn no_few_strokes_stand_alone_before_the_bar_in_which_the_band_goes_on() {
    let bar = 4.0 * BEAT;
    let (_, song) = converted(resting(song(), 9.0 * bar, 11.6 * bar));
    let heard = Song {
        notes: song.heard.clone().expect("what the band played"),
        ..song.clone()
    };
    let places = |song: &Song, bars| -> Vec<(i32, i32)> {
        let notes = accompaniment(song, bars);
        notes.iter().map(|n| (n.start, n.pitch)).collect()
    };
    assert!(!places(&song, 11..12).is_empty());
    assert_eq!(places(&song, 11..12), places(&heard, 11..12));
    assert_ne!(places(&song, 12..14), places(&heard, 12..14));
}

#[test]
fn the_hands_wait_for_the_band() {
    let mut lead = song();
    let begins = 2.0 * 4.0 * BEAT;
    // Whoever hears no chord yet hears no band.
    lead.chords.retain(|c| c.start >= begins - 0.1);
    let (_, song) = converted(resting(lead, -0.1, begins - 0.1));
    let struck = accompaniment(&song, 0..3);
    assert!(struck.iter().all(|n| n.start >= 2 * 96 - 12), "{struck:?}");
    assert!(!struck.is_empty());
}

#[test]
fn a_last_chord_that_is_broken_slowly_is_struck_once() {
    let bar = 4.0 * BEAT;
    let (last, end) = (22.0 * bar, 24.0 * bar);
    let mut lead = resting(song(), last - 0.1, end);
    lead.vocal.retain(|n| n.0 < last - 0.1);
    for (i, pitch) in [43, 50, 59, 67].into_iter().enumerate() {
        lead.band.others.push(scoregen_core::quantize::PerformedNote {
            onset: last + 0.08 * i as f64,
            offset: end,
            pitch,
            velocity: 70,
        });
    }
    let (_, song) = converted(lead);
    let struck = accompaniment(&song, 22..24);
    let times: std::collections::BTreeSet<_> = struck.iter().map(|n| n.start).collect();
    assert_eq!(times.len(), 1, "{struck:?}");
    assert!(struck.len() >= 3, "{struck:?}");
}

#[test]
fn a_verse_that_is_sung_again_is_played_once_and_a_last_chorus_whole() {
    let [a, _, c] = VERSE;
    let [d, e, f] = CHORUS;
    let [i, o] = BAND;
    let (lead, song) = converted(song_of(&[
        ("intro", &[i]),
        ("verse", &[a, c, a, c, a, c, a, c]),
        ("chorus", &[d, f]),
        ("bridge", &[e, a]),
        ("chorus", &[d, f, d, f]),
        ("outro", &[i, o, e, c]),
    ]));
    assert_eq!(kept_bars(&lead, &song), [(1, 4), (29, 36), (53, 84)]);
}

#[test]
fn an_upbeat_stays_with_what_goes_before_a_repeat_that_is_left_out() {
    let upbeats = |bar: f64| {
        let mut lead = repeating_song();
        let at = |beat: f64| (4.0 * bar + beat) * BEAT;
        lead.vocal
            .extend([(at(3.0), at(3.5) - 0.02, 62), (at(3.5), at(4.0) - 0.02, 63)]);
        lead.vocal.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (lead, song) = converted(lead);
        assert_eq!(kept_bars(&lead, &song), [(13, 16), (25, 32), (65, 88)]);
        let short = crate::short::Short::new(&lead, &song).expect("a short version");
        assert!(short.faults().iter().all(|f| f.what != "cut inside a phrase"));
        let line = short.song.notes.iter().filter(|n| n.velocity == 96);
        line.filter(|n| [62, 63].contains(&n.pitch) && (3 * 96..4 * 96).contains(&n.start))
            .count()
    };
    // Before the first verse and before the second one, which begins as the first one does.
    assert_eq!(upbeats(15.0), 2);
    assert_eq!(upbeats(23.0), 0);
}

#[test]
fn the_tune_runs_on_from_the_verse_into_the_last_chorus() {
    let [a, b, c] = VERSE;
    let [d, e, f] = CHORUS;
    let [i, o] = BAND;
    let plain = song_of(&[
        ("intro", &[i]),
        ("verse", &[a]),
        ("verse", &[b]),
        ("pre-chorus", &[c]),
        ("chorus", &[d, e]),
        ("bridge", &[f, a]),
        ("chorus", &[d, e, d, f]),
        ("outro", &[i, o]),
    ]);
    // The choruses begin after 16 and 32 bars, with eighths or quarters over the bar before.
    let running = |bars: &[(usize, f64, i32)]| {
        let mut lead = plain.clone();
        for &(bar, step, pitch) in bars {
            let line = (4 * bar) as f64 * BEAT;
            lead.vocal
                .retain(|n| !(line - 4.0 * BEAT - 0.01..line - 0.01).contains(&n.0));
            for k in 0..(4.0 / step) as i32 {
                let at = line - 4.0 * BEAT + f64::from(k) * step * BEAT;
                lead.vocal.push((at, at + step * BEAT - 0.02, pitch + k % 3));
            }
        }
        lead.vocal.sort_by(|a, b| a.0.total_cmp(&b.0));
        lead
    };
    for bars in [
        vec![],
        vec![(16, 0.5, 64)],
        vec![(32, 0.5, 64)],
        vec![(16, 0.5, 64), (32, 0.5, 69)],
        vec![(16, 1.0, 64), (32, 0.5, 69)],
    ] {
        let (lead, song) = converted(running(&bars));
        assert_eq!(kept_bars(&lead, &song), [(1, 16), (33, 56)], "{bars:?}");
        let short = crate::short::Short::new(&lead, &song).expect("a short version");
        let found = short.faults();
        assert!(
            found.iter().all(|f| f.what == "the same phrase again"),
            "{bars:?}: {found:?}"
        );
        let line = |song: &Song| -> Vec<_> {
            let bar = song
                .notes
                .iter()
                .filter(|n| n.velocity == 96 && (15 * 96..16 * 96).contains(&n.start));
            bar.map(|n| (n.start, n.pitch)).collect()
        };
        assert_eq!(line(&short.song), line(&song), "{bars:?}");
    }
}

/// The last sung note before a bar, counted from 0, is held for so many beats after the bar line.
fn held_over(lead: &mut crate::score::Lead, bar: usize, beats: f64) {
    let line = (4 * bar) as f64 * BEAT;
    let end = line + beats * BEAT;
    // Without the upbeat.
    let is_free = |n: &(f64, f64, i32)| !(line - BEAT - 0.01..end).contains(&n.0);
    lead.vocal.retain(is_free);
    lead.instrumental.retain(is_free);
    let last = lead.vocal.iter_mut().rfind(|n| n.0 < line).expect("a singer");
    last.1 = end - 0.02;
}

#[test]
fn a_sung_note_that_is_held_over_a_jump_is_kept() {
    let [a, b, _] = VERSE;
    let [d, e, f] = CHORUS;
    let [i, o] = BAND;
    let mut repeated = song_of(&[
        ("intro", &[i]),
        ("verse", &[f, e, a, b, a, b]),
        ("chorus", &[d, e]),
        ("bridge", &[f, a]),
        ("chorus", &[d, e, d, e]),
        ("outro", &[i, o]),
    ]);
    let (lead, song) = converted(repeated.clone());
    assert_eq!(kept_bars(&lead, &song), [(1, 8), (17, 28), (45, 68)]);
    // Where that jump would begin.
    held_over(&mut repeated, 8, 2.0);
    // The last chorus begins before this note ends.
    let mut verse = repeating_song();
    held_over(&mut verse, 32, 10.0);
    for (name, lead) in [("repeat", repeated), ("verse", verse)] {
        let (lead, song) = converted(lead);
        let short = crate::short::Short::new(&lead, &song).expect("a short version");
        let cut: Vec<_> = short
            .faults()
            .into_iter()
            .filter(|f| f.what == "sung note cut")
            .collect();
        assert!(cut.is_empty(), "{name}: {cut:?}");
        let ends_open = short.faults().iter().any(|f| f.what.contains("at the end"));
        assert!(!ends_open, "{name}");
    }
}

#[test]
fn a_last_chord_is_played_though_its_strokes_were_not_heard() {
    let mut lead = repeating_song();
    let bar = 4.0 * BEAT;
    let heard = |beat: usize, pitch: i32| scoregen_core::quantize::PerformedNote {
        onset: beat as f64 * BEAT,
        offset: (beat as f64 + 0.9) * BEAT,
        pitch,
        velocity: 80,
    };
    // The dominant for two bars, and then only the label of the tonic.
    let dominant = lead.chords[3].clone();
    for c in &mut lead.chords[85..87] {
        c.tones.clone_from(&dominant.tones);
        c.bass = dominant.bass;
    }
    lead.instrumental.retain(|n| n.0 < 87.0 * bar - 0.1);
    lead.band.bass = (0..87 * 4).map(|beat| heard(beat, 31)).collect();
    let (lead, song) = converted(lead);
    let short = crate::short::Short::new(&lead, &song).expect("a short version");
    let found = short.faults();
    assert!(found.iter().all(|f| f.what != "ends away from home"), "{found:?}");
    let last = accompaniment(&song, 87..88);
    assert_eq!(last.iter().map(|n| n.pitch % 12).min(), Some(0), "{last:?}");
    assert!(last.iter().all(|n| n.start == 87 * 96), "{last:?}");
}

#[test]
fn a_section_may_be_a_verse_or_a_chorus_by_another_name() {
    let (lead, song) = converted(repeating_song());
    let bars = kept_bars(&lead, &song);
    for (verse, chorus) in [
        ("rap", "chorus"),
        ("verse and pre-chorus", "chorus"),
        ("verse", "pre-chorus and chorus"),
    ] {
        let mut lead = repeating_song();
        for (_, _, name) in &mut lead.sections {
            match &**name {
                "verse" => *name = verse.to_string(),
                "chorus" => *name = chorus.to_string(),
                _ => {}
            }
        }
        let (lead, song) = converted(lead);
        assert_eq!(kept_bars(&lead, &song), bars, "{verse}, {chorus}");
    }
    // What is sung is not cut as an introduction may be.
    for name in ["rap", "post-chorus"] {
        let [a, b, c] = VERSE;
        let [d, e, f] = CHORUS;
        let (lead, song) = converted(song_of(&[
            (name, &[c, f, b, d]),
            ("verse", &[a, b]),
            ("chorus", &[d, e]),
            ("bridge", &[f, a]),
            ("outro", &[c, f, BAND[1]]),
        ]));
        let first = kept_bars(&lead, &song)[0].0;
        assert_eq!(first, if name == "rap" { 1 } else { 17 });
    }
}

/// The song with silent bars after its end.
fn with_silence(mut lead: crate::score::Lead, bars: usize) -> crate::score::Lead {
    let from = lead.beats.len();
    lead.beats.extend((from..from + 4 * bars).map(|i| i as f64 * BEAT));
    lead.downbeats = lead.beats.iter().step_by(4).copied().collect();
    for levels in [&mut lead.loudness, &mut lead.voice, &mut lead.backing] {
        levels.resize(from + 4 * bars, 0.0001);
    }
    lead
}

#[test]
fn a_last_note_rings_on_over_its_bar() {
    let mut lead = with_silence(repeating_song(), 3);
    let end = lead.beats[lead.beats.len() - 4];
    let last = lead.instrumental.last_mut().expect("an outro");
    last.1 = end;
    lead.chords.last_mut().expect("chords").end = end;
    let (lead, song) = converted(lead);
    let short = scoregen_core::build::short_version(&song, &lead).expect("a short version");
    let last = |song: &Song| {
        song.notes
            .iter()
            .filter(|n| n.velocity == 96)
            .max_by_key(|n| n.start)
            .map(|n| n.duration)
    };
    assert!(last(&song) > Some(96), "{:?}", last(&song));
    assert_eq!(last(&short), last(&song));
}

#[test]
fn a_chorus_that_fades_out_in_a_phrase_closes_with_the_one_before() {
    let [a, b, c] = VERSE;
    let [d, e, f] = CHORUS;
    let mut lead = song_of(&[("intro", &[BAND[0]]), ("verse", &[a, b, a, c]), ("chorus", &[d, e, f])]);
    // Three of the four bars of the last phrase.
    let end = 31.0 * 4.0 * BEAT;
    lead.vocal.retain(|n| n.0 < end);
    lead.beats.retain(|t| *t < end);
    lead.downbeats.retain(|t| *t < end);
    lead.chords.retain(|c| c.start < end);
    let last = lead.sections.last_mut().expect("a chorus");
    last.1 = end;
    let (lead, song) = converted(lead);
    // The first chord of the phrase that is left out closes the one before.
    assert_eq!(kept_bars(&lead, &song), [(1, 29)]);
    let short = crate::short::Short::new(&lead, &song).expect("a short version");
    let found = short.faults();
    assert!(found.iter().all(|f| f.what == "the same phrase again"), "{found:?}");
}

#[test]
fn a_section_after_the_last_sound_is_none() {
    let (lead, song) = converted(repeating_song());
    let bars = kept_bars(&lead, &song);
    for name in ["silence", "fade-out"] {
        let mut lead = with_silence(repeating_song(), 4);
        let from = 88.0 * 4.0 * BEAT;
        lead.sections.push((from, from + 16.0 * BEAT, name.to_string()));
        let (lead, longer) = converted(lead);
        let places = |song: &Song| song.sections.iter().map(|s| (s.first, s.stop)).collect::<Vec<_>>();
        assert_eq!(places(&longer), places(&song));
        assert_eq!(kept_bars(&lead, &longer), bars);
    }
}

#[test]
fn a_band_that_plays_on_after_the_singer_keeps_its_strength() {
    let mut lead = repeating_song();
    let after = 72.0 * 4.0 * BEAT;
    lead.instrumental.clear();
    lead.vocal.retain(|n| n.0 < after);
    lead.backing.clone_from(&lead.voice);
    let (_, song) = converted(lead);
    let first = |bar: i32| -> i32 {
        let struck = song.notes.iter().filter(|n| n.start == bar * 96 && n.velocity != 96);
        struck.map(|n| n.velocity).max().expect("a stroke")
    };
    assert!(first(76) > first(70), "{} {}", first(76), first(70));
    assert_eq!(first(87), first(76));
}

#[test]
fn a_song_that_sounds_only_after_its_chorus_has_no_short_version() {
    let (lead, mut song) = converted(repeating_song());
    song.notes.retain(|n| n.start >= 80 * 96);
    assert!(scoregen_core::build::short_version(&song, &lead).is_none());
}

/// The song with these bars, counted from 0, in another key.
fn moved(mut lead: crate::score::Lead, bars: std::ops::Range<usize>, semitones: i32) -> crate::score::Lead {
    let bar = 4.0 * BEAT;
    // With the upbeat.
    let is_moved = |at: f64| (bars.start as f64 * bar - BEAT - 0.1..bars.end as f64 * bar - BEAT - 0.1).contains(&at);
    let tune = lead.vocal.iter_mut().chain(&mut lead.instrumental);
    tune.filter(|n| is_moved(n.0)).for_each(|n| n.2 += semitones);
    for c in lead.chords.iter_mut().filter(|c| is_moved(c.start)) {
        c.tones.iter_mut().for_each(|t| *t = (*t + semitones).rem_euclid(12));
        c.bass = (c.bass + semitones).rem_euclid(12);
    }
    lead
}

#[test]
fn a_last_chorus_is_as_long_as_the_first_one() {
    let [a, b, c] = VERSE;
    let [d, e, f] = CHORUS;
    let [i, o] = BAND;
    let (halves, whole, end): (&[Phrase], &[Phrase], &[Phrase]) = (&[d, e], &[d, e, d, f], &[i, o]);
    // The last chorus begins at bar 44.
    for (last, begins) in [(vec![halves; 6], 77), (vec![whole; 2], 61), (vec![halves; 1], 45)] {
        let before: [(&str, &[Phrase]); 5] = [
            ("intro", &[i]),
            ("verse", &[a, b, c, a]),
            ("chorus", &[d, e]),
            ("chorus", &[d, f]),
            ("bridge", &[f, a]),
        ];
        let mut parts = before.to_vec();
        parts.extend(last.iter().map(|phrases| ("chorus", *phrases)));
        parts.push(("outro", end));
        let (lead, song) = converted(song_of(&parts));
        assert_eq!(kept_bars(&lead, &song), [(1, 20), (begins, song.bars.len())]);
    }
}

#[test]
fn a_chorus_in_another_key_does_not_follow_the_verse() {
    let [a, b, _] = VERSE;
    let [d, e, f] = CHORUS;
    let [i, o] = BAND;
    // The choruses begin at bars 12, 28 and 40.
    let lead = song_of(&[
        ("intro", &[i]),
        ("verse", &[a, b]),
        ("chorus", &[d, e]),
        ("verse", &[a, b]),
        ("chorus", &[d, e]),
        ("bridge", &[f]),
        ("chorus", &[d, f]),
        ("chorus", &[d, e]),
        ("outro", &[o]),
    ]);
    let bars = |lead: crate::score::Lead| {
        let (lead, song) = converted(lead);
        kept_bars(&lead, &song)
    };
    assert_eq!(bars(lead.clone()), [(1, 12), (49, 60)]);
    // Where the song itself rises, it does so in the short version.
    assert_eq!(bars(moved(lead.clone(), 48..60, 2)), [(1, 12), (41, 60)]);
    for semitones in [1, 2, 3, 5, 7, 11] {
        let bars = bars(moved(lead.clone(), 40..60, semitones));
        assert_eq!(bars, [(1, 12), (29, 60)], "{semitones}");
    }
}

#[test]
fn the_first_chorus_closes_a_short_version_if_no_other_fits() {
    // The song goes on for too long after the first chorus.
    let (lead, song) = converted(moved(repeating_song(), 64..88, 3));
    // The interlude begins with a chord to end on.
    assert_eq!(kept_bars(&lead, &song), [(13, 49)]);
    let short = crate::short::Short::new(&lead, &song).expect("a short version");
    let found = short.faults();
    assert!(found.iter().all(|f| f.what == "the same phrase again"), "{found:?}");
    let last = accompaniment(&short.song, 36..37);
    assert!(!last.is_empty());
    assert!(last.iter().all(|n| n.start == 36 * 96 && n.duration == 96), "{last:?}");
}

#[test]
fn a_chord_that_closes_the_first_chorus_is_not_louder_than_it() {
    let mut lead = moved(repeating_song(), 64..88, 3);
    // The chorus dies down, and the band comes back with the interlude.
    lead.backing[46 * 4..48 * 4].fill(0.02);
    lead.backing[48 * 4..56 * 4].fill(0.1);
    let (lead, song) = converted(lead);
    assert_eq!(kept_bars(&lead, &song), [(13, 49)]);
    let short = crate::short::Short::new(&lead, &song).expect("a short version");
    let found = short.faults();
    assert!(found.iter().all(|f| f.what == "the same phrase again"), "{found:?}");
}

#[test]
fn a_song_without_a_chorus_after_a_verse_has_no_short_version() {
    for names in [["verse"; 3], ["chorus", "verse", "verse"], ["", "intro", "chorus"]] {
        let mut lead = song();
        for (section, name) in lead.sections.iter_mut().zip(names) {
            section.2 = name.to_string();
        }
        let (lead, song) = converted(lead);
        assert!(scoregen_core::build::short_version(&song, &lead).is_none());
    }
}

#[test]
fn a_short_version_can_be_made_of_any_sections() {
    // All that the analysis knows.
    let names = "silence,intro,outro,verse,chorus,bridge,pre-chorus,post-chorus,interlude,fade-out,loop,rap,preshot,\
                 irregular,instrumental,intro and verse,pre-chorus and chorus,verse and pre-chorus,solo,theme,\
                 development,variation,pre-outro";
    let mut names: Vec<_> = names.split(',').collect();
    // Without these there would hardly be a short version.
    names.extend(["verse", "chorus"].repeat(6));
    let mut made = 0;
    let whole = repeating_song();
    for seed in 0..400_usize {
        let mut lead = whole.clone();
        // Borders at any second, and also some that are out of order.
        let mut state = seed * 7919 + 13;
        let mut next = |below: usize| {
            state = (state * 1_103_515_245 + 12345) % (1 << 31);
            state / 65536 % below
        };
        let mut at = 0.0;
        lead.sections.clear();
        for _ in 0..next(9) {
            let end = at + next(60) as f64 - 2.0;
            lead.sections.push((at, end, names[next(names.len())].to_string()));
            at = end;
        }
        let (lead, song) = converted(lead);
        if let Some(short) = scoregen_core::build::short_version(&song, &lead) {
            made += 1;
            assert!(short.bars.len() < song.bars.len(), "{seed}");
            assert_eq!(short.sections.last().map(|s| s.stop), Some(short.bars.len()), "{seed}");
        }
    }
    assert!(made > 40, "{made}");
}

#[test]
fn a_tune_in_the_left_hand_is_kept() {
    let (lead, mut song) = converted(song());
    let tune = song.tune.as_mut().expect("a singer");
    let sung: std::collections::BTreeSet<_> = tune.notes.iter().map(|n| (n.start, n.pitch)).collect();
    let own = song.notes.iter_mut().filter(|n| sung.contains(&(n.start, n.pitch)));
    own.chain(&mut tune.notes).for_each(|n| n.pitch -= 24);
    let tune = song.tune.clone().expect("a singer");
    let original = scoregen_core::restyle::full_hands(&song.notes, Some(&tune));
    let is_left = |n: &&scoregen_core::note::Note| tune.notes.iter().any(|t| (t.start, t.pitch) == (n.start, n.pitch));
    assert!(original.1.iter().any(|n| is_left(&n)));
    for (name, stage) in &crate::arranged::VERSIONS[crate::arranged::FAITHFUL..] {
        let (right, left) = &original;
        let hands = scoregen_core::restyle::restyle(
            (right, left),
            &song.bars,
            *stage,
            &tune.notes,
            &tune.notes,
            Some(&[(0, BARS)]),
            &song.harmony,
        );
        let score = crate::score::Score::new(name, &lead, &song, &hands);
        let lost = crate::arranged::lost_tune(&score, &original);
        assert!(lost.is_empty(), "{name}: {} bars", lost.len());
    }
}

#[test]
fn one_stroke_of_an_instrument_is_not_played_twice() {
    // In a bar without a singer, the song model writes a note on two or three sixteenths.
    let starts = |places: &[f64], strokes: &[(f64, i32)], is_sung: bool| -> Vec<i32> {
        let mut lead = song();
        lead.vocal.retain(|n| !(32.0 * BEAT..64.0 * BEAT).contains(&n.0));
        let at = |beat: f64| (40.0 + beat) * BEAT;
        let notes = places.iter().map(|beat| (at(*beat), at(beat + 0.25), 76));
        if is_sung {
            lead.vocal.extend(notes);
            lead.vocal.sort_by(|a, b| a.0.total_cmp(&b.0));
        } else {
            lead.instrumental = notes.collect();
        }
        lead.band.others.extend(strokes.iter().map(|s| heard(11, s.0, s.1)));
        let (lead, song) = converted(lead);
        assert_none(
            &crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default()),
            &LOST,
        );
        let tune = song.notes.iter().filter(|n| n.velocity == 96 && n.pitch == 76);
        let own = tune.filter(|n| (40 * 24..44 * 24).contains(&n.start));
        own.map(|n| n.start - 40 * 24).collect()
    };
    let two = [1.0, 1.25];
    assert_eq!(starts(&two, &[(1.1, 76)], false), [24]);
    // It would be early at the first place.
    assert_eq!(starts(&two, &[(1.2, 76)], false), [30]);
    assert_eq!(starts(&[1.0, 1.25, 1.5], &[(1.24, 76)], false), [30]);
    assert_eq!(starts(&two, &[(1.13, 76)], true), [24, 30]);
    assert_eq!(starts(&two, &[(1.0, 76), (1.25, 76)], false), [24, 30]);
    // The second stroke may be heard in another octave, or neither of them.
    assert_eq!(starts(&two, &[(1.0, 76), (1.25, 64)], false), [24, 30]);
    assert_eq!(starts(&two, &[], false), [24, 30]);
    assert_eq!(starts(&[1.0, 1.25, 1.5], &[(1.0, 76), (1.46, 76)], false), [24, 36]);
    assert_eq!(starts(&[1.0, 1.5], &[(1.0, 76)], false), [24, 36]);
}

/// The band strikes its last chord four bars before the end. One instrument runs up over it with these waits, and rings on.
fn with_free_ending(mut lead: crate::score::Lead, waits: &[f64]) -> (crate::score::Lead, Vec<i32>) {
    let bar = lead.beats.len() / 4 - 3;
    let closes = 4.0 * (bar - 1) as f64 * BEAT;
    lead.instrumental.retain(|n| n.0 < closes);
    lead.vocal.retain(|n| n.1 < closes);
    lead.band.kicks = lead.beats.iter().copied().filter(|t| *t <= closes).collect();
    lead.band.snares.clear();
    lead.band.bass.retain(|n| n.onset < closes);
    lead.band.others.retain(|n| n.onset <= closes);
    lead.band.bass.push(scoregen_core::quantize::PerformedNote {
        offset: closes + 12.0 * BEAT,
        ..heard(bar, 0.0, 36)
    });
    for c in lead.chords.iter_mut().filter(|c| c.start >= closes) {
        (c.tones, c.bass) = (vec![0, 4, 7], 0);
    }
    let scale = [0, 2, 4, 5, 7, 9, 11];
    let mut onset = closes + 1.5;
    let mut run = vec![];
    for (i, wait) in waits.iter().chain([&1.5]).enumerate() {
        let pitch = 60 + 12 * (i / 7) as i32 + scale[i % 7];
        run.push(pitch);
        lead.band.others.push(scoregen_core::quantize::PerformedNote {
            onset,
            offset: onset + 0.8 * wait,
            pitch,
            velocity: 80,
        });
        // The song model misses the beginning, and writes others twice.
        if i >= 4 {
            let at = (onset / BEAT * 4.0).round() / 4.0 * BEAT;
            lead.instrumental.push((at, at + BEAT / 4.0, pitch));
            lead.instrumental.push((at + BEAT / 4.0, at + BEAT / 2.0, pitch));
        }
        onset += wait;
    }
    // A last chord is never struck quite together. What the transcription leaves behind later is none.
    for (beat, pitch) in [(0.05, 62), (4.1, 101), (5.2, 50), (6.3, 101), (7.0, 62)] {
        lead.band.others.push(scoregen_core::quantize::PerformedNote {
            offset: closes + beat * BEAT + 0.05,
            ..heard(bar, beat, pitch)
        });
    }
    (lead, run)
}

#[test]
fn a_run_over_the_last_chord_broadens_and_the_band_does_not_go_on() {
    let waits = [
        0.16, 0.15, 0.15, 0.14, 0.15, 0.16, 0.15, 0.17, 0.19, 0.21, 0.24, 0.28, 0.35, 0.6,
    ];
    let (lead, run) = with_free_ending(repeating_song(), &waits);
    let (_, song) = converted(lead);
    let closes = 84 * 96;
    let versions = [&song.notes].into_iter().chain(song.easier.iter().flatten());
    for notes in versions {
        let after: Vec<_> = notes.iter().filter(|n| n.start > closes).collect();
        let pitches: Vec<i32> = after.iter().map(|n| n.pitch).collect();
        assert_eq!(pitches, run);
        assert!(after.windows(2).all(|w| w[1].start - w[0].start == 6));
        // The run comes to rest on a bar, and the chord rings until the end.
        assert_eq!(after[after.len() - 1].start % 96, 0);
        let end = after[after.len() - 1].start + after[after.len() - 1].duration;
        let held = notes.iter().filter(|n| n.start == closes && n.pitch < 58);
        assert!(held.clone().count() > 0 && held.clone().all(|n| n.start + n.duration >= end));
    }
    let session = crate::arranged::session(&song);
    for (name, stage) in crate::arranged::VERSIONS {
        let hands = crate::arranged::version(&session, stage);
        let later = hands.1.iter().filter(|n| n.start > closes).count();
        assert_eq!(later, 0, "the left hand of {name}");
        let played = hands.0.iter().filter(|n| n.start > closes).count();
        assert_eq!(played, run.len(), "{name}");
    }
    // It takes as long as in the recording, and gets slower and slower.
    let clock = scoregen_core::sound::Clock::new(&song.slowing, song.seconds_per_beat, song.swing);
    let times: Vec<f64> = song
        .notes
        .iter()
        .filter(|n| n.start > closes)
        .map(|n| clock.seconds_at(n.start))
        .collect();
    assert!((times[times.len() - 1] - times[0] - waits.iter().sum::<f64>()).abs() < 0.05);
    assert!(times.windows(3).all(|w| w[2] - w[1] > w[1] - w[0] - 0.02));
    assert!(times[times.len() - 1] - times[times.len() - 2] > 0.3);
}

#[test]
fn a_short_version_closes_with_the_last_chord_and_without_the_run_over_it() {
    let waits = [
        0.16, 0.15, 0.15, 0.14, 0.15, 0.16, 0.15, 0.17, 0.19, 0.21, 0.24, 0.28, 0.35, 0.6,
    ];
    let (mut lead, _) = with_free_ending(repeating_song(), &waits);
    // The tune comes to its last note with the last chord.
    let closes = 84.0 * 4.0 * BEAT;
    lead.instrumental.push((closes, closes + 2.0 * BEAT, 72));
    let (lead, full) = converted(lead);
    let short = scoregen_core::build::short_version(&full, &lead).expect("a short version");
    let last = short.bars[short.bars.len() - 1];
    let end = last.start + 96;
    for notes in [&short.notes].into_iter().chain(short.easier.iter().flatten()) {
        let chord: Vec<_> = notes.iter().filter(|n| n.start >= last.start).collect();
        assert!(
            chord
                .iter()
                .all(|n| n.start == last.start && n.start + n.duration == end)
        );
        assert!(chord.iter().any(|n| n.pitch < 58));
        assert!(chord.iter().any(|n| (n.pitch, n.velocity) == (72, 96)));
    }
    // The hands of its easy version are known as well.
    let places = short.easy_left.as_ref().expect("the left hand of Easy");
    let easy = &short.easier.as_ref().expect("easier versions")[1];
    let left = easy.iter().filter(|n| places.contains(&(n.start, n.pitch)));
    assert!(left.clone().count() == places.len() && left.clone().all(|n| n.velocity < 96));
    assert!(places.len() > short.bars.len() && places.len() < easy.len());
    // What goes before is that of the song.
    let from = 83 * 96;
    let before = |song: &Song, from: i32| -> Vec<_> {
        let own = song.notes.iter().filter(|n| (from..from + 96).contains(&n.start));
        own.map(|n| (n.start - from, n.duration, n.pitch, n.velocity)).collect()
    };
    assert_eq!(before(&short, last.start - 96), before(&full, from));
    assert_eq!(short.slowing, []);
    let found = crate::short::Short::new(&lead, &full)
        .expect("a short version")
        .faults();
    assert!(found.iter().all(|f| f.what == "the same phrase again"), "{found:?}");
}

#[test]
fn a_tune_that_goes_on_in_time_keeps_its_rhythm_over_the_last_chord() {
    let (mut lead, _) = with_free_ending(song(), &[0.25; 11]);
    let run = lead.instrumental.clone();
    lead.instrumental = run.into_iter().step_by(2).map(|n| (n.0, n.0 + 0.25, n.2)).collect();
    let (_, song) = converted(lead);
    assert_eq!(song.slowing, []);
    let low = |n: &&scoregen_core::note::Note| n.start > 80 * 24 && n.pitch < 58;
    assert_eq!(song.notes.iter().filter(low).count(), 0);
    let tune = song.notes.iter().filter(|n| n.start > 80 * 24 && n.velocity == 96);
    assert_eq!(tune.count(), 8);
}

#[test]
fn a_low_stroke_under_the_run_is_played_in_a_slow_song_too() {
    const SLOWER: f64 = 1.5;
    let waits = [
        0.16, 0.15, 0.15, 0.14, 0.15, 0.16, 0.15, 0.17, 0.19, 0.21, 0.24, 0.28, 0.35, 0.6,
    ];
    let (mut lead, _) = with_free_ending(song(), &waits);
    for time in [&mut lead.beats, &mut lead.downbeats, &mut lead.band.kicks] {
        time.iter_mut().for_each(|t| *t *= SLOWER);
    }
    for n in &mut lead.instrumental {
        (n.0, n.1) = (n.0 * SLOWER, n.1 * SLOWER);
    }
    for n in &mut lead.vocal {
        (n.0, n.1) = (n.0 * SLOWER, n.1 * SLOWER);
    }
    for s in &mut lead.sections {
        (s.0, s.1) = (s.0 * SLOWER, s.1 * SLOWER);
    }
    for c in &mut lead.chords {
        (c.start, c.end) = (c.start * SLOWER, c.end * SLOWER);
    }
    for n in lead.band.others.iter_mut().chain(&mut lead.band.bass) {
        (n.onset, n.offset) = (n.onset * SLOWER, n.offset * SLOWER);
    }
    // Shorter than an eighth, and not heard as the bass.
    let onset = 86.0 * BEAT * SLOWER;
    for (pitch, length) in [(48, 0.35), (36, 0.2)] {
        lead.band.others.push(scoregen_core::quantize::PerformedNote {
            onset,
            offset: onset + length,
            pitch,
            velocity: 80,
        });
    }
    let (_, song) = converted(lead);
    for notes in [&song.notes].into_iter().chain(song.easier.iter().flatten()) {
        assert!(notes.iter().any(|n| n.start == 86 * 24 && n.pitch < 58));
    }
}

#[test]
fn chords_after_the_last_bass_are_still_the_band() {
    let (mut lead, _) = with_free_ending(song(), &[0.16; 14]);
    for beat in [2.0, 4.0, 6.0, 8.0, 10.0] {
        let chord = [48, 55, 64].map(|pitch| scoregen_core::quantize::PerformedNote {
            offset: (80.0 + beat + 1.8) * BEAT,
            ..heard(21, beat, pitch)
        });
        lead.band.others.extend(chord);
    }
    let (_, song) = converted(lead);
    assert_eq!(song.slowing, []);
    let low = |n: &&scoregen_core::note::Note| n.start > 80 * 24 && n.pitch < 58;
    assert!(song.notes.iter().filter(low).count() >= 4);
}

#[test]
fn no_tone_of_the_old_chord_is_held_into_the_next_under_a_sung_note() {
    let mut lead = song();
    let sung = (1..BARS).flat_map(|i| {
        let bar = 4.0 * i as f64;
        [(bar - 0.5, bar + 1.5, 76), (bar + 1.5, bar + 3.0, 72)]
    });
    lead.vocal = sung.map(|(a, b, p)| (a * BEAT, b * BEAT - 0.02, p)).collect();
    // Nothing that the band plays above the bass takes the place of what is held.
    lead.band.others.clear();
    let tones = lead.chords.iter().map(|c| c.tones.clone()).collect::<Vec<_>>();
    let (_, song) = converted(lead);
    let session = crate::arranged::session(&song);
    for (name, stage) in crate::arranged::VERSIONS {
        let (right, left) = crate::arranged::version(&session, stage);
        let mut goes_on = 0;
        for n in right
            .iter()
            .chain(&left)
            .filter(|n| (n.start + 12) % 96 == 0 && n.duration > 12)
        {
            if n.velocity == 96 {
                assert!(n.duration >= 36, "{name}: {n:?}");
                continue;
            }
            // The tune an octave lower is held like the tune.
            if n.pitch == 64 {
                continue;
            }
            goes_on += 1;
            let next = &tones[(n.start as usize + 12) / 96];
            assert!(next.contains(&n.pitch.rem_euclid(12)), "{name}: {n:?} over {next:?}");
        }
        assert!(goes_on > 0 || stage != 0);
    }
}

/// The highest note of a bar without a new note of the tune is held from half a beat before it, for three beats and a
/// half. What the right hand strikes under it, by version.
fn under_a_held_note(pitch: i32) -> Vec<(&'static str, usize, Vec<i32>)> {
    let mut lead = song();
    let sung = (0..BARS / 2).flat_map(|i| {
        let bar = 8.0 * i as f64;
        [(bar, bar + 2.0, 72), (bar + 3.5, bar + 7.0, pitch)]
    });
    lead.vocal = sung.map(|(a, b, p)| (a * BEAT, b * BEAT - 0.02, p)).collect();
    lead.band.others.clear();
    let (_, song) = heard_by_the_band(lead);
    let session = crate::arranged::session(&song);
    let mut found = vec![];
    for (name, stage) in &crate::arranged::VERSIONS[..crate::arranged::FAITHFUL] {
        let (right, _) = crate::arranged::version(&session, *stage);
        for bar in (1..BARS).step_by(2) {
            let start = 96 * bar as i32;
            let struck = right.iter().filter(|n| (start..start + 72).contains(&n.start));
            found.push((*name, bar, struck.map(|n| n.pitch).collect()));
            for n in right.iter().filter(|n| n.start == start - 12) {
                let length = if n.pitch == pitch { 84 } else { 12 };
                assert!(n.duration == length || pitch < 80, "{name}: {n:?}");
            }
        }
    }
    found
}

#[test]
fn a_chord_under_a_held_note_is_in_reach_of_it() {
    let tones = [[0, 4, 7], [9, 0, 4], [5, 9, 0], [7, 11, 2]];
    for (name, bar, struck) in under_a_held_note(81) {
        assert!(!struck.is_empty() || name.contains("easy"), "{name}: bar {bar}");
        let is_fit = |p: &i32| (72..=78).contains(p) && tones[bar % 4].contains(&(p % 12));
        assert!(struck.iter().all(is_fit), "{name}: bar {bar} has {struck:?}");
    }
}

#[test]
fn a_chord_an_octave_below_a_held_note_stays_there() {
    for (name, bar, struck) in under_a_held_note(74) {
        assert!(
            struck.iter().any(|p| *p < 65) || name.contains("easy"),
            "{name}: bar {bar} has {struck:?}"
        );
    }
}

#[test]
fn a_note_that_was_written_too_early_does_not_play_into_a_silence() {
    let mut lead = song();
    lead.vocal.retain(|n| !(32.0 * BEAT..64.0 * BEAT).contains(&n.0));
    let at = |beat: f64| (40.0 + beat) * BEAT;
    lead.instrumental = [(1.75, 2.0), (2.0, 3.5)]
        .map(|(from, to)| (at(from), at(to), 76))
        .to_vec();
    lead.stops.push((at(1.0), at(2.0)));
    lead.band.others.retain(|n| !(at(1.0)..at(2.0)).contains(&n.onset));
    lead.band.others.push(heard(11, 2.02, 76));
    assert_none(&judge(lead), &["plays into a silence"]);
}

#[test]
fn a_tune_of_the_instruments_is_kept_between_the_singers_lines() {
    let mut lead = song();
    lead.vocal.retain(|n| !(32.0 * BEAT..64.0 * BEAT).contains(&n.0));
    lead.instrumental = song()
        .vocal
        .into_iter()
        .filter(|n| (36.0 * BEAT..60.0 * BEAT).contains(&n.0))
        .collect();
    assert!(!lead.instrumental.is_empty());
    // Leaps that an easier version would like to make smaller.
    let mut leaps = at_beats(lead.clone(), (0..4 * BARS).map(|i| i as f64 * 0.3).collect());
    leaps.instrumental = (72..120)
        .map(|i| {
            let start = f64::from(i) * 0.15;
            (start, start + 0.14, if i % 2 == 0 { 67 } else { 84 })
        })
        .collect();
    for lead in [lead, leaps] {
        assert_none(&judge(lead), &LOST);
    }
}

#[test]
fn without_the_singer_nothing_of_the_tune_is_left() {
    let mut lead = song();
    lead.vocal.clear();
    let (_, song) = converted(lead);
    assert!(song.tune.is_none());
    // Only the tune is this loud.
    assert!(song.notes.iter().all(|n| n.velocity < 96));
}

#[test]
fn the_accompaniment_does_not_cover_the_singer() {
    let mut lead = song();
    lead.voice.fill(0.2);
    lead.backing.fill(0.045);
    assert_none(&judge(lead), &["singer covered"]);
}

/// A loud passage with chords in every eighth, which is hard to play.
pub fn hurried() -> crate::score::Lead {
    let beats = (0..4 * BARS).map(|i| i as f64 * 0.3).collect();
    let mut lead = at_beats(song(), beats);
    lead.bass_onsets = (0..8 * BARS).map(|i| i as f64 * 0.15).collect();
    lead
}

#[test]
fn an_easier_version_is_easier_and_keeps_the_rhythm() {
    for lead in [song(), hurried()] {
        assert_none(
            &judge(lead),
            &[
                "not easier",
                "left hand without the pulse",
                "left hand has only chords left",
                "changed unlike the same bar",
            ],
        );
    }
    let judgement = judge(hurried());
    let effort = |name: &str| judgement.numbers[&format!("effort of {name}")];
    assert!(effort("original") > 0.62, "there is nothing to make easier");
}

#[test]
fn a_hard_figure_gets_easier_in_the_same_way_each_time() {
    let note = |start: i32, duration: i32, pitch: i32| scoregen_core::note::Note {
        start,
        duration,
        pitch,
        velocity: 70,
        onset: 0.0,
    };
    let bars: Vec<_> = (0..8)
        .map(|i| scoregen_core::note::Bar {
            start: 96 * i,
            beats: 4,
        })
        .collect();
    let right: Vec<_> = (0..8).map(|i| note(96 * i, 96, 72)).collect();
    let mut easier = 0;
    // Octaves, chords and both in turn, in eighths over four roots, twice.
    for (even, odd) in [
        (&[0, 12][..], &[0, 12][..]),
        (&[0, 7, 12], &[0, 7, 12]),
        (&[0, 12], &[7, 12, 16]),
    ] {
        let left: Vec<_> = (0..64)
            .flat_map(|i| {
                let root = [36, 33, 41, 43][i as usize / 8 % 4];
                let tones = if i % 2 == 0 { even } else { odd };
                tones.iter().map(move |t| note(12 * i, 12, root + t))
            })
            .collect();
        for seconds_per_beat in [0.3, 0.4] {
            let player = scoregen_core::ease::Player {
                size: scoregen_core::hand::Size { span: 20.0 },
                seconds_per_beat,
                aim: 0.6,
                place: scoregen_core::ease::Place::Chord,
            };
            let (_, eased) = scoregen_core::ease::ease(&player, &right, &left, &bars, &right, &[]);
            let rhythm = |bar: &scoregen_core::note::Bar| -> Vec<_> {
                let own = scoregen_core::note::group_by_start(&scoregen_core::restyle::in_bar(&eased, *bar));
                own.iter()
                    .map(|(start, notes)| (start - bar.start, notes.len()))
                    .collect()
            };
            let first = rhythm(&bars[0]);
            easier += usize::from(eased.len() < left.len());
            assert!(bars.iter().all(|bar| rhythm(bar) == first));
        }
    }
    assert!(easier > 0, "nothing got easier");
}

const UNPLAYABLE: [&str; 6] = [
    "both hands on one key",
    "hands cross",
    "out of reach",
    "too many notes for a hand",
    "leap too fast",
    "struck again too fast",
];

#[test]
fn two_hands_can_play_all_versions() {
    let mut wide = song();
    // Figures of the band with notes far apart.
    for (beat, pitch) in [(2.0, 88), (2.5, 91)] {
        wide.fills
            .extend([0, 7, 14, 24].map(|down| heard(10, beat, pitch - down)));
    }
    let mut low = song();
    low.vocal.iter_mut().for_each(|n| n.2 -= 24);
    for lead in [song(), hurried(), wide, low] {
        assert_none(&judge(lead), &UNPLAYABLE);
    }
}

#[test]
fn the_left_hand_does_not_do_more_than_a_pianist_would() {
    /// In a second. Of 879 arrangements by professionals, few have more.
    const MOST: f64 = 6.0;
    let mut lead = hurried();
    // A bass in sixteenths.
    lead.bass_onsets = (0..16 * BARS).map(|i| i as f64 * 0.075).collect();
    let (lead, song) = converted(lead);
    let hands = crate::arranged::version(&crate::arranged::session(&song), 0);
    let bustle = crate::score::Score::new("original", &lead, &song, &hands).bustle();
    assert!(bustle.iter().all(|b| *b <= MOST), "{bustle:?}");
    // Loud passages are busier than quiet ones, also in a fast song.
    assert!(bustle[1] > bustle[0] && bustle[1] > bustle[2], "{bustle:?}");
}

#[test]
fn chords_that_change_within_a_bar_are_followed() {
    let mut lead = song();
    for i in (1..BARS).step_by(2) {
        let middle = (4 * i + 2) as f64 * BEAT;
        let chord = lead
            .chords
            .iter()
            .position(|c| (c.start - 4.0 * i as f64 * BEAT).abs() < 0.01);
        let mut second = lead.chords[chord.unwrap()].clone();
        lead.chords[chord.unwrap()].end = middle;
        (second.start, second.tones, second.bass) = (middle, vec![7, 11, 2], 7);
        lead.chords.push(second);
        lead.chords.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    let (lead, song) = converted(lead);
    let judgement = crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default());
    assert_none(&judgement, &["tones that the song does not have"]);
    let session = crate::arranged::session(&song);
    for (name, stage) in crate::arranged::VERSIONS {
        let hands = crate::arranged::version(&session, stage);
        // From A minor to G. The others stay in G.
        for bar in (2..=BARS).step_by(4) {
            let lowest = between(&hands, bar, 2.0, 2.1).iter().map(|n| n.pitch).min();
            assert_eq!(lowest.map(|p| p % 12), Some(7), "{name} in bar {bar}");
        }
    }
}

#[test]
fn a_figure_has_the_chords_of_the_recording_and_not_those_of_the_tune() {
    let mut lead = song();
    // Over the first of four chords, the tune goes to a note beside it and stays there.
    for bar in (1..=BARS).step_by(4) {
        let at = |beat: f64| (4.0 * (bar - 1) as f64 + beat) * BEAT;
        lead.vocal.retain(|n| !(at(0.0)..at(4.0)).contains(&n.0));
        lead.vocal
            .extend([(0.0, 1.0, 67), (1.0, 4.0, 71)].map(|(a, b, p)| (at(a), at(b) - 0.02, p)));
    }
    lead.vocal.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_none(&judge(lead), &["tones that the song does not have"]);
}

#[test]
fn a_chord_on_the_last_beat_does_not_ring_into_the_one_before() {
    let mut lead = song();
    let last = |bar: usize| (4 * bar + 3) as f64 * BEAT;
    let mut pushed = vec![];
    for chord in &mut lead.chords {
        let bar = (chord.start / (4.0 * BEAT)).round() as usize;
        let mut second = chord.clone();
        chord.end = last(bar);
        (second.start, second.tones, second.bass) = (last(bar), vec![4, 7, 11], 4);
        pushed.push(second);
    }
    lead.chords.extend(pushed);
    lead.chords.sort_by(|a, b| a.start.total_cmp(&b.start));
    let (lead, song) = converted(lead);
    let short = scoregen_core::build::short_version(&song, &lead).expect("a short version");
    for song in [song, short] {
        let excerpt = crate::arranged::session(&song).excerpt(1, 4, None);
        let expected: Vec<i32> = (0..4).flat_map(|bar| [96 * bar, 96 * bar + 72]).collect();
        assert_eq!(excerpt.pedal, expected, "{}", song.name);
    }
}

#[test]
fn neighbours_in_the_tune_do_not_blur_into_each_other() {
    assert_none(&judge(song()), &["tune blurred by the pedal"]);
}

#[test]
fn written_bars_are_full() {
    let mut lead = song();
    lead.stops = vec![(14.0 * BEAT, 16.0 * BEAT)];
    lead.fills
        .extend([heard(10, 2.0, 77), heard(10, 2.0, 72), heard(10, 2.75, 81)]);
    assert_none(&judge(lead), &["bar of the wrong length"]);
}

#[test]
fn sections_with_the_same_melody_change_together_whatever_they_are_called() {
    let mut lead = song();
    lead.sections[2].2 = "outro".to_string();
    // What makes the sections differ is only how loud they are.
    let (_, song) = converted(lead);
    let mut session = crate::arranged::session(&song);
    assert_eq!(session.state().sections[0].same, [1, 2]);
    let before = session.hands(None);
    session.set_stage(scoregen_core::restyle::EASY, Some(0), true);
    let stages: Vec<_> = session.state().sections.iter().map(|s| s.stage).collect();
    assert_eq!(stages, [scoregen_core::restyle::EASY; 3]);
    assert_ne!(session.hands(None), before);
}

#[test]
fn only_the_chosen_bars_are_played() {
    let (_, song) = converted(song());
    let excerpt = crate::arranged::session(&song).excerpt(9, 1, None);
    let all = between(&(song.notes.clone(), vec![]), 10, 0.0, 4.0);
    assert_eq!(excerpt.bars.len(), 1);
    assert_eq!(excerpt.right.len() + excerpt.left.len(), all.len());
}

mod the_judge {
    //! Each fault is put into a healthy score.

    fn note(bar: usize, beat: f64, beats: f64, pitch: i32) -> scoregen_core::note::Note {
        scoregen_core::note::Note {
            start: ((4.0 * (bar - 1) as f64 + beat) * crate::score::TICKS) as i32,
            duration: (beats * crate::score::TICKS) as i32,
            pitch,
            velocity: 60,
            onset: 0.0,
        }
    }

    /// The faults of a song after its analysis or its notes were changed behind the back of the other.
    fn found(change: impl FnOnce(&mut crate::score::Lead, &mut super::Song)) -> Vec<String> {
        let (mut lead, mut song) = super::converted(super::song());
        change(&mut lead, &mut song);
        super::faults(
            &crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default()),
            &[],
        )
    }

    fn assert_finds(found: &[String], start: &str) {
        assert!(found.iter().any(|f| f.starts_with(start)), "no {start:?} in {found:#?}");
    }

    #[test]
    fn finds_what_is_wrong_with_the_original() {
        let silence = |lead: &mut crate::score::Lead| lead.stops.push((14.0 * super::BEAT, 16.0 * super::BEAT));
        assert_finds(
            &found(|lead, _| silence(lead)),
            "original: plays into a silence in bar 4",
        );
        let held = found(|lead, song| {
            silence(lead);
            song.notes.retain(|n| !(14 * 24..16 * 24).contains(&n.start));
            song.notes.push(note(4, 1.0, 3.0, 41));
        });
        assert_finds(&held, "original: holds on into a silence in bar 4");
        let gone = found(|lead, song| {
            silence(lead);
            song.notes.retain(|n| !(14 * 24..17 * 24).contains(&n.start));
        });
        assert_finds(&gone, "original: no return after a silence in bar 4");
        let late = found(|lead, _| lead.loudness[80..].fill(0.0));
        assert_finds(&late, "original: plays after the end in bar 21");
        let figure = found(|lead, _| {
            for beat in [2.0, 2.5, 3.0] {
                lead.fills
                    .extend([super::heard(10, beat, 85), super::heard(10, beat, 80)]);
            }
        });
        assert_finds(&figure, "original: figure of the band missing in bar 10");
        let empty = found(|_, song| song.notes.retain(|n| !(5 * 96 - 48..6 * 96).contains(&n.start)));
        assert_finds(&empty, "original: empty bar in bar 6");
        let hopping = |wide: i32| {
            found(|_, song| {
                song.notes.retain(|n| n.velocity == 96);
                let left: Vec<_> = (0..23 * 8)
                    .map(|i| note(1, f64::from(i) / 2.0, 0.5, 36 + i % 2 * wide))
                    .collect();
                song.left = Some(left.iter().map(scoregen_core::note::place).collect());
                song.notes.extend(left);
            })
        };
        assert_finds(&hopping(14), "original: jumps more than a pianist");
        assert!(!hopping(12).iter().any(|f| f.contains("jumps more")));
        let end = found(|_, song| song.notes.retain(|n| n.start < 22 * 96));
        assert_finds(&end, "original: empty bars at the end in bar 23");
        let covered = found(|_, song| {
            let quiet = song.notes.iter_mut().filter(|n| n.velocity < 96);
            quiet.for_each(|n| n.velocity = 90);
        });
        assert_finds(&covered, "original: singer covered");
        let lost = found(|_, song| song.notes.retain(|n| n.start != 9 * 24 + 192 || n.velocity < 96));
        assert_finds(&lost, "original: sung note lost in bar 5");
        let octave = found(|_, song| {
            let tune = song.notes.iter_mut().filter(|n| n.start == 4 * 96 && n.velocity == 96);
            tune.for_each(|n| n.pitch += 12);
        });
        assert_finds(&octave, "original: tune in another octave in bar 5");
        // The analysis has a note of an instrument twice, and the score once.
        let joined = |strokes: &[f64]| {
            found(|lead, song| {
                lead.vocal
                    .retain(|n| !(32.0 * super::BEAT..40.0 * super::BEAT).contains(&n.0));
                let twice = [38.0, 38.25].map(|at| (at * super::BEAT, (at + 0.25) * super::BEAT, 76));
                lead.instrumental.extend(twice);
                let heard = strokes.iter().map(|beat| super::heard(10, *beat, 76));
                lead.band.others.extend(heard);
                song.notes.push(note(10, 2.0, 0.5, 76));
            })
        };
        let lost = "original: tune in another octave in bar 10";
        assert_finds(&joined(&[2.0, 2.25]), lost);
        assert_finds(&joined(&[]), lost);
        assert!(joined(&[2.13]).iter().all(|f| !f.starts_with(lost)));
        let fast = found(|_, song| song.paces.push((8 * 96, 1.5)));
        assert_finds(&fast, "original: another speed in bar 9");
    }

    #[test]
    fn finds_what_is_wrong_with_an_ending_in_free_time() {
        let waits = [
            0.16, 0.15, 0.15, 0.14, 0.15, 0.16, 0.15, 0.17, 0.19, 0.21, 0.24, 0.28, 0.35, 0.6,
        ];
        let found = |change: &dyn Fn(&mut super::Song)| {
            let (lead, _) = super::with_free_ending(super::song(), &waits);
            let (lead, mut song) = super::converted(lead);
            change(&mut song);
            let kinds = [&super::LOST[..], &["another speed"]].concat();
            let judgement = crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default());
            super::faults(&judgement, &kinds)
        };
        assert_eq!(found(&|_| ()), [""; 0]);
        let hurried = found(&|song| song.slowing.iter_mut().for_each(|s| s.1 *= 2.0));
        assert_finds(&hurried, "original: another speed in bar 22");
        let run = |n: &scoregen_core::note::Note| n.start > 80 * 24;
        let gap = found(&|song| song.notes.retain(|n| !run(n) || n.pitch != 77));
        assert_finds(&gap, "original: note of the tune lost in bar 22");
        // Nobody has played these.
        let invented = found(&|song| song.notes.iter_mut().filter(|n| run(n)).for_each(|n| n.pitch += 1));
        assert_finds(&invented, "original: note of the tune lost");
        assert_finds(&invented, "original: another speed");
    }

    #[test]
    fn finds_what_is_wrong_with_an_easier_version() {
        let (lead, song) = super::heard_by_the_band(super::song());
        let session = crate::arranged::session(&song);
        let original = crate::arranged::version(&session, 0);
        let texts = |faults: Vec<crate::score::Fault>| -> Vec<String> {
            faults.iter().map(|f| format!("{} in bar {}", f.what, f.bar)).collect()
        };
        let of = |hands: &scoregen_core::arrange::HandPair| crate::score::Score::new("", &lead, &song, hands);

        assert!(crate::arranged::lost_tune(&of(&original), &original).is_empty());
        let mut hands = original.clone();
        hands.0.retain(|n| n.start != 9 * 96 + 24);
        assert_eq!(
            texts(crate::arranged::lost_tune(&of(&hands), &original)),
            ["sung note lost in bar 10"]
        );
        let mut hands = original.clone();
        let moved = hands.0.iter_mut().find(|n| n.start == 9 * 96 + 24 && n.velocity == 96);
        moved.expect("the last note of the line").start += 6;
        assert_eq!(
            texts(crate::arranged::lost_tune(&of(&hands), &original)),
            ["sung note moved in bar 10"]
        );

        let mut hands = original.clone();
        let one = hands.1.iter().position(|n| n.start >= 12 * 96).expect("a bass");
        hands.1.remove(one);
        let apart = crate::arranged::changed_apart(&of(&hands), &original, &hands);
        assert_eq!(texts(apart), ["changed unlike the same bar in bar 13"]);

        let mut hands = original.clone();
        hands.1.retain(|n| n.start % 96 == 0);
        let rhythm = |hands| crate::arranged::lost_rhythm(&of(hands), &original, hands);
        assert!(rhythm(&original).is_empty());
        let held = rhythm(&hands);
        assert_eq!(held.len(), super::BARS);
        assert!(held.iter().all(|f| f.what == "left hand has only chords left"));
        let mut hands = original.clone();
        hands.1.retain(|n| n.start % 48 != 0 || n.start >= 96);
        assert_eq!(texts(rhythm(&hands)), ["left hand without the pulse in bar 1"]);

        let mut hands = original.clone();
        hands.1.push(note(2, 1.0, 1.0, 49));
        let strange = crate::arranged::strange_tones(&of(&hands), &original);
        assert_eq!(texts(strange), ["tones that the song does not have in bar 2"]);

        let mut hands = original.clone();
        hands.1.extend([28, 45].map(|p| note(3, 0.0, 1.0, p)));
        // Struck eight times a beat, and a leap of five octaves in half of that.
        hands
            .0
            .extend((0..8).map(|i| note(8, 3.0 + f64::from(i) / 8.0, 0.125, 90)));
        hands.0.push(note(12, 3.75, 0.25, 40));
        hands.0.push(note(12, 3.875, 0.125, 100));
        let unplayable = texts(crate::arranged::unplayable(&of(&hands), &hands, &song));
        for wanted in [
            "out of reach in bar 3",
            "struck again too fast in bar 8",
            "leap too fast in bar 12",
        ] {
            assert!(
                unplayable.iter().any(|f| f == wanted),
                "no {wanted:?} in {unplayable:?}"
            );
        }

        let names = ["original", "a little easier", "easy"];
        let slight = crate::arranged::not_easier(&names, &[0.9, 0.7, 0.7], &of(&original));
        assert_eq!(slight.len(), 1);
        assert_eq!(slight[0].version, "easy");
        // Below this there is nothing left to do.
        assert!(crate::arranged::not_easier(&names, &[0.6, 0.6, 0.6], &of(&original)).is_empty());
    }

    #[test]
    fn a_run_may_be_held_in_an_easy_version_and_nothing_else() {
        let (lead, song) = super::converted(super::song());
        let tune = |beat: f64, length: f64, pitch: i32| scoregen_core::note::Note {
            velocity: 96,
            ..note(3, beat, length, pitch)
        };
        // A slow line in the first two beats and a run in the third.
        let slow = [tune(0.0, 0.5, 90), tune(0.5, 0.5, 91)];
        let run = (0..4).map(|i| tune(2.0 + f64::from(i) / 4.0, 0.25, 90 + i));
        let original = (slow.into_iter().chain(run).collect::<Vec<_>>(), vec![]);
        let lost_by = |hands: scoregen_core::arrange::HandPair, is_easy: bool| -> Vec<String> {
            let score = crate::score::Score::new("", &lead, &song, &hands);
            let seconds = |at: i32| f64::from(at) * 0.4 / 24.0;
            let easy = is_easy.then_some((&hands.0[..], &seconds as &dyn Fn(i32) -> f64));
            let faults = crate::arranged::lost_line(&score, &original, easy);
            faults.iter().map(|f| f.detail.clone()).collect()
        };
        let lost = |right, is_easy| lost_by((right, vec![]), is_easy);
        let held = [slow[0], slow[1], tune(2.0, 0.5, 90), tune(2.5, 0.5, 92)];
        assert_eq!(lost(held.into(), true), [""; 0]);
        assert_eq!(lost(held.into(), false), ["2 notes"]);
        // One key a beat is too little of it.
        assert_eq!(lost(vec![slow[0], slow[1], tune(2.0, 1.0, 90)], true), ["2 notes"]);
        // It has to be held, and from the first note on.
        assert_eq!(
            lost(vec![slow[0], slow[1], tune(2.0, 0.25, 90), held[3]], true),
            ["1 notes"]
        );
        assert_eq!(
            lost(vec![slow[0], slow[1], tune(2.0, 0.5, 84), held[3]], true),
            ["2 notes"]
        );
        // The same keys in the left hand are accompaniment.
        assert_eq!(lost_by((slow.into(), vec![held[2], held[3]]), true), ["2 notes"]);
        // There was time for this one.
        assert_eq!(lost(vec![tune(0.0, 1.0, 90), held[2], held[3]], true), ["1 notes"]);
    }

    #[test]
    fn finds_what_was_never_heard() {
        let (mut lead, song) = super::converted(super::song());
        const STEP: f64 = 0.01;
        let mut voice = crate::heard::Voice {
            step: STEP,
            pitch: vec![None; 5000],
            level: vec![0.0; 5000],
        };
        // The singer is written an octave higher than she sings.
        let mut sing = |from: f64, to: f64, pitch: f64| {
            for i in (from / STEP) as usize..(to / STEP) as usize {
                (voice.pitch[i], voice.level[i]) = (Some(pitch), 0.6);
            }
        };
        for n in &lead.vocal {
            sing(n.0, n.1, f64::from(n.2) - 12.0);
        }
        // In the rest of the second bar: a cry that nobody confirms, and later a note that a person plays.
        sing(6.2 * super::BEAT, 6.6 * super::BEAT, 70.0);
        sing(14.2 * super::BEAT, 14.8 * super::BEAT, 58.0);
        // Too short for a note, and only a murmur.
        sing(22.2 * super::BEAT, 22.3 * super::BEAT, 70.0);
        let person = [(14.2, 82)];
        let judge = |lead: &crate::score::Lead, person: &[(f64, i32)], voice: &_| {
            let hands = (song.notes.clone(), vec![]);
            let score = crate::score::Score::new("original", lead, &song, &hands);
            let heard = crate::heard::faults(&score, voice, person);
            let faults = heard.faults;
            let texts: Vec<_> = faults.iter().map(|f| format!("{} in bar {}", f.what, f.bar)).collect();
            (texts, heard.confirmed)
        };
        let (found, share) = judge(&lead, &person, &voice);
        assert_eq!(found, ["sung note not heard in bar 2", "sung note not heard in bar 4"]);
        assert_eq!(share, Some(1.0));
        // Once they are heard, there is nothing to say.
        lead.vocal.push((6.2 * super::BEAT, 6.6 * super::BEAT, 82));
        lead.vocal.push((14.2 * super::BEAT, 14.8 * super::BEAT, 70));
        lead.vocal.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(judge(&lead, &person, &voice).0, [""; 0]);
        // A wrong pitch needs two witnesses. A wrong octave does not.
        lead.vocal[0].2 += 2;
        lead.vocal[3].2 += 12;
        let person = [(0.0, 67)];
        let (found, _) = judge(&lead, &person, &voice);
        assert_eq!(
            found,
            ["sung at another pitch in bar 1", "sung in another octave in bar 1"]
        );
        assert_eq!(judge(&lead, &[], &voice).0, ["sung in another octave in bar 1"]);
        // An instrument at the same time is another thing.
        let mut lead = super::song();
        lead.instrumental.push((6.2 * super::BEAT, 6.6 * super::BEAT, 61));
        assert!(
            judge(&lead, &[], &voice)
                .0
                .contains(&"sung note not heard in bar 2".to_string())
        );
        // Of a tune that is only found in part, the rest has no faults.
        let hands = (song.notes.clone(), vec![]);
        let share = |lead: &crate::score::Lead| {
            let score = crate::score::Score::new("original", lead, &song, &hands);
            crate::heard::faults(&score, &voice, &[]).found.unwrap()
        };
        let all = share(&lead);
        lead.vocal.truncate(48);
        assert!(share(&lead) < 0.75 * all);
    }

    /// Over 48 bars, two of which are never the same. The chords change every bar, or never.
    fn wandering_song(changes: bool, seed: usize) -> crate::score::Lead {
        let mut random = seed;
        let mut next = |below: usize| {
            random = (random * 1_103_515_245 + 12_345) % (1 << 31);
            (random >> 16) % below
        };
        let mut lead = super::song();
        lead.beats = (0..192).map(|i| i as f64 * super::BEAT).collect();
        lead.vocal.clear();
        lead.chords.clear();
        for bar in 0..48 {
            let root = if changes { [0, 9, 5, 7, 2, 4][next(6)] } else { 0 };
            let (start, end) = (bar as f64 * 2.0, (bar + 1) as f64 * 2.0);
            let tones = [root, root + 4, root + 7].map(|t| t % 12).to_vec();
            lead.chords.push(scoregen_core::lead::ChordSpan {
                start,
                end,
                tones: tones.clone(),
                bass: root,
            });
            for eighth in 0..8 {
                if next(5) > 1 {
                    continue;
                }
                let at = start + f64::from(eighth) * super::BEAT / 2.0;
                // Mostly tones of the chord, so that the tune does not give away more than in a real song.
                let class = if next(3) > 0 {
                    tones[next(3)]
                } else {
                    [0, 2, 4, 5, 7, 9, 11][next(7)]
                };
                lead.vocal.push((at, at + 0.4, 60 + class));
            }
        }
        lead
    }

    /// The tune, of which each fifth note is missing, over broken chords in eighths. `when` says at what second a beat
    /// is played, if at all. The beats of the notes are the truth.
    fn played(
        lead: &crate::score::Lead,
        when: &dyn Fn(f64) -> Option<f64>,
    ) -> (crate::person::Played, Vec<(f64, i32)>) {
        let tune = lead.vocal.iter().enumerate().filter(|(i, _)| i % 5 != 4);
        let tune = tune.map(|(_, n)| (n.0 / super::BEAT, n.2));
        let below = lead.chords.iter().flat_map(|c| {
            let tone = |i: usize| {
                (
                    c.start / super::BEAT + i as f64 / 2.0,
                    36 + c.tones[[0, 2, 1, 2][i % 4]],
                )
            };
            (0..8).map(tone)
        });
        let mut notes: Vec<_> = tune
            .chain(below)
            .filter_map(|(beat, pitch)| Some((when(beat)?, beat, pitch)))
            .collect();
        notes.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Hands are not exact.
        let uneven = |i: usize| [0.0, 0.02, -0.015, 0.01, -0.02][i % 5];
        let recorded = notes.iter().enumerate();
        let recorded = recorded.map(|(i, n)| (n.0 + uneven(i), n.0 + 0.9, n.2 + 3, 70));
        (recorded.collect(), notes.iter().map(|n| (n.1, n.2)).collect())
    }

    #[test]
    fn a_persons_notes_come_to_their_beats() {
        const BEAT: f64 = super::BEAT;
        type Way = dyn Fn(f64) -> Option<f64>;
        let ways: [(&str, &Way); 6] = [
            ("later", &|b| Some(b * BEAT + 2.3)),
            ("slower", &|b| Some(b * BEAT * 1.13 + 0.7)),
            ("drifting", &|b| Some(b * BEAT * (0.95 + 0.0005 * b))),
            ("no introduction", &|b| (b >= 32.0).then_some((b - 32.0) * BEAT + 1.0)),
            ("a gap", &|b| match b {
                ..64.0 => Some(b * BEAT),
                100.0.. => Some((b - 36.0) * BEAT),
                _ => None,
            }),
            ("a rest", &|b| Some(if b < 96.0 { b * BEAT } else { b * BEAT + 7.7 })),
        ];
        for changes in [true, false] {
            let lead = wandering_song(changes, 7);
            for (name, when) in ways {
                let (notes, truth) = played(&lead, when);
                let found = crate::person::on_beats(&notes, &lead);
                assert!(found.is_sure(), "{name}: {}", found.certainty);
                assert!(found.notes.len() * 10 >= truth.len() * 9, "{name}");
                let is_right = |n: &&(f64, i32)| truth.iter().any(|t| t.1 == n.1 && (t.0 - n.0).abs() < 0.15);
                let right = found.notes.iter().filter(is_right).count();
                assert!(
                    right * 50 >= found.notes.len() * 49,
                    "{name}: {right} of {}",
                    found.notes.len()
                );
            }
        }
    }

    #[test]
    fn another_song_is_not_taken_for_this_one() {
        let other = |changes: bool| played(&wandering_song(changes, 8), &|b| Some(b * super::BEAT)).0;
        for changes in [true, false] {
            let found = crate::person::on_beats(&other(changes), &wandering_song(changes, 7));
            assert!(!found.is_sure(), "{}", found.certainty);
        }
        let (lead, song) = super::converted(super::song());
        let witnesses = crate::judged::Witnesses {
            voice: None,
            person: Some(other(true)),
        };
        let judgement = crate::judged::judge(&lead, &song, &witnesses);
        assert_finds(
            &super::faults(&judgement, &[]),
            "heard: a person's notes find no place in the song",
        );
        assert!(judgement.numbers.keys().all(|n| !n.contains("person")));
    }

    #[test]
    fn finds_what_is_wrong_with_a_short_version() {
        let (lead, song) = super::converted(super::repeating_song());
        let short = || crate::short::Short::new(&lead, &song).expect("a short version");
        let whats =
            |short: &crate::short::Short| -> Vec<String> { short.faults().into_iter().map(|f| f.what).collect() };
        let finds = |short: &crate::short::Short, what: &str| {
            let found = whats(short);
            assert!(found.iter().any(|f| f == what), "{what}: {found:?}");
        };
        // The verse ends within its last phrase, and the chorus begins with the second note of an upbeat.
        let mut late = short();
        late.passages[1].tune.1 = 32 * 96 - 12;
        late.passages[2].tune.0 = 64 * 96 - 12;
        let (until, from) = (12 * 96 - 12, 64 * 96 + late.passages[2].shift);
        late.song.notes.retain(|n| !(until..from + 48).contains(&n.start));
        finds(&late, "cut inside a phrase");
        let mut cut = short();
        cut.song.tune.as_mut().expect("a singer").notes[3].duration /= 2;
        finds(&cut, "sung note cut");
        let mut open = short();
        let last = open.song.bars[open.song.bars.len() - 1].start;
        open.song.notes.retain(|n| n.start < last);
        finds(&open, "does not come to rest at the end");
        let mut away = short();
        let end = away.song.notes.iter_mut().filter(|n| n.start >= last);
        end.for_each(|n| n.pitch += 1);
        finds(&away, "ends away from home");
        // Under the last note of the tune, only a chord from before rings on.
        let mut tied = short();
        tied.song.notes.retain(|n| n.start < last || n.velocity == 96);
        let low = |n: &&mut scoregen_core::note::Note| n.velocity != 96 && n.start >= last - 96;
        for n in tied.song.notes.iter_mut().filter(low) {
            n.duration = last + 96 - n.start;
            n.pitch = 54;
        }
        finds(&tied, "ends away from home");
        // Not where the recording ends like that.
        let mut loud = short();
        let end = loud
            .song
            .notes
            .iter_mut()
            .filter(|n| n.start >= last && n.velocity != 96);
        end.for_each(|n| n.velocity += 30);
        assert!(whats(&loud).iter().all(|w| w != "ends louder than before"));
        loud.passages.last_mut().expect("a chorus").end -= 96;
        finds(&loud, "ends louder than before");
        let mut again = short();
        let before = again.repeated();
        // The phrase of the verse in place of the one after it.
        let first = 96 * 4;
        let verse: Vec<_> = again
            .song
            .notes
            .iter()
            .filter(|n| (first..first + 384).contains(&n.start))
            .copied()
            .collect();
        again
            .song
            .notes
            .retain(|n| !(first + 384..first + 768).contains(&n.start));
        again
            .song
            .notes
            .extend(verse.into_iter().map(|n| scoregen_core::note::Note {
                start: n.start + 384,
                ..n
            }));
        assert!(again.repeated() > before);
    }

    #[test]
    fn finds_a_separation_that_failed() {
        let (mut lead, song) = super::converted(super::song());
        lead.voice.fill(0.0);
        lead.backing.fill(0.0);
        let judgement = crate::judged::judge(&lead, &song, &crate::judged::Witnesses::default());
        assert_finds(&super::faults(&judgement, &[]), "heard: a part is silent");
    }

    #[test]
    fn finds_bars_that_are_not_full() {
        let (lead, song) = super::converted(super::song());
        let session = crate::arranged::session(&song);
        let (xml, _) = session.musicxml(0, super::BARS, None, None, Default::default());
        let hands = crate::arranged::version(&session, 0);
        let score = crate::score::Score::new("", &lead, &song, &hands);
        assert!(crate::arranged::wrong_lengths(&score, &xml).is_empty());
        let short = xml.replacen("<duration>24</duration>", "<duration>12</duration>", 1);
        assert_ne!(short, xml);
        assert_eq!(crate::arranged::wrong_lengths(&score, &short).len(), 1);
        assert_eq!(crate::arranged::wrong_lengths(&score, "").len(), super::BARS);
    }

    #[test]
    fn compares_songs_with_a_baseline() {
        let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("songs");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, contents: serde_json::Value| {
            std::fs::write(folder.join(name), contents.to_string()).unwrap();
        };
        let judge = |flags: &[&str]| {
            let all = [&[folder.to_str().unwrap()], flags].concat();
            crate::songs::all(&all.iter().map(|a| (*a).to_string()).collect::<Vec<_>>())
        };
        let store = || std::fs::read_to_string(folder.join("baseline.jsonl")).unwrap();
        let healthy = serde_json::json!(super::song());
        write("a.lead.json", healthy.clone());
        // It does not say what heard it.
        assert_eq!(judge(&[]), Ok(2));
        assert!(judge(&["--old"]).is_err(), "there is no baseline");
        assert_eq!(judge(&["--old", "--accept", "first"]), Ok(0));
        assert_eq!(judge(&["--old"]), Ok(0));
        let mut silent = super::song();
        silent.voice.fill(0.0);
        silent.backing.fill(0.0);
        write("a.lead.json", serde_json::json!(silent));
        assert_eq!(judge(&["--old"]), Ok(1));
        assert!(!store().contains("a part is silent"));
        assert_eq!(judge(&["--old", "--accept", "known"]), Ok(0));
        assert!(store().contains("a part is silent"));
        assert_eq!(judge(&["--old"]), Ok(0));
        let reasons = std::fs::read_to_string(folder.join("baseline.md")).unwrap();
        assert!(reasons.starts_with("# known") && reasons.contains("# first"));
        // Better is not a failure, and neither the song nor a witness may just vanish.
        write("a.lead.json", healthy);
        write("a.piano.json", serde_json::json!([]));
        assert_eq!(judge(&["--old", "--accept", "with a person"]), Ok(0));
        std::fs::remove_file(folder.join("a.piano.json")).unwrap();
        assert_eq!(judge(&["--old"]), Ok(1));
    }

    #[test]
    fn grips_are_the_same_after_they_were_kept() {
        let touch = |place, finger| scoregen_core::pose::Touch {
            place,
            black: false,
            finger,
        };
        let grip = vec![touch(0, 0), touch(8, 4)];
        scoregen_core::pose::poses_of(std::slice::from_ref(&grip), 20.0);
        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("grips.json");
        crate::grips::keep(&path).unwrap();
        // For hands of which nothing is known yet, to see what comes back.
        let text = std::fs::read_to_string(&path).unwrap().replace("[2000,", "[99,");
        let poses = |span: i32| {
            let known = scoregen_core::pose::known().into_iter();
            let mut own = known.filter(|((s, g), _)| *s == span && *g == grip);
            own.next().map(|(_, poses)| format!("{poses:?}"))
        };
        std::fs::write(&path, text.replacen('"', "\"another model ", 1)).unwrap();
        crate::grips::recall(&path);
        assert_eq!(poses(99), None);
        std::fs::write(&path, text).unwrap();
        crate::grips::recall(&path);
        assert!(poses(99).is_some());
        assert_eq!(poses(99), poses(2000));
    }

    #[test]
    fn knows_by_what_an_analysis_was_made() {
        let mark = |text: &str| crate::version::mark("src/a.rs", text.as_bytes());
        let code = mark("fn a() {\n    b();\n}\n");
        assert_eq!(
            code,
            mark("/// Why.\nfn a() {\r\n  b();\n\n}\n#[cfg(test)]\nmod tests {}\n")
        );
        assert_ne!(code, mark("fn a() {\n    c();\n}\n"));
    }
}

#[test]
fn a_song_that_was_stored_without_what_was_heard_keeps_its_easier_left_hand() {
    let (_, new) = converted(hurried());
    let mut stored = new.clone();
    stored.notes = stored.heard.take().expect("what the band played");
    stored.left = None;
    let left = |song: &Song| crate::arranged::version(&crate::arranged::session(song), scoregen_core::restyle::EASED).1;
    assert!(left(&new).len() > left(&stored).len());
}

#[test]
fn each_hand_plays_what_was_composed_for_it() {
    let (_, song) = converted(song());
    let places = |notes: &[scoregen_core::note::Note]| -> scoregen_core::note::Places {
        notes.iter().map(scoregen_core::note::place).collect()
    };
    let (right, left) = crate::arranged::version(&crate::arranged::session(&song), 0);
    assert_eq!(Some(places(&left)), song.left);
    assert_eq!(right.len() + left.len(), song.notes.len());

    // Songs that were stored before this was known.
    let stored = Song { left: None, ..song };
    let guessed = scoregen_core::restyle::full_hands(&stored.notes, stored.tune.as_ref());
    assert_eq!(places(&stored.hands().1), places(&guessed.1));
}
