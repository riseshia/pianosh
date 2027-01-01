//! Melody, chords, beats and sections of a song, heard by SheetSage2.

pub(crate) const RATE: u32 = 24000;
const FFT: usize = 2048;
const HOP: usize = 240;
const BANDS: usize = 128;
/// Seconds heard at once.
pub(crate) const WINDOW: f64 = 300.0;
/// A later window begins with this much of what is already written down, and the last of it is heard once more.
const OVERLAP: f64 = 200.0;
const LOOKAHEAD: f64 = 100.0;
const FRAMES: usize = WINDOW as usize * RATE as usize / HOP;
const MOST_TOKENS: usize = 5120;
/// More than are written about one moment. With less room, the model ends its answer wherever the song is.
const MOMENT: usize = 32;
/// As many as the model was cut into.
const ENCODER_PARTS: usize = 6;
/// The memory of one token: keys and values of six layers with eight heads.
const KEPT: [usize; 3] = [12, 8, 64];
const LEAST_NOTE: f64 = 0.04;
const USUAL_STEP: f64 = 0.125;
const CLOSE: f64 = 1e-4;

/// What was heard, before loudness and bass are added.
pub struct Sheet {
    pub vocal: Vec<(f64, f64, i32)>,
    pub instrumental: Vec<(f64, f64, i32)>,
    pub chords: Vec<scoregen_core::lead::ChordSpan>,
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    pub sections: Vec<(f64, f64, String)>,
}

struct Window {
    start: f64,
    accept: std::ops::Range<f64>,
    /// Where writing can stop, in seconds from the start.
    stop: f64,
}

/// A moment of the whole song.
#[derive(Clone, Debug)]
struct Placed {
    moment: crate::tokens::Moment,
    time: f64,
    /// When each melody note ends.
    ends: Vec<f64>,
}

/// From a window that begins at `start` on, with what goes before `accepted` written down.
fn windows(mut start: f64, mut accepted: f64, duration: f64) -> Vec<Window> {
    let mut found = vec![];
    loop {
        let last = start + WINDOW >= duration - 1e-6;
        let end = if last { duration } else { start + WINDOW - LOOKAHEAD };
        found.push(Window {
            start,
            accept: accepted..end,
            stop: if last { duration - start } else { WINDOW - LOOKAHEAD },
        });
        if last {
            return found;
        }
        accepted = end;
        start = (start + WINDOW - OVERLAP).min(duration - WINDOW);
    }
}

fn spectrogram(samples: &[f32], start: f64) -> Vec<f32> {
    let bank = crate::spectrum::MelBank::new(
        f64::from(RATE),
        FFT,
        BANDS,
        0.0..f64::from(RATE) / 2.0,
        crate::spectrum::MelScale::Htk,
        crate::spectrum::Bands::EqualPeaks,
    );
    let first = (start * f64::from(RATE)).round() as usize;
    let mut heard: Vec<_> = samples[first..].iter().copied().take(FRAMES * HOP).collect();
    heard.resize(FRAMES * HOP, 0.0);
    let mut found = Vec::with_capacity((FRAMES + 1) * BANDS);
    let window = crate::spectrum::hann(FFT);
    crate::spectrum::transform(&heard, &window, HOP, crate::spectrum::Edge::Mirrored, |_, spectrum| {
        let power: Vec<_> = spectrum.iter().map(|c| c.norm_sqr()).collect();
        found.extend(bank.apply(&power).map(|p| 10.0 * p.max(1e-10).log10()));
    });
    found.truncate(FRAMES * BANDS);
    found
}

/// Gives the scores of the next token after each run.
enum Decoder<'a> {
    Processor {
        network: crate::model::Network<'a>,
        /// Of each layer.
        memory: Vec<ort::value::DynValue>,
        past: ort::value::DynValue,
        known: usize,
    },
    Card {
        network: Box<crate::model::Loop>,
        known: usize,
    },
}

impl<'a> Decoder<'a> {
    fn on_processor(
        models: &'a crate::model::Models,
        memory: ort::value::DynValue,
    ) -> Result<Self, scoregen_core::message::Message> {
        let values = crate::model::values::<f32>(&memory)?;
        let size = values.len() / KEPT[0];
        let shape = [1, KEPT[1], size / KEPT[1] / KEPT[2], KEPT[2]];
        let layers = values.chunks(size).map(|v| crate::model::tensor(&shape, v.to_vec()));
        Ok(Self::Processor {
            network: models.open("song_decoder", crate::model::Device::Processor)?,
            memory: layers.collect::<Result<_, _>>()?,
            past: crate::model::tensor::<f32>(&[KEPT[0], KEPT[1], 0, KEPT[2]], vec![])?,
            known: 0,
        })
    }

