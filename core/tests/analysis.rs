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
        fields.remove("stops");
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

#[test]
fn piano() {
    let data = fixtures();
    let cases = data["piano"].as_array().expect("transcriptions");
    assert!(cases.len() >= 40);
    for (i, case) in cases.iter().enumerate() {
        let input: scoregen_core::quantize::Transcription =
            serde_json::from_value(case["source"].clone()).expect("transcription");
        let start = input.notes.iter().map(|n| n.onset).fold(f64::INFINITY, f64::min);
        let end = input.notes.iter().map(|n| n.onset).fold(0., f64::max);
        check(
            case,
            "grids",
            scoregen_core::beats::candidate_grids(&input.beat_logits, &input.downbeat_logits, start, end),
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
        assert!(case["short"].is_null());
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
    assert_eq!(melody(&full.notes), melody(&expected), "lead{i}");
    check_song(case, "short", scoregen_core::build::short_version(&full, &lead), true);
    let cut = scoregen_core::shorten::shorten(
        &score.notes,
        &score.bars,
        &score.beats,
        &lead.sections,
        lead.chords.last().expect("chord"),
    );
    check(case, "passages", cut.as_ref().map(|c| &c.passages));
    check(case, "short_beats", cut.as_ref().map(|c| &c.beats));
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
    };
    assert!(scoregen_core::build::from_transcription("single", &input).is_none());
}
