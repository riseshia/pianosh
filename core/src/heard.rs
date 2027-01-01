//! What the parts of a band play in each bar, and what one left hand can take over of it.

const TICKS: i32 = crate::note::TICKS;
const HALF: i32 = TICKS / 2;
/// The lowest string of a bass, and as high as the left hand follows it.
const BASS: std::ops::RangeInclusive<i32> = 28..=52;
/// Bars that are less alike than this differ on purpose.
const ALIKE: f64 = 0.5;

/// One bar, with positions that count from its beginning.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub bass: Vec<crate::note::Note>,
    pub others: Vec<crate::note::Note>,
    pub kicks: Vec<i32>,
    pub snares: Vec<i32>,
}

impl Part {
    /// What the instruments strike at a position.
    pub fn struck(&self, at: i32) -> &[crate::note::Note] {
        let first = self.others.partition_point(|n| n.start < at);
        &self.others[first..self.others.partition_point(|n| n.start <= at)]
    }

    /// The notes for the right hand, in a bar that begins at `start`.
    pub fn high(&self, start: i32) -> Vec<crate::note::Note> {
        let high = self.others.iter().filter(|n| n.pitch >= crate::compose::MIDDLE);
        high.map(|n| crate::note::Note {
            start: start + n.start,
            ..*n
        })
        .collect()
    }
}

/// Position and pitch class.
type Strokes = std::collections::BTreeSet<(i32, i32)>;

fn strokes(notes: &[crate::note::Note]) -> Strokes {
    notes.iter().map(|n| (n.start, n.pitch.rem_euclid(12))).collect()
}

fn likeness(a: &Strokes, b: &Strokes) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    2.0 * a.intersection(b).count() as f64 / (a.len() + b.len()) as f64
}

/// For each bar the first one that has the same tune and chords. Where nobody has the tune, the chords around it have to
/// be the same too.
fn returns(
    bars: &[crate::note::Bar],
    line: &[crate::note::Note],
    spans: &[(i32, i32, &crate::lead::ChordSpan)],
) -> Vec<usize> {
    const SAME_TUNE: f64 = 0.6;
    let harmony = |bar: &crate::note::Bar| -> Vec<(i32, i32, &[i32])> {
        let end = bar.start + bar.beats * TICKS;
        spans
            .iter()
            .filter(|(a, b, _)| *a < end && *b > bar.start)
            .map(|(a, _, c)| ((a - bar.start).max(0), c.bass, c.tones.as_slice()))
            .collect()
    };
    let tunes: Vec<Strokes> = bars
        .iter()
        .map(|bar| strokes(&crate::restyle::in_bar(line, *bar)))
        .zip(bars)
        .map(|(tune, bar)| tune.into_iter().map(|(at, class)| (at - bar.start, class)).collect())
        .collect();
    let harmonies: Vec<_> = bars.iter().map(harmony).collect();
    let around = |i: usize| (i.checked_sub(1).map(|i| &harmonies[i]), harmonies.get(i + 1));
    let mut first: Vec<usize> = vec![];
    for i in 0..bars.len() {
        let is_same = |j: &usize| {
            first[*j] == *j
                && bars[*j].beats == bars[i].beats
                && harmonies[*j] == harmonies[i]
                && likeness(&tunes[*j], &tunes[i]) >= SAME_TUNE
                && (!tunes[i].is_empty() || around(*j) == around(i))
        };
        first.push((0..i).find(is_same).unwrap_or(i));
    }
    first
}

/// Which of the bars is most like the others. Taking a whole bar gives one that somebody has played.
fn typical(group: &[Strokes]) -> usize {
    let agreement = |own: &Strokes| group.iter().map(|other| likeness(own, other)).sum::<f64>();
    let all: Vec<f64> = group.iter().map(agreement).collect();
    // The first of equals, so that a later change does not reach back.
    (0..all.len())
        .rev()
        .max_by(|a, b| all[*a].total_cmp(&all[*b]))
        .unwrap_or(0)
}