    fn on_card(
        models: &crate::model::Models,
        memory: &ort::value::DynValue,
    ) -> Result<Self, scoregen_core::message::Message> {
        let size = KEPT.iter().product::<usize>() * MOST_TOKENS;
        let past = crate::model::tensor(&[KEPT[0], KEPT[1], MOST_TOKENS, KEPT[2]], vec![half::f16::ZERO; size])?;
        let network = crate::model::Loop::new(models, "song_decoder_card", ("memory", memory), ("past", &past))?;
        Ok(Self::Card {
            network: Box::new(network),
            known: 0,
        })
    }

    fn read<T>(&mut self, new: &[u32], take: impl FnOnce(&[f32]) -> T) -> Result<T, scoregen_core::message::Message> {
        match self {
            Self::Processor {
                network,
                memory,
                past,
                known,
            } => {
                let all = *known + new.len();
                let hidden = |i: usize| {
                    if i % all > *known + i / all {
                        f32::NEG_INFINITY
                    } else {
                        0.0
                    }
                };
                let inputs = [
                    crate::model::tensor(&[1, new.len()], new.iter().map(|t| i64::from(*t)).collect())?,
                    crate::model::tensor(&[1, new.len()], (*known as i64..all as i64).collect())?,
                    crate::model::tensor(&[1, 1, new.len(), all], (0..new.len() * all).map(hidden).collect())?,
                ];
                let mut outputs = network.run::<{ KEPT[0] + 4 }>(std::array::from_fn(|i| match i {
                    0..3 => &inputs[i],
                    _ => memory.get(i - 3).unwrap_or(past),
                }))?;
                *past = outputs.pop().ok_or("error.no-answer")?;
                *known = all;
                Ok(take(crate::model::values(&outputs[0])?))
            }
            Self::Card { network, known } => {
                let mut step = |token: u32, take: &mut dyn FnMut(&[f32])| {
                    let inputs = [
                        ("tokens", crate::model::tensor(&[1, 1], vec![i64::from(token)])?),
                        ("positions", crate::model::tensor(&[1, 1], vec![*known as i64])?),
                    ];
                    *known += 1;
                    network.step(&inputs, "scores", ("kept", "past"), take)
                };
                let (last, earlier) = new.split_last().ok_or("error.nothing-to-write")?;
                for token in earlier {
                    step(*token, &mut |_| ())?;
                }
                let (mut take, mut found) = (Some(take), None);
                step(*last, &mut |scores| found = take.take().map(|t| t(scores)))?;
                found.ok_or_else(|| "error.no-answer".into())
            }
        }
    }
}

/// Writes on from `prefix` until the end or a time after `stop`. `report` gets the time reached.
fn answer(
    decoder: &mut Decoder<'_>,
    prefix: &[u32],
    stop: f64,
    report: &mut dyn FnMut(f64),
) -> Result<Vec<u32>, scoregen_core::message::Message> {
    let mut grammar = crate::tokens::Grammar::after(&prefix[crate::tokens::QUESTION.len()..]);
    let mut written = prefix.to_vec();
    let mut known = 0;
    while written.len() < MOST_TOKENS {
        let token = decoder.read(&written[known..], |scores| grammar.best(scores))?;
        known = written.len();
        if token == crate::tokens::END {
            break;
        }
        grammar.take(token);
        written.push(token);
        if let Some(time) = crate::tokens::time(token) {
            report(time);
            if time >= stop {
                break;
            }
        }
    }
    Ok(written)
}

fn between(steps: &[(u32, f64)], step: u32) -> f64 {
    let i = steps.partition_point(|s| s.0 <= step).clamp(1, steps.len() - 1);
    let ((a, from), (b, to)) = (steps[i - 1], steps[i]);
    from + (to - from) / f64::from(b - a) * f64::from(step - a)
}

