//! Notes of a piano recording, heard by Transkun.

const RATE: u32 = 44100;
const FFT: usize = 4096;
const HOP: usize = 1024;
const BANDS: usize = 229;
/// Seconds seen at once and from one look to the next.
const SEEN: usize = 16 * RATE as usize;
const MARGIN: usize = 8 * RATE as usize;
const STEP_FRAMES: usize = MARGIN.div_ceil(HOP);
const FRAMES: usize = SEEN.div_ceil(HOP) + 1;
const LAST_FRAME: usize = 689;
const KEYS: usize = 88;
const LOWEST_KEY: i32 = 21;
/// The network hears two pedals before the keys.
const PEDALS: usize = 2;
const CONTEXT: usize = 256;
const LEAST: f32 = 1e-5;

/// The span of a whole recording.
pub const ALL: [(f64, f64); 1] = [(0.0, f64::INFINITY)];

#[derive(Clone)]
struct Heard {
    start: f64,
    end: f64,
    velocity: i32,
    /// Whether the note begins and ends within what was seen.
    begins: bool,
    ends: bool,
}

/// The windows were learned with the network, all but the first.
fn windows(models: &crate::model::Models) -> Result<Vec<Vec<f32>>, scoregen_core::message::Message> {
    let outputs = models.open("piano_windows", crate::model::Device::Processor)?.run([])?;
    let numbers = crate::model::values::<f32>(&outputs[0])?;
    Ok(numbers.chunks(FFT).map(<[f32]>::to_vec).collect())
}

/// Log mel bands of each frame for every window.
fn spectrogram(channels: &[Vec<f32>], windows: &[Vec<f32>], bank: &crate::spectrum::MelBank) -> Vec<f32> {
    // Loudness is judged over the frames, in which most samples come four times.
    let padded: Vec<_> = channels
        .iter()
        .map(|c| {
            crate::spectrum::padded(
                c,
                FFT / 2,
                (FRAMES - 1) * HOP + FFT / 2 - SEEN,
                crate::spectrum::Edge::Silent,
            )
        })
        .collect();
    let all = || {
        padded
            .iter()
            .flat_map(|c| c.windows(FFT).step_by(HOP))
            .flatten()
            .map(|s| f64::from(*s))
    };
    let count = (channels.len() * FRAMES * FFT) as f64;
    let mean = all().sum::<f64>() / count;
    let deviation = (all().map(|s| (s - mean).powi(2)).sum::<f64>() / (count - 1.0)).sqrt();
    let level: Vec<Vec<f32>> = padded
        .iter()
        .map(|c| {
            c.iter()
                .map(|s| ((f64::from(*s) - mean) / (deviation + 1e-8)) as f32)
                .collect()
        })
        .collect();
    let share = 1.0 / (FFT * channels.len()) as f32;
    let one = |window: &Vec<f32>| {
        let plan = realfft::RealFftPlanner::<f32>::new().plan_fft_forward(FFT);
        let (mut frame, mut spectrum) = (plan.make_input_vec(), plan.make_output_vec());
        let mut bands = Vec::with_capacity(FRAMES * BANDS);
        for number in 0..FRAMES {
            let mut power = vec![0.0_f32; FFT / 2 + 1];
            for channel in &level {
                for ((f, s), w) in frame.iter_mut().zip(&channel[number * HOP..]).zip(window) {
                    *f = s * w;
                }
                plan.process(&mut frame, &mut spectrum)
                    .expect("the buffers were made by the plan");
                for (p, c) in power.iter_mut().zip(&spectrum) {
                    *p += c.norm_sqr() * share;
                }
            }
            bands.extend(bank.apply(&power).map(|m| 1.0 - (m + LEAST).ln() / LEAST.ln()));
        }
        bands
    };
    let bands: Vec<Vec<f32>> = std::thread::scope(|scope| {
        let threads: Vec<_> = windows.iter().map(|w| scope.spawn(move || one(w))).collect();
        threads
            .into_iter()
            .map(|t| t.join().expect("nothing in it panics"))
            .collect()
    });
    (0..FRAMES * BANDS)
        .flat_map(|i| bands.iter().map(move |b| b[i]))
        .collect()
}

/// The best way to fill the time from `start` with notes that do not overlap. `scores` has a row for each beginning.
fn best_notes(scores: &[f32], single: &[f32], start: usize) -> Vec<(usize, usize)> {
    let last = FRAMES - 1;
    let mut best = vec![0.0_f32; FRAMES];
    let mut next = vec![None; FRAMES];
    best[last] = single[last].max(0.0);
    for begin in (0..last).rev() {
        let (mut most, mut chosen) = (best[begin + 1], None);
        let row = &scores[begin * FRAMES..][..FRAMES];
        for end in begin + 1..FRAMES {
            let score = best[end] + row[end];
            if score > most {
                (most, chosen) = (score, Some(end));
            }
        }
        best[begin] = most + single[begin].max(0.0);
        next[begin] = chosen;
    }
    let mut found = vec![];
    let mut at = start;
    while at < last {
        if single[at] > 0.0 {
            found.push((at, at));
        }
        at = match next[at] {
            Some(end) => {
                found.push((at, end));
                end
            }
            None => at + 1,
        };
    }
    if single[last] > 0.0 {
        found.push((last, last));
    }
    found
}