/// Which bar each bar takes one part from, once those that return have been compared. A bar keeps its own where
/// another part changes with it, or where the bar beside it is another one too: two that agree are not both mistaken.
fn settle(own: &[Strokes], other: &[Strokes], first: &[usize]) -> Vec<usize> {
    let mut best: Vec<usize> = (0..own.len()).collect();
    for i in (0..own.len()).filter(|i| first[*i] == *i) {
        let members: Vec<usize> = (i..own.len()).filter(|j| first[*j] == i).collect();
        let group: Vec<Strokes> = members.iter().map(|j| own[*j].clone()).collect();
        let typical = members[typical(&group)];
        for member in members {
            best[member] = typical;
        }
    }
    let differs = |i: usize| likeness(&own[i], &own[best[i]]) < ALIKE;
    (0..own.len())
        .map(|i| {
            let beside = [i.checked_sub(1), Some(i + 1).filter(|j| *j < own.len())];
            let is_meant = likeness(&other[i], &other[best[i]]) < ALIKE || beside.into_iter().flatten().any(differs);
            if differs(i) && is_meant { i } else { best[i] }
        })
        .collect()
}

/// `step` is the shortest distance between strokes that are told apart.
pub fn parts(
    band: &crate::lead::Band,
    beats: &[f64],
    bars: &[crate::note::Bar],
    line: &[crate::note::Note],
    spans: &[(i32, i32, &crate::lead::ChordSpan)],
    step: i32,
) -> Vec<Part> {
    /// Bars to either side.
    const NEAR: usize = 4;
    let on = |time: f64, step: i32| (crate::quantize::ticks(time, beats) / f64::from(step)).round() as i32 * step;
    let place = |time: f64| on(time, step);
    let put = |n: &crate::quantize::PerformedNote, step: i32| {
        let start = on(n.onset, step);
        crate::note::Note {
            start,
            duration: (place(n.offset) - start).max(step),
            pitch: n.pitch,
            velocity: n.velocity,
            onset: 0.0,
        }
    };
    let inside = |notes: &[crate::note::Note], bar: crate::note::Bar| -> Vec<crate::note::Note> {
        crate::restyle::in_bar(notes, bar)
            .into_iter()
            .map(|n| crate::note::Note {
                start: n.start - bar.start,
                ..n
            })
            .collect()
    };
    let hits = |times: &[f64], bar: crate::note::Bar| -> Vec<i32> {
        let mut at: Vec<i32> = times
            .iter()
            .map(|t| place(*t) - bar.start)
            .filter(|at| (0..bar.beats * TICKS).contains(at))
            .collect();
        at.dedup();
        at
    };
    let mut others: Vec<_> = band.others.iter().map(|n| put(n, step)).collect();
    // A low string begins too slowly to say alone that it is between two eighths.
    let drums = band.kicks.iter().chain(&band.snares).map(|t| place(*t));
    let exact: std::collections::BTreeSet<i32> = drums.chain(others.iter().map(|n| n.start)).collect();
    let fit = |n: &crate::quantize::PerformedNote| {
        let is_sure = exact.contains(&place(n.onset));
        put(n, if is_sure { step } else { HALF })
    };
    let mut bass: Vec<_> = band.bass.iter().map(fit).collect();
    bass.sort_by_key(|n| (n.start, -n.duration));
    bass.dedup_by_key(|n| n.start);
    // The voice is never taken out completely, and the right hand plays its notes anyway.
    let is_tune = |n: &crate::note::Note| {
        line.iter().any(|m| {
            (m.pitch - n.pitch) % 12 == 0
                && m.pitch - n.pitch <= 12
                && (m.start - step..m.start + m.duration.max(step)).contains(&n.start)
        })
    };
    others.retain(|n| !is_tune(n));
    others.sort_by_key(|n| (n.start, n.pitch, -n.velocity));
    others.dedup_by_key(|n| (n.start, n.pitch));
    let first = returns(bars, line, spans);
    let mut own: Vec<Part> = bars
        .iter()
        .map(|&bar| Part {
            bass: inside(&bass, bar),
            others: inside(&others, bar),
            kicks: hits(&band.kicks, bar),
            snares: hits(&band.snares, bar),
        })
        .collect();
    // Quiet passages have soft notes that are right.
    let soft = |i: usize| {
        let near = &own[i.saturating_sub(NEAR)..(i + NEAR + 1).min(own.len())];
        let mut velocities: Vec<i32> = near.iter().flat_map(|p| &p.others).map(|n| n.velocity).collect();
        velocities.sort_unstable();
        velocities.get(velocities.len() / 4).copied().unwrap_or(0)
    };
    // Soft notes are mostly mistakes, unless they come back.
    let clear: Vec<Vec<crate::note::Note>> = (0..own.len())
        .map(|i| {
            let same: Vec<Strokes> = (0..own.len())
                .filter(|j| *j != i && first[*j] == first[i])
                .map(|j| strokes(&own[j].others))
                .collect();
            let returns = |n: &crate::note::Note| {
                let key = (n.start, n.pitch.rem_euclid(12));
                !same.is_empty() && 2 * same.iter().filter(|s| s.contains(&key)).count() >= same.len()
            };
            let notes = own[i].others.iter().copied();
            let soft = soft(i);
            notes.filter(|n| n.velocity >= soft || returns(n)).collect()
        })
        .collect();
    for (part, others) in own.iter_mut().zip(clear) {
        part.others = others;
    }
    let drums: Vec<Strokes> = own
        .iter()
        .map(|p| {
            let kicks = p.kicks.iter().map(|at| (*at, 0));
            kicks.chain(p.snares.iter().map(|at| (*at, 1))).collect()
        })
        .collect();
    let basses: Vec<Strokes> = own.iter().map(|p| strokes(&p.bass)).collect();
    let others: Vec<Strokes> = own.iter().map(|p| strokes(&p.others)).collect();
    let bass_from = settle(&basses, &drums, &first);
    let others_from = settle(&others, &drums, &first);
    let drums_from = settle(&drums, &basses, &first);
    (0..own.len())
        .map(|i| Part {
            bass: own[bass_from[i]].bass.clone(),
            others: own[others_from[i]].others.clone(),
            kicks: own[drums_from[i]].kicks.clone(),
            snares: own[drums_from[i]].snares.clone(),
        })
        .collect()
}

