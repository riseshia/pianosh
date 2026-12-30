type Hands = scoregen_core::arrange::HandPair;
type Notes = Vec<scoregen_core::note::Note>;
#[derive(serde::Deserialize)]
struct Case {
    seed: usize,
    saved: scoregen_core::propose::Spec,
    adapted: serde_json::Value,
    adapted_hands: Hands,
    tempo: f64,
    rounds: Vec<Vec<(serde_json::Value, Hands)>>,
    scores: Vec<(f64, f64)>,
    /// Each with a name that is not used any more.
    sections: Vec<(String, usize, usize)>,
    same: Vec<Vec<usize>>,
    parts: Vec<(usize, usize)>,
    uneven: Vec<(usize, f64, f64)>,
    character: scoregen_core::character::Character,
    keys: Vec<i32>,
    figures: Vec<(String, Vec<Notes>)>,
}
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-9, "{actual} != {expected}");
}

#[test]
fn proposals() {
    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("golden/proposals.json")).unwrap();
    assert!(cases.len() >= 40);
    for value in cases {
        let p: scoregen_core::propose::Passage = serde_json::from_value(value.clone()).unwrap();
        let case: Case = serde_json::from_value(value).unwrap();
        let seed = case.seed;
        let pool = scoregen_core::propose::Pool::new(&p, case.tempo);
        assert_eq!(pool.candidates().len(), case.scores.len(), "seed {seed}");
        for (c, (score, effort)) in pool.candidates().iter().zip(case.scores) {
            close(c.score, score);
            close(c.effort, effort);
        }
        let adapted = pool.adapted(&case.saved);
        assert_eq!(serde_json::to_value(&adapted).unwrap(), case.adapted, "seed {seed}");
        assert_eq!(
            scoregen_core::propose::realize(&adapted, &p),
            case.adapted_hands,
            "seed {seed}"
        );
        let mut rejected = vec![];
        assert_eq!(case.rounds.len(), 5);
        for (round, (expected, wanted)) in case
            .rounds
            .into_iter()
            .zip([None, None, None, Some(0), Some(2)])
            .enumerate()
        {
            let actual = pool.next(
                std::slice::from_ref(&p.left),
                if wanted.is_none() { &rejected } else { &[] },
                &[],
                wanted,
            );
            if expected.is_empty() {
                assert_eq!(
                    actual,
                    Err(scoregen_core::propose::ProposalError),
                    "seed {seed} round {round}"
                );
                continue;
            }
            let batch = actual.unwrap();
            assert_eq!(batch.len(), expected.len(), "seed {seed} round {round}");
            for (spec, (json, hands)) in batch.iter().zip(expected) {
                assert_eq!(serde_json::to_value(spec).unwrap(), json, "seed {seed} round {round}");
                let saved = serde_json::from_value(json).unwrap();
                assert_eq!(*spec, saved);
                assert_eq!(
                    scoregen_core::propose::realize(&saved, &p),
                    hands,
                    "seed {seed} round {round}"
                );
            }
            if wanted.is_none() {
                rejected.extend(batch);
            }
        }
        let before = (p.right.clone(), p.left.clone());
        let after = (
            p.right.iter().step_by(2).copied().collect(),
            p.left[..p.left.len() / 2].to_vec(),
        );
        let scores = scoregen_core::character::character(&before, &after, &p.bars);
        close(scores.hook, case.character.hook);
        close(scores.orphans, case.character.orphans);
        close(scores.consistency, case.character.consistency);
        let sections: Vec<_> = case
            .sections
            .iter()
            .map(|&(_, first, stop)| scoregen_core::phrases::Section { first, stop })
            .collect();
        assert_eq!(
            scoregen_core::phrases::same_phrases(&sections, &p.bars, &p.right),
            case.same
        );
        assert_eq!(
            scoregen_core::balance::phrases(&sections, &p.bars, &p.right),
            case.parts
        );
        assert_eq!(
            scoregen_core::balance::uneven(&before, &after, &p.bars, &case.parts),
            case.uneven
        );
        assert_eq!(
            scoregen_core::key::key_signatures(&[p.right.clone(), p.left.clone()].concat(), &p.bars),
            case.keys
        );
        assert_eq!(case.figures.len(), scoregen_core::figures::FIGURES.len());
        for ((name, figure), (label, bars)) in scoregen_core::figures::FIGURES.into_iter().zip(case.figures) {
            assert_eq!(name, label);
            assert_eq!(bars.len(), p.bars.len());
            for (&bar, notes) in p.bars.iter().zip(bars) {
                assert_eq!(figure.play(&scoregen_core::restyle::in_bar(&p.right, bar), bar), notes);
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
        onset: 0.,
    }
}
fn bars(count: i32) -> Vec<scoregen_core::note::Bar> {
    (0..count)
        .map(|i| scoregen_core::note::Bar {
            start: 96 * i,
            beats: 4,
        })
        .collect()
}

#[test]
fn silent_pattern_still_strikes_the_changed_bass() {
    let right: Notes = (0..4).map(|i| note(24 * i, 24, 76)).collect();
    let passage = scoregen_core::propose::Passage {
        melody: right.clone(),
        sung: right.clone(),
        right,
        left: [48, 52, 55]
            .map(|pitch| note(0, 48, pitch))
            .into_iter()
            .chain([41, 45, 48].map(|pitch| note(48, 48, pitch)))
            .collect(),
        bars: bars(1),
        first_number: 1,
        signatures: vec![0],
    };
    let json =
        serde_json::json!({"left":[[{"at":0,"length":16,"tones":[0]}]],"color":"plain","right":"tune","fills":[]});
    let spec = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(serde_json::to_value(&spec).unwrap(), json);
    let (_, left) = scoregen_core::propose::realize(&spec, &passage);
    assert_eq!(
        left.iter()
            .map(|n| (n.start, n.pitch % 12, n.duration))
            .collect::<Vec<_>>(),
        [(0, 0, 48), (48, 5, 48)]
    );
}

#[test]
fn alternating_octave_leaves_the_unpaired_note_alone() {
    let notes: Notes = (0..9).map(|i| note(i * 6, 6, 46 + 12 * (i % 2))).collect();
    let upper = scoregen_core::figures::Figure::Upper.play(&notes, bars(1)[0]);
    assert_eq!(
        upper,
        [
            note(0, 12, 58),
            note(12, 12, 58),
            note(24, 12, 58),
            note(36, 12, 58),
            notes[8]
        ]
    );
    let together = scoregen_core::figures::Figure::Together.play(&notes, bars(1)[0]);
    assert_eq!(
        together,
        [
            note(0, 24, 46),
            note(0, 24, 58),
            note(24, 24, 46),
            note(24, 24, 58),
            notes[8]
        ]
    );
}

#[test]
fn transposed_phrase_after_an_extra_bar() {
    let sections: Vec<_> = [(0, 4), (4, 9), (9, 13)]
        .map(|(first, stop)| scoregen_core::phrases::Section { first, stop })
        .into();
    let tune: Notes = [60, 62, 64, 65, 67, 65, 64, 62]
        .into_iter()
        .enumerate()
        .flat_map(|(i, pitch)| {
            let at = i as i32 * 48;
            [
                note(at, 48, pitch),
                note(480 + at, 48, pitch + 2 + if i > 3 { 12 } else { 0 }),
            ]
        })
        .collect();
    assert_eq!(
        scoregen_core::phrases::same_phrases(&sections, &bars(13), &tune),
        [vec![0, 1], vec![0, 1], vec![2]]
    );
}

#[test]
fn phrase_boundaries_and_reversed_climax() {
    let sections = [(0, 8), (8, 16)].map(|(first, stop)| scoregen_core::phrases::Section { first, stop });
    let tune: Notes = (0..64).filter(|i| i % 16 < 13).map(|i| note(24 * i, 24, 72)).collect();
    let bars = bars(16);
    let parts = scoregen_core::balance::phrases(&sections, &bars, &tune);
    assert_eq!(parts, [(0, 4), (4, 8), (8, 12), (12, 16)]);
    let hands = |first, second| {
        (
            (0..64)
                .flat_map(|i| (0..if i < 32 { first } else { second }).map(move |k| note(24 * i, 24, 40 + k)))
                .collect(),
            vec![],
        )
    };
    assert_eq!(
        scoregen_core::balance::uneven(&hands(3, 4), &hands(4, 3), &bars, &parts),
        [(8, 1.33, 0.75)]
    );
    assert!(scoregen_core::balance::uneven(&hands(5, 1), &hands(4, 2), &bars, &parts).is_empty());
}

#[test]
fn a_push_can_stand_alone_but_a_plain_offbeat_cannot() {
    for (next, expected) in [(24, 1.), (48, 0.)] {
        let before = (vec![], vec![note(0, 12, 40), note(12, 12, 52), note(next, 12, 40)]);
        let after = (vec![], before.1[1..].to_vec());
        assert_eq!(
            scoregen_core::character::character(&before, &after, &bars(1)).orphans,
            expected
        );
    }
}

#[test]
fn a_proposal_leaves_what_is_sung() {
    let note = |start, duration, pitch| scoregen_core::note::Note {
        start,
        duration,
        pitch,
        velocity: 80,
        onset: 0.0,
    };
    let bass = [note(0, 48, 40), note(48, 48, 43)];
    let rest = [note(48, 12, 74), note(60, 12, 76), note(72, 12, 77), note(84, 12, 76)];
    let cases = [
        ("off the eighths", vec![note(6, 6, 72)], vec![]),
        ("two in one eighth", vec![note(0, 6, 72), note(6, 6, 74)], vec![]),
        ("in the left hand", vec![note(0, 12, 84)], vec![note(12, 12, 48)]),
        ("in both hands", vec![note(0, 24, 72)], vec![note(0, 24, 64)]),
    ];
    for (what, above, below) in cases {
        let right = [&above[..], &rest].concat();
        let mut left = [&below[..], &bass].concat();
        left.sort_by_key(|n| (n.start, n.pitch));
        let sung = [above, below].concat();
        let passage = scoregen_core::propose::Passage {
            melody: right.clone(),
            right,
            left,
            bars: vec![scoregen_core::note::Bar { start: 0, beats: 4 }],
            first_number: 1,
            signatures: vec![0],
            sung,
        };
        for kind in [
            "as_written",
            "tune",
            "tune_with_harmony",
            "octaves",
            "thirds_and_sixths",
        ] {
            let spec = serde_json::json!({
                "left": [[{"at": 0, "length": 4, "tones": [0]}, {"at": 4, "length": 12, "tones": [1, 2]}]],
                "color": "plain", "right": kind, "fills": [],
            });
            let (right, left) = scoregen_core::propose::realize(&serde_json::from_value(spec).unwrap(), &passage);
            // The hands are separated once more when the sections are joined.
            let joined = scoregen_core::arrange::separate_hands(right, left);
            let all = [joined.0, joined.1].concat();
            for n in &passage.sung {
                assert_eq!(all.iter().filter(|m| *m == n).count(), 1, "{what}, {kind}: {all:?}");
                let near = all
                    .iter()
                    .filter(|m| m.pitch == n.pitch && (m.start - n.start).abs() < 12);
                assert_eq!(near.count(), 1, "{what}, {kind}: {all:?}");
            }
        }
    }
}
