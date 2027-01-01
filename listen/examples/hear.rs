//! Prints what each part hears: hear <library> <models> <audio> <piano|beats|bars|recording|kind|parts|onsets|resampled|rests|band|song|lead> [cpu]

/// The judge of the scores checks with it whether an analysis is up to date.
#[path = "../../core/examples/judge/version.rs"]
mod version;

macro_rules! contents {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("../", $name)).as_slice())),*]
    };
}

/// All that decides what is heard. The judge says so if a file is missing here.
fn stamp() -> version::Stamp {
    let files = contents![
        "src/audio.rs",
        "src/bars.rs",
        "src/bass.rs",
        "src/beats.rs",
        "src/instruments.rs",
        "src/lib.rs",
        "src/model.rs",
        "src/onsets.rs",
        "src/piano.rs",
        "src/song.rs",
        "src/spectrum.rs",
        "src/tokens.rs",
        "graphs/bars.onnx",
        "graphs/bars_encoder_5.onnx",
        "graphs/bars_encoder_card_5.onnx",
        "graphs/beats.onnx",
        "graphs/instruments.onnx",
        "graphs/piano.onnx",
        "graphs/piano_touch.onnx",
        "graphs/piano_windows.onnx",
        "graphs/song_decoder.onnx",
        "graphs/song_decoder_card.onnx",
        "graphs/song_encoder_0.onnx",
        "graphs/song_encoder_1.onnx",
        "graphs/song_encoder_2.onnx",
        "graphs/song_encoder_3.onnx",
        "graphs/song_encoder_4.onnx",
        "graphs/song_encoder_5.onnx",
        "graphs/song_encoder_card_0.onnx",
        "graphs/song_encoder_card_1.onnx",
        "graphs/song_encoder_card_2.onnx",
        "graphs/song_encoder_card_3.onnx",
        "graphs/song_encoder_card_4.onnx",
        "graphs/song_encoder_card_5.onnx",
    ];
    let marked = files
        .iter()
        .map(|(name, contents)| (name.to_string(), version::mark(name, contents)));
    marked.collect()
}

fn main() -> Result<(), scoregen_core::message::Message> {
    let arguments: Vec<_> = std::env::args().collect();
    let models =
        scoregen_listen::model::Models::new(arguments[1].as_ref(), arguments[2].as_ref(), arguments.get(5).is_none())?;
    let start = std::time::Instant::now();
    let sound = scoregen_listen::audio::read(arguments[3].as_ref())?;
    eprintln!("read {:.1}s, {} s long", start.elapsed().as_secs_f64(), sound.seconds());
    for name in ["beats", "piano", "piano_touch", "instruments"] {
        let opened = models.open(name, scoregen_listen::model::Device::Graphics)?;
        let on_card = opened.device() == scoregen_listen::model::Device::Graphics;
        eprintln!(
            "{name} on graphics card: {on_card} {:.1}s",
            start.elapsed().as_secs_f64()
        );
    }
    let start = std::time::Instant::now();
    let found = match arguments[4].as_str() {
        "piano" => {
            let notes = scoregen_listen::piano::listen(&models, &sound, &scoregen_listen::piano::ALL)?;
            let row = |n: &scoregen_core::quantize::PerformedNote| (n.onset, n.offset, n.pitch, n.velocity);
            serde_json::json!(notes.iter().map(row).collect::<Vec<_>>())
        }
        "beats" => {
            let evidence = scoregen_listen::beats::listen(&models, &sound)?;
            serde_json::json!([evidence.beats, evidence.downbeats])
        }
        "bars" => {
            let heard = scoregen_listen::bars::listen(&models, &sound)?;
            serde_json::json!([
                heard.beats,
                heard.downbeats,
                heard.late,
                heard.lengths,
                heard.left,
                heard.units
            ])
        }
        // All that the score of a piano recording is made from.
        "recording" => {
            let mut heard = scoregen_listen::transcribe(&models, &sound)?;
            heard.counted = scoregen_listen::count_bars(&models, &sound, &heard.notes)?;
            serde_json::json!(heard)
        }
        "kind" => {
            let mut separator = scoregen_listen::instruments::Separator::new(&models)?;
            let ready = scoregen_listen::instruments::ready(&sound);
            let kind = scoregen_listen::instruments::kind(&mut separator, &ready)?;
            serde_json::json!(format!("{kind:?}"))
        }
        "parts" => {
            let mut separator = scoregen_listen::instruments::Separator::new(&models)?;
            let ready = scoregen_listen::instruments::ready(&sound);
            serde_json::json!(separator.separate(&ready, &scoregen_listen::instruments::PARTS)?)
        }
        "rests" => {
            let heard = std::fs::read_to_string(std::path::Path::new(&arguments[3]).with_file_name("heard-song.json"));
            let lead: scoregen_core::lead::Lead =
                serde_json::from_str(&heard.expect("a song heard before")).expect("a song heard before");
            let rests = lead.rests();
            let (parts, _) = scoregen_listen::take_apart(&models, &sound)?;
            let others = scoregen_listen::band(&models, &parts)?.others;
            serde_json::json!([rests, scoregen_listen::passages(&models, &sound, &others, &rests)?])
        }
        "band" => {
            let (parts, _) = scoregen_listen::take_apart(&models, &sound)?;
            serde_json::json!(scoregen_listen::band(&models, &parts)?)
        }
        // All that a score is made from, as the app keeps it.
        "lead" => {
            let (mut lead, parts) = scoregen_listen::lead(&models, &sound, |_| ())?;
            let band = scoregen_listen::band(&models, &parts)?;
            lead.fills = scoregen_listen::passages(&models, &sound, &band.others, &lead.rests())?;
            lead.band = band;
            let mut found = serde_json::json!(lead);
            found["listen"] = serde_json::json!(stamp());
            found
        }
        "resampled" => serde_json::json!([
            sound.mono().at_rate(24000, &scoregen_listen::audio::PLAIN).channels[0],
            sound.mono().at_rate(22050, &scoregen_listen::audio::FINE).channels[0]
        ]),
        "onsets" => {
            let mono = sound
                .mono()
                .at_rate(scoregen_listen::onsets::RATE, &scoregen_listen::audio::FINE);
            let samples = &mono.channels[0];
            serde_json::json!([
                scoregen_listen::onsets::onsets(samples),
                scoregen_listen::onsets::loudness(samples)
                    .iter()
                    .map(|l| f64::from(*l))
                    .collect::<Vec<_>>()
            ])
        }
        _ => {
            let sheet = scoregen_listen::song::listen(&models, &sound, |_| ())?;
            let chords: Vec<_> = sheet
                .chords
                .iter()
                .map(|c| (c.start, c.end, &c.tones, c.bass))
                .collect();
            serde_json::json!({
                "vocal": sheet.vocal, "instrumental": sheet.instrumental, "chords": chords,
                "beats": sheet.beats, "downbeats": sheet.downbeats, "sections": sheet.sections,
            })
        }
    };
    #[cfg(target_os = "linux")]
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        eprintln!(
            "{}",
            status.lines().find(|l| l.starts_with("VmHWM")).unwrap_or_default()
        );
    }
    eprintln!("{} {:.1}s", arguments[4], start.elapsed().as_secs_f64());
    println!("{found}");
    Ok(())
}