/// Where the band strikes nothing for a bar or more, so that what was struck last rings on.
#[derive(Debug, Default)]
pub struct Rests {
    /// From the last stroke before to the next one. After the last one of all, there is no next.
    spans: Vec<(i32, i32)>,
    /// What each hand could take over in between, together with the tune.
    low: std::collections::BTreeSet<i32>,
    high: std::collections::BTreeSet<i32>,
    /// The first and the last stroke of a last chord that is broken slowly.
    broken: Option<(i32, i32)>,
}

/// `roll` is the longest time from the first to the last note of a broken chord.
pub fn rests(
    band: &crate::lead::Band,
    beats: &[f64],
    bars: &[crate::note::Bar],
    line: &[crate::note::Note],
    spans: &[(i32, i32, &crate::lead::ChordSpan)],
    silent: &[(i32, i32)],
    (step, roll): (i32, i32),
) -> Rests {
    let place = |time: f64| (crate::quantize::ticks(time, beats) / f64::from(step)).round() as i32 * step;
    let onsets = |is_high: bool| {
        let own = band
            .others
            .iter()
            .filter(move |n| (n.pitch >= crate::compose::MIDDLE) == is_high);
        own.map(|n| place(n.onset))
    };
    let mut low: std::collections::BTreeSet<i32> = onsets(false).collect();
    low.extend(band.bass.iter().map(|n| place(n.onset)));
    low.extend(band.kicks.iter().chain(&band.snares).map(|t| place(*t)));
    // Where the band comes back.
    low.extend(silent.iter().map(|s| s.1).filter(|to| *to != i32::MAX));
    let high: std::collections::BTreeSet<i32> = onsets(true).collect();
    let Some(&heard) = low.iter().chain(&high).max() else {
        return Rests::default();
    };
    // An instrument that goes along with the tune does not carry the rhythm.
    let mut struck = low.clone();
    struck.extend(high.iter().filter(|at| line.iter().all(|n| n.start != **at)));
    struck.insert(heard);
    // A new chord is a stroke even if none was heard, until the sound has died away. Where only the singer makes it
    // another one, the band rings on.
    let over = silent.iter().find(|s| s.1 == i32::MAX).map_or(i32::MAX, |s| s.0);
    let changes = spans
        .windows(2)
        .filter(|w| (&w[0].2.tones, w[0].2.bass) != (&w[1].2.tones, w[1].2.bass) && !w[1].2.is_turned(w[0].2));
    struck.extend(changes.map(|w| w[1].0).filter(|at| *at < over));
    // The tune is heard by itself, and hardly ends on nothing while the band plays.
    struck.extend(line.last().map(|n| n.start).filter(|at| *at < over));
    let last = struck.last().copied().unwrap_or(heard);
    let struck: Vec<i32> = struck.into_iter().collect();
    let is_rest = |w: &&[i32]| {
        let bar = bars.iter().rfind(|b| b.start <= w[0]);
        w[0] >= heard || bar.is_some_and(|b| w[1] - w[0] >= b.beats * TICKS)
    };
    let mut rests: Vec<(i32, i32)> = struck.windows(2).filter(is_rest).map(|w| (w[0], w[1])).collect();
    rests.push((last, i32::MAX));
    // Its notes are struck one after the other and ring on together. A single one before the others is only its bass.
    let ring = band
        .others
        .iter()
        .filter(|n| place(n.offset) > last && place(n.onset) >= last - roll);
    let first = ring.map(|n| place(n.onset)).min();
    let first = first.filter(|first| low.iter().chain(&high).any(|at| *first < *at && *at < last));
    Rests {
        spans: rests,
        low,
        high,
        broken: first.map(|first| (first, last)),
    }
}