/// Seconds from the start of the window for each step.
fn clock(moments: &[crate::tokens::Moment]) -> impl Fn(u32) -> f64 + use<> {
    let known: std::collections::BTreeMap<_, _> = moments.iter().filter_map(|m| Some((m.step, m.time()?))).collect();
    let known: Vec<_> = known.into_iter().collect();
    let mut lengths: Vec<_> = known
        .windows(2)
        .map(|w| (w[1].1 - w[0].1) / f64::from(w[1].0 - w[0].0))
        .collect();
    lengths.sort_by(f64::total_cmp);
    let middle = lengths.len() / 2;
    let step_length = match lengths.len() {
        0 => USUAL_STEP,
        n if n % 2 == 1 => lengths[middle],
        _ => (lengths[middle - 1] + lengths[middle]) / 2.0,
    };
    let step_length = if step_length > 0.0 { step_length } else { USUAL_STEP };
    move |step| {
        let beyond = |(at, time): (u32, f64)| time + (f64::from(step) - f64::from(at)) * step_length;
        let time = match (known.first(), known.last()) {
            (Some(first), _) if step <= first.0 => beyond(*first),
            (_, Some(last)) if step >= last.0 => beyond(*last),
            (Some(_), Some(_)) => return between(&known, step),
            _ => beyond((0, 0.0)),
        };
        time.clamp(0.0, WINDOW)
    }
}

/// Moments of a window that count, on the timeline of the song.
fn place(moments: &[crate::tokens::Moment], window: &Window, base: u32, duration: f64) -> Vec<Placed> {
    let clock = clock(moments);
    let placed = moments.iter().map(|m| {
        let time = window.start + clock(m.step);
        let melody: Vec<_> = m.of(crate::tokens::Field::Melody).collect();
        let end = |t: &crate::tokens::Tone| {
            (window.start + clock(m.step + t.steps))
                .max(time + LEAST_NOTE)
                .min(duration)
        };
        Placed {
            moment: crate::tokens::Moment {
                step: base + m.step,
                tokens: m.tokens.clone(),
            },
            time,
            ends: crate::tokens::melody(&melody).iter().map(end).collect(),
        }
    });
    let counts = window.accept.start - CLOSE..window.accept.end.min(duration) - CLOSE;
    placed.filter(|p| counts.contains(&p.time)).collect()
}

/// Where a window begins that goes on from here. What it is told leaves room for at least as much again.
fn before(song: &[Placed], accepted: f64) -> f64 {
    let mut room = MOST_TOKENS / 2;
    let told = song.iter().rev().take_while(|p| {
        let size = p.moment.tokens.len() + 1;
        let fits = p.time >= accepted - (OVERLAP - LOOKAHEAD) && size <= room;
        room = room.saturating_sub(size);
        fits
    });
    told.last().map_or(accepted, |p| p.time)
}

/// What a later window is told of the song so far, and the step at which that begins.
fn told(song: &[Placed], window: &Window) -> Option<(Vec<u32>, u32)> {
    let told = window.start - CLOSE..window.accept.start - CLOSE;
    let mut source: Vec<_> = song.iter().filter(|p| told.contains(&p.time)).collect();
    source.sort_by(|a, b| a.moment.step.cmp(&b.moment.step).then(a.time.total_cmp(&b.time)));
    let timed = |p: &&Placed| p.moment.has(crate::tokens::Field::Time) || p.moment.has(crate::tokens::Field::Rhythm);
    let first = source.iter().position(timed)?;
    let source = &source[first..];
    let base = source[0].moment.step;
    let mut moments: Vec<_> = source
        .iter()
        .map(|p| crate::tokens::Moment {
            step: p.moment.step - base,
            tokens: p
                .moment
                .tokens
                .iter()
                .map(|t| match crate::tokens::time(*t) {
                    Some(_) => crate::tokens::time_token(p.time - window.start),
                    None => *t,
                })
                .collect(),
        })
        .collect();
    // Section, key, chord and meter hold until the next one, so the beginning has to name them.
    let before = || {
        song.iter()
            .filter(|p| p.time <= source[0].time + 1e-6)
            .map(|p| &p.moment)
    };
    let start = &mut moments[0];
    for field in [
        crate::tokens::Field::Section,
        crate::tokens::Field::Key,
        crate::tokens::Field::Chord,
    ] {
        if !start.has(field) {
            start.tokens.extend(before().rev().find_map(|m| m.of(field).last()));
        }
    }
    let meter = |m: &crate::tokens::Moment| m.tokens.iter().copied().find(|t| crate::tokens::meter(*t).is_some());
    if start.has(crate::tokens::Field::Rhythm)
        && meter(start).is_none()
        && let Some(meter) = before().rev().find_map(meter)
    {
        start.tokens.insert(0, meter);
    }
    Some((crate::tokens::write(&moments), base))
}

