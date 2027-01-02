//! What the first version, written in Python, answered for synthetic recordings.

fn same(actual: &serde_json::Value, expected: &serde_json::Value, path: &str) {
    match (actual, expected) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
            assert_eq!(a.len(), b.len(), "{path}");
            for (k, v) in b {
                same(&a[k], v, &format!("{path}.{k}"));
            }
        }
        (serde_json::Value::Array(a), serde_json::Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                same(x, y, &format!("{path}[{i}]"));
            }
        }
        (serde_json::Value::Number(a), serde_json::Value::Number(b)) if a.is_f64() || b.is_f64() => {
            let x = a.as_f64().expect("number");
            let y = b.as_f64().expect("number");
            assert!((x - y).abs() <= 1e-9 * y.abs(), "{path}: {x} != {y}");
        }
        _ => assert_eq!(actual, expected, "{path}"),
    }
}

fn check(case: &serde_json::Value, key: &str, actual: impl serde::Serialize) {
    let name = case["full"]["name"].as_str().expect("song name");
    same(
        &serde_json::to_value(actual).expect("analysis"),
        &case[key],
        &format!("{name}.{key}"),
    );
}

/// A song without what the Python version did not know or did another way.
fn shared(song: impl serde::Serialize, arranged: bool) -> serde_json::Value {
    let mut song = serde_json::to_value(song).expect("song");
    if let Some(fields) = song.as_object_mut() {
        fields.remove("swing");
        fields.remove("paces");
        fields.remove("easier");
        fields.remove("easy_left");
        fields.remove("heard");
        fields.remove("stops");
        fields.remove("harmony");
        for section in fields["sections"].as_array_mut().into_iter().flatten() {
            section.as_object_mut().expect("section").remove("name");
        }
        if arranged {
            fields.remove("notes");
        }
    }
    song
}

fn check_song(case: &serde_json::Value, key: &str, song: impl serde::Serialize, arranged: bool) {
    let name = case["full"]["name"].as_str().expect("song name");
    same(
        &shared(song, arranged),
        &shared(&case[key], arranged),
        &format!("{name}.{key}"),
    );
}

fn fixtures() -> serde_json::Value {
    serde_json::from_str(include_str!("golden/analysis.json")).expect("generated analysis")
}

/// One of them that is long enough to have several sections.
pub fn piano_recording() -> scoregen_core::session::Song {
    let data = fixtures();
    let cases = data["piano"].as_array().expect("transcriptions").iter();
    let song = |case: &serde_json::Value| {
        let input = serde_json::from_value(case["source"].clone()).expect("transcription");
        scoregen_core::build::from_transcription("piano", &input).expect("song")
    };
    cases.map(song).max_by_key(|song| song.notes.len()).expect("songs")
}

#[test]
fn piano() {
    let data = fixtures();
    let cases = data["piano"].as_array().expect("transcriptions");
    assert!(cases.len() >= 40);
    for (i, case) in cases.iter().enumerate() {
        let input: scoregen_core::quantize::Transcription =
            serde_json::from_value(case["source"].clone()).expect("transcription");
        let mut strikes: Vec<f64> = input.notes.iter().map(|n| n.onset).collect();
        strikes.sort_by(f64::total_cmp);
        check(
            case,
            "grids",
            scoregen_core::beats::candidate_grids(&input.beat_logits, &input.downbeat_logits, &strikes),
        );
        let raw = scoregen_core::quantize::quantize(&input).expect("quantized");
        check(case, "raw", &raw);
        let times: Vec<f64> = serde_json::from_value(case["times"].clone()).expect("onsets");
        check(
            case,
            "attacks",
            scoregen_core::quantize::place_attacks(&raw.beats, &times),
        );
        let common = scoregen_core::quantize::in_common_time(raw);
        check(case, "beats", &common.beats);
        check(case, "meter", common.meter);
        let full = scoregen_core::build::from_transcription(&format!("piano{i}"), &input);
        check_song(case, "full", full, false);
    }
}

#[test]
fn leads() {
    let data = fixtures();
    let cases = data["leads"].as_array().expect("leads");
    assert!(cases.len() >= 40);
    for (i, case) in cases.iter().enumerate() {
        if case["single"] == true {
            check_lead::<f32>(i, case);
        } else {
            check_lead::<f64>(i, case);
        }
    }
}