impl Rests {
    /// Leaves out what nobody strikes. `right` are the notes of the tune and between its lines.
    pub fn keep(
        &self,
        notes: &mut std::collections::BTreeMap<(i32, i32), crate::note::Note>,
        line: &[crate::note::Note],
        right: &std::collections::BTreeSet<(i32, i32)>,
        song: (&[crate::note::Bar], &[(i32, i32)]),
    ) {
        const MIDDLE: i32 = crate::compose::MIDDLE;
        if let Some((first, last)) = self.broken {
            let together = line
                .iter()
                .map(|n| n.start)
                .rfind(|at| (first..=last).contains(at))
                .unwrap_or(last);
            let is_part =
                |k: &(i32, i32)| (first..=last).contains(&k.0) && !line.iter().any(|n| (n.start, n.pitch) == *k);
            let chord: Vec<_> = notes.keys().copied().filter(is_part).collect();
            let lowest = chord.iter().map(|k| k.1).min().unwrap_or(0);
            let top = line.iter().find(|n| n.start == together).map(|n| n.pitch);
            let top = top.or(chord.iter().map(|k| k.1).max()).unwrap_or(0);
            for key in chord {
                let Some(n) = notes.remove(&key) else { continue };
                let is_near = if n.pitch < MIDDLE {
                    n.pitch - lowest <= 12
                } else {
                    (0..=12).contains(&(top - n.pitch))
                };
                if is_near {
                    let n = crate::note::Note {
                        start: together,
                        duration: (n.start + n.duration - together).max(HALF),
                        ..n
                    };
                    notes.entry((together, n.pitch)).or_insert(n);
                }
            }
        }
        let (bars, silent) = song;
        for &(from, to) in &self.spans {
            let end = if to == i32::MAX {
                let own = bars.iter().map(|b| b.start + b.beats * TICKS).find(|end| *end > from);
                let tune = line.last().map(|n| n.start + n.duration);
                own.max(tune).unwrap_or(from)
            } else {
                to
            };
            notes.retain(|k, _| {
                let struck = if k.1 < MIDDLE { &self.low } else { &self.high };
                k.0 <= from || k.0 >= to || right.contains(k) || to != i32::MAX && struck.contains(&k.0)
            });
            for is_high in [false, true] {
                let own = |k: &&(i32, i32)| (k.1 >= MIDDLE) == is_high;
                let Some(start) = notes.range(..(from + 1, 0)).map(|n| n.0).rfind(own).map(|k| k.0) else {
                    continue;
                };
                let next = notes
                    .range((start + 1, 0)..)
                    .map(|n| n.0)
                    .find(own)
                    .map_or(end, |k| k.0);
                let stops = silent.iter().filter(|s| s.1 != i32::MAX);
                let silence = stops.map(|s| s.0).filter(|at| *at > start);
                let until = silence.fold(next.min(end), i32::min);
                for (_, n) in notes.range_mut((start, 0)..(start + 1, 0)).filter(|n| own(&n.0)) {
                    if !line.iter().any(|m| (m.start, m.pitch) == (n.start, n.pitch)) {
                        n.duration = n.duration.max(until - start);
                    }
                }
            }
        }
    }
}

/// The nearest such tone to a pitch.
pub fn near(tone: i32, pitch: i32) -> i32 {
    pitch + (tone - pitch + 6).rem_euclid(12) - 6
}

/// Seconds between two strokes of one hand that has to go so many semitones.
pub fn needed(semitones: f64) -> f64 {
    const CLOSEST: f64 = 0.14;
    const START: f64 = 0.06;
    const TRAVEL: f64 = 0.007;
    CLOSEST.max(START + TRAVEL * semitones)
}