/// Each value with when it begins and ends. It holds until the next one.
fn spans<T>(song: &[Placed], duration: f64, value: impl Fn(u32) -> Option<T>) -> Vec<(f64, f64, T)> {
    let mut found: Vec<(f64, f64, T)> = vec![];
    for placed in song {
        for value in placed.moment.tokens.iter().filter_map(|t| value(*t)) {
            if let Some(last) = found.last_mut() {
                last.1 = placed.time;
            }
            found.push((placed.time, duration, value));
        }
    }
    found.retain(|(start, end, _)| end > start);
    found
}

fn sheet(song: &[Placed], duration: f64) -> Sheet {
    let mut meter = None;
    let (mut beats, mut downbeats) = (vec![], vec![]);
    for placed in song {
        meter = placed
            .moment
            .tokens
            .iter()
            .find_map(|t| crate::tokens::meter(*t))
            .or(meter);
        let eighth = placed.moment.tokens.iter().find_map(|t| crate::tokens::eighth(*t));
        let (Some((count, unit)), Some(eighth)) = (meter, eighth) else {
            continue;
        };
        // Places between beats, or beyond the bar, are slips of the model.
        if eighth * unit % 8 != 0 || eighth * unit / 8 >= count {
            continue;
        }
        beats.push(placed.time);
        if eighth == 0 {
            downbeats.push(placed.time);
        }
    }
    let mut notes = vec![];
    for placed in song {
        let tokens: Vec<_> = placed.moment.of(crate::tokens::Field::Melody).collect();
        for (tone, end) in crate::tokens::melody(&tokens).iter().zip(&placed.ends) {
            if *end > placed.time {
                notes.push((placed.time, *end, tone.pitch, tone.sung));
            }
        }
    }
    notes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    let part = |sung| notes.iter().filter(|n| n.3 == sung).map(|n| (n.0, n.1, n.2)).collect();
    let chords = spans(song, duration, crate::tokens::chord)
        .into_iter()
        .filter_map(|(start, end, label)| {
            let (tones, bass) = scoregen_core::lead::parse_chord(&label)?;
            Some(scoregen_core::lead::ChordSpan {
                start,
                end,
                tones,
                bass,
            })
        });
    Sheet {
        vocal: part(true),
        instrumental: part(false),
        chords: chords.collect(),
        beats,
        downbeats,
        sections: spans(song, duration, |t| crate::tokens::section(t).map(str::to_string)),
    }
}

/// `report` gets the share of the work done.
pub fn listen(
    models: &crate::model::Models,
    sound: &crate::audio::Sound,
    mut report: impl FnMut(f64),
) -> Result<Sheet, scoregen_core::message::Message> {
    // The model minds the volume, and was trained on what ffmpeg makes of two channels.
    let volume = if sound.channels.len() > 1 {
        std::f32::consts::SQRT_2
    } else {
        1.0
    };
    let mut sound = sound.mono().at_rate(RATE, &crate::audio::PLAIN);
    for sample in &mut sound.channels[0] {
        *sample *= volume;
    }
    let song = preferring_card(models, |on_card| write_down(models, &sound, on_card, &mut report))?;
    Ok(sheet(&song, sound.seconds()))
}

/// What the encoder hears in each window, given by where it starts. `last` is the kind of the last part, which decides
/// what is made of it.
///
/// The whole encoder takes gigabytes, more than many cards have to spare. So it comes in parts, and each is gone before
/// the next is loaded.
pub(crate) fn encode(
    models: &crate::model::Models,
    sound: &crate::audio::Sound,
    starts: &[f64],
    last: &str,
    on_card: bool,
) -> Result<Vec<ort::value::DynValue>, scoregen_core::message::Message> {
    let mel = |start: &f64| {
        models.task().check()?;
        crate::model::tensor(&[1, FRAMES, BANDS], spectrogram(&sound.channels[0], *start))
    };
    let mut states = starts
        .iter()
        .map(|start| Ok(vec![mel(start)?]))
        .collect::<Result<Vec<_>, scoregen_core::message::Message>>()?;
    for part in 0..ENCODER_PARTS {
        let kind = if part + 1 == ENCODER_PARTS {
            last
        } else {
            "song_encoder"
        };
        let mut network = if on_card {
            models.only_on_card(&format!("{kind}_card_{part}"))?
        } else {
            // Elsewhere the card has just failed.
            let device = if cfg!(target_os = "macos") {
                crate::model::Device::Graphics
            } else {
                crate::model::Device::Processor
            };
            models.open(&format!("{kind}_{part}"), device)?
        };
        for state in &mut states {
            *state = match state.as_slice() {
                [mel] => network.run([mel])?,
                [hidden, total] => network.run([hidden, total])?,
                _ => return Err("error.no-answer".into()),
            };
        }
    }
    Ok(states.into_iter().flatten().collect())
}

