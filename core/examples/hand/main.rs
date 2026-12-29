//! Shows in 3D how the model of the hand plays, to judge by eye whether its fingers and its difficulty make sense.
//!
//!     cargo run --release -p scoregen-core --example hand [passages.json] [hand span in cm]
//!
//! The file is a list of `{"name", "right", "left", "seconds_per_beat"}` with notes as in `core/tests/golden/songs.json`.
//! Without one, a few exercises are shown.

#[derive(serde::Deserialize)]
struct Passage {
    #[serde(default)]
    name: String,
    right: Vec<scoregen_core::note::Note>,
    left: Vec<scoregen_core::note::Note>,
    seconds_per_beat: f64,
}

/// Chords of the same length, in ticks.
fn line(chords: &[&[i32]], ticks: i32) -> Vec<scoregen_core::note::Note> {
    let note = |i: usize, pitch: i32| scoregen_core::note::Note {
        start: i as i32 * ticks,
        duration: ticks,
        pitch,
        velocity: 80,
        onset: 0.0,
    };
    chords
        .iter()
        .enumerate()
        .flat_map(|(i, chord)| chord.iter().map(move |p| note(i, *p)))
        .collect()
}

fn exercises() -> Vec<Passage> {
    const BEAT: i32 = scoregen_core::note::TICKS;
    let passage = |name: &str, right, left| Passage {
        name: name.to_owned(),
        right,
        left,
        seconds_per_beat: 0.6,
    };
    let scale: [&[i32]; 15] = [
        &[60],
        &[62],
        &[64],
        &[65],
        &[67],
        &[69],
        &[71],
        &[72],
        &[71],
        &[69],
        &[67],
        &[65],
        &[64],
        &[62],
        &[60],
    ];
    vec![
        passage(
            "Five fingers in place",
            line(
                &[&[60], &[62], &[64], &[65], &[67], &[65], &[64], &[62], &[60]],
                BEAT / 2,
            ),
            vec![],
        ),
        passage("Scale", line(&scale, BEAT / 4), vec![]),
        passage(
            "Triads",
            line(&[&[60, 64, 67], &[60, 65, 69], &[59, 62, 67], &[60, 64, 67]], BEAT),
            vec![],
        ),
        passage(
            "Octaves",
            vec![],
            line(&[&[48, 60], &[45, 57], &[41, 53], &[43, 55]], BEAT),
        ),
        passage(
            "Bass and chords",
            vec![],
            line(
                &[
                    &[36],
                    &[52, 55, 60],
                    &[43],
                    &[52, 55, 60],
                    &[41],
                    &[53, 57, 60],
                    &[43],
                    &[53, 55, 59],
                ],
                BEAT / 2,
            ),
        ),
        passage(
            "Wide broken chords",
            vec![],
            line(
                &[
                    &[36],
                    &[43],
                    &[52],
                    &[55],
                    &[52],
                    &[43],
                    &[41],
                    &[48],
                    &[57],
                    &[60],
                    &[57],
                    &[48],
                ],
                BEAT / 4,
            ),
        ),
        passage(
            "Repeated octaves, too fast",
            line(&[[60, 72].as_slice(); 12], BEAT / 6),
            vec![],
        ),
    ]
}

fn played(passage: &Passage, hand: scoregen_core::note::Hand, size: scoregen_core::hand::Size) -> serde_json::Value {
    let left = hand == scoregen_core::note::Hand::Left;
    let notes = if left { &passage.left } else { &passage.right };
    let attacks = scoregen_core::hand::attacks(notes, passage.seconds_per_beat);
    let grips = scoregen_core::playing::play(&attacks, hand, size);
    let side = if left { -1.0 } else { 1.0 };
    let shown = attacks.iter().zip(&grips).map(|(attack, grip)| {
        let (touches, start) = scoregen_core::playing::touches(&grip.keys, hand);
        let (joints, strains) = scoregen_core::pose::skeleton(&touches, grip.place, size.span);
        let joints = joints.map(|finger| finger.map(|[x, y, z]| [side * (x + start), y, z]));
        serde_json::json!({
            "time": attack.time,
            "end": attack.end,
            "keys": grip.keys,
            "joints": joints,
            "strains": strains,
            "effort": {
                "reach": grip.effort.joints,
                "movement": grip.effort.movement,
                "repetition": grip.effort.repetition,
            },
        })
    });
    shown.collect()
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let span = arguments.iter().find_map(|a| a.parse().ok());
    let size = span.map_or_else(Default::default, |span| scoregen_core::hand::Size { span });
    let file = arguments.iter().find(|a| a.parse::<f64>().is_err());
    let passages = file.map_or_else(exercises, |file| {
        serde_json::from_str(&std::fs::read_to_string(file).expect("the file can be read")).expect("a list of passages")
    });
    let shown: Vec<serde_json::Value> = passages
        .iter()
        .enumerate()
        .map(|(i, passage)| {
            let [right, left] =
                [scoregen_core::note::Hand::Right, scoregen_core::note::Hand::Left].map(|h| played(passage, h, size));
            let name = if passage.name.is_empty() {
                format!("Passage {}", i + 1)
            } else {
                passage.name.clone()
            };
            serde_json::json!({ "name": name, "right": right, "left": left })
        })
        .collect();
    let data = serde_json::json!({ "span": size.span, "passages": shown });
    let page = include_str!("page.html").replace("/*DATA*/", &data.to_string().replace("</", "<\\/"));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/hand.html");
    std::fs::write(&path, page).expect("target/ is writable");
    println!("Open {} in a browser.", path.canonicalize().unwrap_or(path).display());
}