/// Gives the left hand time to reach the first stroke of each bar from the last one before. `right` are the notes of
/// the tune and between its lines, which can be as low.
pub fn join_bars(
    notes: &mut std::collections::BTreeMap<(i32, i32), crate::note::Note>,
    right: &std::collections::BTreeSet<(i32, i32)>,
    bars: &[crate::note::Bar],
    seconds: f64,
) {
    for bar in bars.iter().skip(1) {
        let low = |k: &&(i32, i32)| k.1 < crate::compose::MIDDLE && !right.contains(k);
        let Some(&(next, goal)) = notes.range((bar.start, 0)..(bar.start + 1, 0)).map(|n| n.0).find(low) else {
            continue;
        };
        let Some(&(at, top)) = notes.range(..(bar.start, 0)).map(|n| n.0).rfind(low) else {
            continue;
        };
        let own = notes.range((at, 0)..=(at, top)).map(|n| n.0).filter(low);
        let group: Vec<i32> = own.map(|k| k.1).collect();
        let goals: Vec<i32> = notes
            .range((next, 0)..(next + 1, 0))
            .map(|n| n.0)
            .filter(low)
            .map(|k| k.1)
            .collect();
        let middle = f64::from(goals.iter().sum::<i32>()) / goals.len() as f64;
        let time = f64::from(next - at) * seconds / f64::from(TICKS);
        let is_close = |pitch: i32| time < needed((f64::from(pitch) - middle).abs());
        if !is_close(group[0]) {
            continue;
        }
        let gone: Vec<_> = group.iter().filter_map(|pitch| notes.remove(&(at, *pitch))).collect();
        // The same note in another octave still leads there.
        let nearer = near(gone[0].pitch, goal);
        let before = notes.range(..(at, 0)).map(|n| n.0).rfind(low);
        let is_reached = before.is_none_or(|(start, pitch)| {
            // Otherwise the leap would only come earlier.
            let time = f64::from(at - start) * seconds / f64::from(TICKS);
            time >= needed(f64::from((nearer - pitch).abs()))
        });
        if gone.len() == 1
            && is_reached
            && !is_close(nearer)
            && BASS.contains(&nearer)
            && !notes.contains_key(&(at, nearer))
        {
            let note = crate::note::Note {
                pitch: nearer,
                ..gone[0]
            };
            notes.insert((at, nearer), note);
        }
    }
}

#[cfg(test)]
mod tests {
    fn bars() -> [crate::note::Bar; 4] {
        [0, 96, 192, 288].map(|start| crate::note::Bar { start, beats: 4 })
    }