/// Does on a card what `work` does when it is told so, and elsewhere where there is none that can.
pub(crate) fn preferring_card<T>(
    models: &crate::model::Models,
    mut work: impl FnMut(bool) -> Result<T, scoregen_core::message::Message>,
) -> Result<T, scoregen_core::message::Message> {
    // The graphs for cards are not exact enough on Metal, which runs the others.
    if cfg!(target_os = "macos") {
        return work(false);
    }
    // A card may lack the memory for this, or not know how to do a part of it.
    let on_card = work(true);
    models.task().or_on_processor(on_card, || work(false))
}

fn write_down(
    models: &crate::model::Models,
    sound: &crate::audio::Sound,
    on_card: bool,
    report: &mut dyn FnMut(f64),
) -> Result<Vec<Placed>, scoregen_core::message::Message> {
    let duration = sound.seconds();
    let hear = |plan: &[Window]| {
        let starts: Vec<_> = plan.iter().map(|w| w.start).collect();
        encode(models, sound, &starts, "song_encoder", on_card)
    };
    let write = |window: &Window, memory, prefix: &[u32]| {
        let mut decoder = if on_card {
            Decoder::on_card(models, &memory)?
        } else {
            Decoder::on_processor(models, memory)?
        };
        answer(&mut decoder, prefix, window.stop, &mut |time| {
            report(((window.start + time) / duration).min(1.0));
        })
    };
    join(duration, hear, write)
}