/// Mean of a continuous Bernoulli distribution.
fn mean(logit: f32) -> f64 {
    let p = 1.0 / (1.0 + (-f64::from(logit)).exp());
    let p = p.clamp(f64::from(f32::EPSILON), 1.0 - f64::from(f32::EPSILON));
    if (p - 0.5).abs() < 1e-3 {
        return 0.5 + (p - 0.5) / 3.0;
    }
    p / (2.0 * p - 1.0) + 1.0 / ((-p).ln_1p() - p.ln())
}

/// Joins what was seen in this look to the notes of a key so far.
fn join(notes: &mut Vec<Heard>, heard: Vec<Heard>) {
    for note in heard {
        match notes.last_mut() {
            Some(last) if note.start < last.end => {
                if note.begins {
                    *last = note;
                } else {
                    last.ends = note.ends;
                    last.end = last.end.max(note.end);
                }
            }
            _ if note.begins => notes.push(note),
            _ => {}
        }
    }
}

/// Ends the last note of each key at `next`, where hearing goes on, or a later note would be taken for the same.
fn finish(notes: &mut [Vec<Heard>], next: f64) {
    for last in notes.iter_mut().filter_map(|n| n.last_mut()) {
        last.ends = true;
        last.end = last.end.min(next);
    }
}

/// Whether any of the spans is seen in the look that begins at `start`.
fn is_wanted(start: f64, spans: &[(f64, f64)]) -> bool {
    let end = start + (FRAMES * HOP) as f64 / f64::from(RATE);
    spans.iter().any(|(from, to)| *from < end && start < *to)
}