    fn note(start: i32, pitch: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration: super::HALF,
            pitch,
            velocity: 80,
            onset: 0.0,
        }
    }

    fn chord() -> crate::lead::ChordSpan {
        crate::lead::ChordSpan {
            start: 0.0,
            end: 16.0,
            tones: vec![0, 4, 7],
            bass: 0,
        }
    }

    /// Beats and pitches of the bass, and beats of the kicks.
    type Played<'a> = (&'a [(f64, i32)], &'a [f64]);

    fn heard(played: [Played<'_>; 4]) -> Vec<Vec<(i32, i32)>> {
        let beats: Vec<f64> = (0..17).map(f64::from).collect();
        let at = |i: usize, beat: f64| 4.0 * i as f64 + beat;
        let each = || played.iter().enumerate();
        let bass = each().flat_map(|(i, (notes, _))| {
            notes.iter().map(move |&(beat, pitch)| crate::quantize::PerformedNote {
                onset: at(i, beat),
                offset: at(i, beat) + 0.4,
                pitch,
                velocity: 80,
            })
        });
        let band = crate::lead::Band {
            bass: bass.collect(),
            kicks: each()
                .flat_map(|(i, (_, kicks))| kicks.iter().map(move |k| at(i, *k)))
                .collect(),
            snares: vec![],
            others: vec![],
        };
        let line = bars().map(|bar| note(bar.start, 72));
        let parts = super::parts(&band, &beats, &bars(), &line, &[(0, 384, &chord())], super::HALF);
        let rows = parts
            .iter()
            .map(|p| p.bass.iter().map(|n| (n.start, n.pitch)).collect());
        rows.collect()
    }

    #[test]
    fn bars_that_return_are_played_alike_unless_the_drums_change_too() {
        let usual: &[(f64, i32)] = &[(0.0, 36), (1.5, 43), (2.0, 36), (3.0, 43)];
        let missed: &[(f64, i32)] = &[(0.5, 41)];
        let fill: &[(f64, i32)] = &[(0.5, 36), (1.0, 40), (2.5, 43), (3.5, 45)];
        let (beat, other): (&[f64], &[f64]) = (&[0.0, 2.0], &[0.5, 1.0, 2.5, 3.5]);
        let found = heard([(usual, beat), (missed, beat), (usual, beat), (usual, beat)]);
        assert!(found.iter().all(|bar| *bar == found[0]), "{found:?}");
        assert_eq!(found[0], [(0, 36), (36, 43), (48, 36), (72, 43)]);
        let found = heard([(usual, beat), (usual, beat), (usual, beat), (fill, other)]);
        assert_eq!(found[3], [(12, 36), (24, 40), (60, 43), (84, 45)]);
    }

    #[test]
    fn the_last_stroke_of_a_bar_leaves_time_to_reach_the_next() {
        let joined = |tune: [(i32, i32); 1], seconds: f64| -> Vec<(i32, i32)> {
            let notes = [note(84, 28), note(96, 52)];
            let mut notes = notes.into_iter().map(|n| ((n.start, n.pitch), n)).collect();
            super::join_bars(&mut notes, &tune.into(), &bars(), seconds);
            notes.into_keys().collect()
        };
        assert_eq!(joined([(0, 72)], 1.0), [(84, 28), (96, 52)]);
        assert_eq!(joined([(0, 72)], 0.3), [(84, 52), (96, 52)]);
        assert_eq!(joined([(0, 72)], 0.2), [(96, 52)]);
        // Nor does a shorter leap help that has to be made earlier.
        let mut notes: std::collections::BTreeMap<_, _> = [note(72, 50), note(84, 55), note(96, 31)]
            .into_iter()
            .map(|n| ((n.start, n.pitch), n))
            .collect();
        super::join_bars(&mut notes, &[(0, 84)].into(), &bars(), 0.3);
        assert_eq!(notes.into_keys().collect::<Vec<_>>(), [(72, 50), (96, 31)]);
        // A low tune is not the left hand's to give up.
        assert_eq!(joined([(84, 28)], 0.2), [(84, 28), (96, 52)]);
    }

    fn kept<const N: usize>(rests: &super::Rests, notes: [(i32, i32, i32); N]) -> Vec<(i32, i32, i32)> {
        let as_note = |(start, pitch, duration)| {
            (
                (start, pitch),
                crate::note::Note {
                    duration,
                    ..note(start, pitch)
                },
            )
        };
        let mut notes = notes.map(as_note).into();
        rests.keep(&mut notes, &[], &Default::default(), (&bars(), &[]));
        notes.values().map(|n| (n.start, n.pitch, n.duration)).collect()
    }

    #[test]
    fn a_chord_rings_through_a_rest_that_begins_in_a_later_bar() {
        let rests = super::Rests {
            spans: vec![(120, 240)],
            ..Default::default()
        };
        let notes = [(0, 64, 96), (120, 48, 24), (240, 64, 24)];
        assert_eq!(kept(&rests, notes), [(0, 64, 240), (120, 48, 120), (240, 64, 24)]);
    }

    #[test]
    fn a_rest_goes_on_where_only_the_singer_turns_the_third() {
        let band = crate::lead::Band {
            kicks: vec![0.0, 12.0],
            ..Default::default()
        };
        let beats: Vec<f64> = (0..17).map(f64::from).collect();
        let found = |next: Vec<i32>| {
            let next = crate::lead::ChordSpan { tones: next, ..chord() };
            let spans = [(0, 144, &chord()), (144, 384, &next)];
            super::rests(&band, &beats, &bars(), &[], &spans, &[], (super::HALF, super::TICKS)).spans
        };
        assert_eq!(found(vec![0, 3, 7]), [(0, 288), (288, i32::MAX)]);
        assert_eq!(found(vec![5, 9, 0]), [(0, 144), (144, 288), (288, i32::MAX)]);
    }

    #[test]
    fn a_broken_chord_that_is_struck_together_ends_as_before() {
        let rests = super::Rests {
            broken: Some((192, 216)),
            ..Default::default()
        };
        let notes = [(192, 48, 96), (216, 55, 72)];
        assert_eq!(kept(&rests, notes), [(216, 48, 72), (216, 55, 72)]);
    }
}