/// The whole song from what is written about its windows.
fn join<M>(
    duration: f64,
    mut hear: impl FnMut(&[Window]) -> Result<Vec<M>, scoregen_core::message::Message>,
    mut write: impl FnMut(&Window, M, &[u32]) -> Result<Vec<u32>, scoregen_core::message::Message>,
) -> Result<Vec<Placed>, scoregen_core::message::Message> {
    let mut plan = std::collections::VecDeque::from(windows(0.0, 0.0, duration));
    let mut memories = hear(plan.make_contiguous())?.into_iter();
    let mut song: Vec<Placed> = vec![];
    while let (Some(mut window), Some(memory)) = (plan.pop_front(), memories.next()) {
        let (prefix, base) = told(&song, &window).unwrap_or((crate::tokens::QUESTION.to_vec(), 0));
        let written = write(&window, memory, &prefix)?;
        let moments = crate::tokens::read(&written[crate::tokens::QUESTION.len()..]);
        // Where much is played, there may be no room left before the end of the window. Another one goes on then, from
        // the last moment, which may not be whole.
        let reached = moments.iter().rev().find_map(crate::tokens::Moment::time);
        let reached = reached.map(|time| window.start + time);
        let reached = reached.filter(|time| (window.accept.start + CLOSE..window.accept.end - CLOSE).contains(time));
        let goes_on = reached.filter(|_| written.len() + MOMENT > MOST_TOKENS);
        window.accept.end = goes_on.unwrap_or(window.accept.end);
        song.extend(place(&moments, &window, base, duration));
        song.sort_by(|a, b| a.time.total_cmp(&b.time).then(a.moment.step.cmp(&b.moment.step)));
        if let Some(reached) = goes_on {
            // The next window may hear the same moment a little earlier.
            let accepted = song.last().map_or(reached, |p| (p.time + reached) / 2.0);
            plan = windows(before(&song, accepted), accepted, duration).into();
            memories = hear(plan.make_contiguous())?.into_iter();
        }
    }
    Ok(song)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_cover_the_song_once() {
        for duration in [100.0, 300.0, 301.0, 498.0, 1000.0] {
            let found = windows(0.0, 0.0, duration);
            assert_eq!(found[0].accept.start, 0.0);
            assert_eq!(found[found.len() - 1].accept.end, duration);
            for w in found.windows(2) {
                assert_eq!(w[0].accept.end, w[1].accept.start);
                assert!(w[1].start < w[1].accept.start && w[1].accept.end <= w[1].start + WINDOW);
            }
        }
    }

    #[test]
    fn steps_without_a_time_are_put_between_those_with_one() {
        let at = |step, time| crate::tokens::Moment {
            step,
            tokens: vec![crate::tokens::time_token(time)],
        };
        let clock = clock(&[at(4, 1.0), at(8, 2.0), at(16, 4.0)]);
        for (step, time) in [(0, 0.0), (4, 1.0), (6, 1.5), (12, 3.0), (16, 4.0), (20, 5.0)] {
            assert!((clock(step) - time).abs() < 1e-9, "{step}");
        }
        assert!((super::clock(&[])(8) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_later_window_is_told_what_still_holds() {
        let window = |start, accept| Window {
            start,
            accept,
            stop: WINDOW,
        };
        // Meter 4/4, first beat, C major; then only a time and a beat.
        let (meter, chord) = (30517 + 3 * 6 + 2, 31037 + 4);
        let moments = [
            crate::tokens::Moment {
                step: 0,
                tokens: vec![crate::tokens::time_token(10.0), meter, 30709, chord],
            },
            crate::tokens::Moment {
                step: 8,
                tokens: vec![crate::tokens::time_token(110.0), 30711],
            },
        ];
        let song = place(&moments, &window(0.0, 0.0..200.0), 0, 498.0);
        let (tokens, base) = told(&song, &window(100.0, 200.0..498.0)).unwrap();
        assert_eq!(base, 8);
        let start = &crate::tokens::read(&tokens[crate::tokens::QUESTION.len()..])[0];
        assert_eq!(start.time(), Some(10.0));
        assert_eq!(start.tokens[1..], [meter, 30711, chord]);
    }

    /// What is written about a song with a note on every step and a beat on every third one, as long as there is room.
    /// The song model ends a little before that, with a whole moment.
    fn written(window: &Window, step: f64, duration: f64, prefix: &[u32], room: usize) -> Vec<u32> {
        let told = crate::tokens::read(&prefix[crate::tokens::QUESTION.len()..]);
        let last = told.iter().rev().find_map(|m| Some((m.step, m.time()?)));
        let place = |time: f64| ((window.start + time) / step).round() as u32;
        // The song model does not say which step of the song its first one is.
        let first = last.map_or(0, |(at, time)| place(time) - at);
        let mut found = prefix.to_vec();
        for i in told.last().map_or(0, |m| first + m.step + 1).. {
            let time = f64::from(i) * step;
            if time >= duration {
                break;
            }
            // Four beats of two eighths each.
            let (meter, eighth) = (30517 + 3 * 6 + 2, 30709 + 2 * (i / 3 % 4));
            let beat = [crate::tokens::time_token(time - window.start), meter, eighth];
            if room < MOST_TOKENS && found.len() + 6 > room {
                break;
            }
            found.push(if i == 0 { 260 } else { 261 });
            found.extend(beat.iter().filter(|_| i % 3 == 0));
            found.extend([31398 + 128 + 60 + i % 12, 31654]);
            if i % 3 == 0 && time - window.start >= window.stop {
                break;
            }
        }
        found.truncate(MOST_TOKENS);
        found
    }

    #[test]
    fn a_song_is_written_to_its_end_however_much_there_is_to_write() {
        for duration in [120.0, 290.0, 301.0, 355.0, 660.0] {
            for (step, room) in [0.4, 0.2, 0.155, 0.103]
                .into_iter()
                .flat_map(|s| [(s, MOST_TOKENS), (s, MOST_TOKENS - 3)])
            {
                let hear = |plan: &[Window]| Ok(vec![(); plan.len()]);
                let write = |window: &Window, (), prefix: &[u32]| Ok(written(window, step, duration, prefix, room));
                let found = sheet(&join(duration, hear, write).unwrap(), duration);
                let count = (duration / step - 1e-6).ceil() as usize;
                assert_eq!(found.beats.len(), count.div_ceil(3), "{duration} s, {step}");
                assert_eq!(found.instrumental.len(), count, "{duration} s, {step}");
                for (i, note) in found.instrumental.iter().enumerate() {
                    assert!((note.0 - i as f64 * step).abs() < 0.03, "{} is not note {i}", note.0);
                    assert_eq!(note.2, 60 + i as i32 % 12);
                }
            }
        }
    }
}