fn check_lead<T: scoregen_core::lead::Loudness + serde::de::DeserializeOwned>(i: usize, case: &serde_json::Value) {
    let mut lead: scoregen_core::lead::Lead<T> = serde_json::from_value(case["source"].clone()).expect("lead");
    if case["include_singer"] == false {
        lead.vocal.clear();
    }
    let score = scoregen_core::compose::compose(&lead).expect("score");
    check(case, "beats", &score.beats);
    check(case, "meter", score.meter);
    let full = scoregen_core::build::from_lead(&format!("lead{i}"), &lead, case["band"] == true).expect("song");
    check_song(case, "full", &full, true);
    let kept: scoregen_core::session::Song =
        serde_json::from_value(serde_json::to_value(&full).expect("song")).expect("song");
    assert!(full.easier.is_some() && kept.easier == full.easier, "lead{i}");
    // Only the melody is this loud.
    let expected: Vec<scoregen_core::note::Note> =
        serde_json::from_value(case["full"]["notes"].clone()).expect("notes");
    let melody =
        |notes: &[scoregen_core::note::Note]| notes.iter().filter(|n| n.velocity == 96).copied().collect::<Vec<_>>();
    assert!(!melody(&expected).is_empty(), "lead{i}");
    let (mut played, expected) = (melody(&full.notes), melody(&expected));
    // That version left out how an instrument ends its line in the last two beats before the singer is back.
    let ends = |start: i32| expected.iter().any(|e| (1..=48).contains(&(e.start - start)));
    played.retain(|n| expected.iter().any(|e| e.start == n.start) || !ends(n.start));
    assert_eq!(played, expected, "lead{i}");
    if let Some(short) = scoregen_core::build::short_version(&full, &lead) {
        check_whole(&short);
        assert!(short.bars.len() <= full.bars.len(), "lead{i}");
    }
}

/// Bars and sections follow each other without a gap, and what is sung is also played.
fn check_whole(song: &scoregen_core::session::Song) {
    let mut at = 0;
    for bar in &song.bars {
        assert_eq!(bar.start, at, "{}", song.name);
        at += bar.beats * scoregen_core::note::TICKS;
    }
    let mut first = 0;
    for section in &song.sections {
        assert_eq!(section.first, first, "{}", song.name);
        assert!(section.stop > first, "{}", song.name);
        first = section.stop;
    }
    assert_eq!(first, song.bars.len(), "{}", song.name);
    let last = song.bars.last().expect("bars").start;
    assert!(song.notes.iter().all(|n| (0..at).contains(&n.start)), "{}", song.name);
    assert!(song.notes.iter().any(|n| n.start >= last), "{}", song.name);
    let played: std::collections::BTreeSet<_> = song.notes.iter().map(|n| (n.start, n.pitch)).collect();
    let sung = song.tune.iter().flat_map(|t| &t.notes);
    assert!(
        sung.into_iter().all(|n| played.contains(&(n.start, n.pitch))),
        "{}",
        song.name
    );
}

#[test]
fn chords_and_loudness() {
    let data = fixtures();
    for (label, expected) in data["chords"].as_object().expect("labels") {
        same(
            &serde_json::json!(scoregen_core::lead::parse_chord(label)),
            expected,
            label,
        );
    }
    let [beats, times, rms, levels]: [Vec<f64>; 4] = serde_json::from_value(data["loudness"].clone()).expect("frames");
    same(
        &serde_json::json!(scoregen_core::lead::loudness(&beats, &times, &rms)),
        &serde_json::json!(levels),
        "loudness",
    );

    let frames: Vec<_> = rms.iter().map(|&x| x as f32).collect();
    let single: Vec<f64> = scoregen_core::lead::loudness(&beats, &times, &frames)
        .into_iter()
        .map(f64::from)
        .collect();
    same(&serde_json::json!(single), &data["rms32"], "rms32");
}

#[test]
fn one_beat_cannot_be_extrapolated() {
    let input = scoregen_core::quantize::Transcription {
        notes: vec![scoregen_core::quantize::PerformedNote {
            onset: 0.2,
            offset: 1.0,
            pitch: 60,
            velocity: 96,
        }],
        beat_logits: vec![0.0; 50],
        downbeat_logits: vec![0.0; 50],
        counted: None,
    };
    assert!(scoregen_core::build::from_transcription("single", &input).is_none());
}