/// All notes that begin in one of the spans, in seconds, and some around them.
pub fn listen(
    models: &crate::model::Models,
    sound: &crate::audio::Sound,
    spans: &[(f64, f64)],
) -> Result<Vec<scoregen_core::quantize::PerformedNote>, scoregen_core::message::Message> {
    let sound = sound.at_rate(RATE, &crate::audio::FINE);
    let channels: Vec<_> = sound
        .channels
        .iter()
        .map(|c| crate::spectrum::padded(c, MARGIN, MARGIN, crate::spectrum::Edge::Silent))
        .collect();
    let windows = windows(models)?;
    let bank = crate::spectrum::MelBank::new(
        f64::from(RATE),
        FFT,
        BANDS,
        30.0..8000.0,
        crate::spectrum::MelScale::Htk,
        crate::spectrum::Bands::EqualPeaks,
    );
    let mut network = models.open("piano", crate::model::Device::Graphics)?;
    let mut touch = models.open("piano_touch", crate::model::Device::Processor)?;
    let mut notes: Vec<Vec<Heard>> = vec![vec![]; KEYS];
    let mut starts = vec![MARGIN / HOP; KEYS];
    let frame_seconds = HOP as f64 / f64::from(RATE);
    let time = |sample: usize| sample as f64 / f64::from(RATE) - (MARGIN / RATE as usize) as f64;
    for first in (0..channels[0].len()).step_by(STEP_FRAMES * HOP) {
        let shift = time(first);
        if !is_wanted(shift, spans) {
            starts.fill(0);
            finish(&mut notes, time(first + STEP_FRAMES * HOP));
            continue;
        }
        let seen: Vec<Vec<f32>> = channels
            .iter()
            .map(|c| {
                c[first..]
                    .iter()
                    .copied()
                    .chain(std::iter::repeat(0.0))
                    .take(SEEN)
                    .collect()
            })
            .collect();
        let mel = spectrogram(&seen, &windows, &bank);
        let outputs = network.run([&crate::model::tensor(&[1, FRAMES, BANDS, windows.len()], mel)?])?;
        let scores = crate::model::values::<f32>(&outputs[0])?;
        let single = crate::model::values::<f32>(&outputs[1])?;
        let context = crate::model::values::<f32>(&outputs[2])?;
        let size = FRAMES * FRAMES;
        let paths: Vec<_> = (0..KEYS)
            .map(|k| {
                let place = k + PEDALS;
                best_notes(
                    &scores[place * size..][..size],
                    &single[place * FRAMES..][..FRAMES],
                    starts[k],
                )
            })
            .collect();
        starts.fill(0);
        let count = paths.iter().map(Vec::len).sum();
        if count == 0 {
            continue;
        }
        let at = |key: usize, frame: usize| &context[((key + PEDALS) * FRAMES + frame) * CONTEXT..][..CONTEXT];
        let all = || {
            paths
                .iter()
                .enumerate()
                .flat_map(|(k, path)| path.iter().map(move |p| (k, *p)))
        };
        let begins = all().flat_map(|(k, (begin, _))| at(k, begin)).copied().collect();
        let ends = all().flat_map(|(k, (_, end))| at(k, end)).copied().collect();
        let inputs = [
            crate::model::tensor(&[count, CONTEXT], begins)?,
            crate::model::tensor(&[count, CONTEXT], ends)?,
        ];
        let outputs = touch.run([&inputs[0], &inputs[1]])?;
        let velocities = crate::model::values::<i64>(&outputs[0])?;
        let edges = crate::model::values::<f32>(&outputs[1])?;
        let mut number = 0;
        for (key, path) in paths.iter().enumerate() {
            let mut heard = vec![];
            let mut before = 0.0_f64;
            let mut kept = 0;
            for &(begin, end) in path {
                let edge = &edges[4 * number..][..4];
                let exact = |frame: usize, logit: f32| {
                    (frame as f64 + ((mean(logit) - 0.5) / 0.99).clamp(-0.5, 0.5)) * frame_seconds
                };
                let start = exact(begin, edge[0]).max(before);
                before = exact(end, edge[1]).max(start + 1e-8);
                let ends = end < LAST_FRAME || edge[3] > 0.0;
                if ends {
                    kept = end;
                }
                let from = (start + shift).max(0.0);
                heard.push(Heard {
                    start: from,
                    end: (before + shift).max(from),
                    velocity: velocities[number] as i32,
                    begins: begin > 0 || edge[2] > 0.0,
                    ends,
                });
                number += 1;
            }
            starts[key] = kept.saturating_sub(STEP_FRAMES);
            join(&mut notes[key], heard);
        }
    }
    let mut found = vec![];
    for (key, mut notes) in (LOWEST_KEY..).zip(notes) {
        if let Some(last) = notes.last_mut() {
            last.ends = true;
        }
        notes.retain(|n| n.ends);
        for i in 1..notes.len() {
            notes[i - 1].end = notes[i - 1].end.min(notes[i].start);
        }
        found.extend(
            notes
                .iter()
                .filter(|n| n.start < n.end)
                .map(|n| scoregen_core::quantize::PerformedNote {
                    onset: n.start,
                    offset: n.end,
                    pitch: key,
                    velocity: n.velocity,
                }),
        );
    }
    found.sort_by(|a, b| a.onset.total_cmp(&b.onset).then(a.pitch.cmp(&b.pitch)));
    Ok(found)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_best_notes_do_not_overlap() {
        let mut scores = vec![-1.0; super::FRAMES * super::FRAMES];
        for (begin, end, score) in [(10, 50, 5.0), (40, 80, 4.0), (50, 90, 3.0), (100, 120, 1.0)] {
            scores[begin * super::FRAMES + end] = score;
        }
        let mut single = vec![-1.0; super::FRAMES];
        single[200] = 1.0;
        let all = [(10, 50), (50, 90), (100, 120), (200, 200)];
        assert_eq!(super::best_notes(&scores, &single, 0), all);
        assert_eq!(super::best_notes(&scores, &single, 60), all[2..]);
    }

    #[test]
    fn a_note_seen_in_parts_is_one_note() {
        let note = |start, end, begins, ends| super::Heard {
            start,
            end,
            velocity: 60,
            begins,
            ends,
        };
        let mut notes = vec![];
        super::join(&mut notes, vec![note(1.0, 8.0, true, false)]);
        super::join(
            &mut notes,
            vec![note(7.0, 9.5, false, true), note(10.0, 11.0, true, true)],
        );
        super::join(&mut notes, vec![note(12.0, 13.0, false, true)]);
        let found: Vec<_> = notes.iter().map(|n| (n.start, n.end, n.ends)).collect();
        assert_eq!(found, [(1.0, 9.5, true), (10.0, 11.0, true)]);
    }

    #[test]
    fn a_note_does_not_go_on_after_a_gap() {
        let note = |start, end, begins, ends| super::Heard {
            start,
            end,
            velocity: 60,
            begins,
            ends,
        };
        let mut notes = vec![vec![note(7.5, 16.04, true, false)], vec![]];
        super::finish(&mut notes, 16.02);
        super::join(&mut notes[0], vec![note(16.03, 17.0, true, true)]);
        let found: Vec<_> = notes[0].iter().map(|n| (n.start, n.end, n.ends)).collect();
        assert_eq!(found, [(7.5, 16.02, true), (16.03, 17.0, true)]);
    }

    #[test]
    fn only_looks_that_see_a_span_are_wanted() {
        let spans = [(20.0, 22.0), (60.0, 61.0)];
        let wanted: Vec<_> = (0..10)
            .map(|i| f64::from(i) * 8.0 - 8.0)
            .filter(|start| super::is_wanted(*start, &spans))
            .collect();
        assert_eq!(wanted, [8.0, 16.0, 48.0, 56.0]);
        assert!(super::is_wanted(-8.0, &super::ALL));
    }

    #[test]
    fn the_mean_has_no_gap_in_the_middle() {
        assert_eq!(super::mean(0.0), 0.5);
        assert!((super::mean(0.0041) - super::mean(0.0039)).abs() < 1e-3);
        assert!((super::mean(3.0) + super::mean(-3.0) - 1.0).abs() < 1e-9);
    }
}
