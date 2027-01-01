const FPS: f64 = 50.0;
const MIN: usize = 13;
const MAX: usize = 75;
const N: usize = MAX - MIN + 1;

#[derive(Debug, serde::Serialize)]
pub struct Grid {
    pub beats: Vec<f64>,
    pub bar_lengths: Vec<i32>,
    pub meter: i32,
    /// Beats that are only supposed, in free playing. They count against a grid.
    #[serde(skip)]
    pub unheard: usize,
}

/// Beats and the first ones of the bars, in seconds, as a network counted them. The bars may have any length.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Counted {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
}

impl Counted {
    /// The beats from the first to the last strike.
    pub(crate) fn grid(&self, strikes: &[f64]) -> Option<Grid> {
        /// A strike this much before a beat belongs to it.
        const EARLY: f64 = 0.05;
        let (first, last) = (strikes.first()? + EARLY, *strikes.last()?);
        let begin = self.beats.partition_point(|b| *b <= first).saturating_sub(1);
        let end = (self.beats.partition_point(|b| *b <= last) + 1).min(self.beats.len());
        let mut beats = self.beats.get(begin..end).filter(|b| b.len() > 1)?.to_vec();
        let mut before = 0;
        while beats[0] > first {
            beats.insert(0, 2.0 * beats[0] - beats[1]);
            before += 1;
        }
        let nearest = |time: f64| {
            let after = self.beats.partition_point(|b| *b < time);
            let is_earlier = |i: &usize| {
                self.beats
                    .get(*i)
                    .is_none_or(|b| b - time > time - self.beats[i.saturating_sub(1)])
            };
            after - usize::from(after > 0 && is_earlier(&after))
        };
        let lines: Vec<usize> = self
            .downbeats
            .iter()
            .map(|d| nearest(*d))
            .filter(|i| (begin..end).contains(i))
            .map(|i| i - begin + before)
            .collect();
        let mut bar_lengths: Vec<i32> = lines.windows(2).map(|w| (w[1] - w[0]) as i32).collect();
        let mut counts = std::collections::BTreeMap::new();
        bar_lengths.iter().for_each(|l| *counts.entry(*l).or_insert(0) += 1);
        let meter = counts.into_iter().max_by_key(|(l, count)| (*count, *l))?.0;
        // The last bar may have been cut off.
        bar_lengths.push(*bar_lengths.last()?);
        let mut upbeat = lines[0] as i32;
        while upbeat > 0 {
            bar_lengths.insert(0, upbeat.min(meter));
            upbeat -= meter;
        }
        Some(Grid {
            beats,
            bar_lengths,
            meter,
            unheard: 0,
        })
    }
}

/// What it costs to play one beat longer or shorter than the one before, by the change as a power of two. In steady
/// playing small changes are cheap and sudden ones are not believed. In free playing any beat may linger.
const STEADY: fn(f64) -> f64 = |change| 300.0 * change.powi(2);
const FREE: fn(f64) -> f64 = |change| 8.0 * change.abs();
/// What a beat without a note costs in free playing, where only the notes say how long the player lingers.
const SILENT: f64 = 4.0;

fn evidence(logits: &[f64], i: usize) -> f64 {
    if i >= logits.len() {
        return 0.0;
    }
    logits[i.saturating_sub(1)..(i + 2).min(logits.len())]
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max)
        .clamp(-4.0, 4.0)
}

/// The beats between the first and the last strike. `cost` is that of a change of length, `silence` that of a beat on
/// which nothing is struck.
fn track_beats(logits: &[f64], strikes: &[f64], bpm: f64, cost: fn(f64) -> f64, silence: f64) -> Vec<f64> {
    let (Some(&start), Some(&end)) = (strikes.first(), strikes.last()) else {
        return vec![];
    };
    let first = (start * FPS) as usize;
    let last = (end * FPS).ceil() as usize;
    let logs: [f64; N] = std::array::from_fn(|i| ((MIN + i) as f64).log2());
    let change: [[f64; N]; N] = logs.map(|a| logs.map(|b| cost(a - b)));
    let prior: [f64; N] = std::array::from_fn(|i| 3.0 * (3000.0 / (MIN + i) as f64 / bpm).log2().powi(2));
    let mut silent = vec![true; last + MAX + 1];
    for strike in strikes {
        let frame = (strike * FPS).round() as usize;
        silent[frame.saturating_sub(1)..frame + 2].fill(false);
    }
    let mut arrival = vec![[0u8; N]; last + MAX + 1];
    let mut leaving = [[f64::NEG_INFINITY; N]; MAX + 1];
    let mut best = f64::NEG_INFINITY;
    let (mut t, mut p) = (last, 0);
    for (frame, row) in arrival.iter_mut().enumerate().skip(first.saturating_sub(MAX)) {
        let hit = evidence(logits, frame) - if silent[frame] { silence } else { 0.0 };
        let score: [f64; N] = std::array::from_fn(|i| {
            let mut s = frame
                .checked_sub(MIN + i)
                .map_or(f64::NEG_INFINITY, |source| leaving[source % (MAX + 1)][i] - prior[i]);
            if frame <= first + 2 {
                s = s.max(0.0);
            }
            s += hit;
            if frame >= last && s > best {
                best = s;
                t = frame;
                p = i;
            }
            s
        });
        for (i, costs) in change.iter().enumerate() {
            let mut value = f64::NEG_INFINITY;
            for j in 0..N {
                let option = score[j] - costs[j];
                if option > value {
                    value = option;
                    row[i] = j as u8;
                }
            }
            leaving[frame % (MAX + 1)][i] = value;
        }
    }
    let mut path = vec![t as f64 / FPS];
    while t > first + 2 {
        t -= MIN + p;
        path.push(t as f64 / FPS);
        p = arrival[t][p] as usize;
    }
    while path.len() > 2 && path[path.len() - 2] <= start + 0.05 {
        path.pop();
    }
    path.reverse();
    path
}

/// How many of the beats change their length in free playing. In steady playing about a third do at most if they may,
/// because the beats are heard on one of two neighbouring frames.
const LINGERING: f64 = 0.4;
/// From fewer changes, which are those of about 30 beats at each of the three speeds, this cannot be told.
const ENOUGH: usize = 100;

/// Whether the player takes the time freely. This is asked of beats that were found without the strikes, which also
/// draw beats to themselves where a steady rhythm goes against the beat.
fn is_free(beats: &[Vec<f64>]) -> bool {
    let changed: Vec<_> = beats
        .iter()
        .flat_map(|b| b.windows(3))
        .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs() * FPS > 0.5)
        .collect();
    let lingering = changed.iter().filter(|c| **c).count();
    changed.len() >= ENOUGH && lingering as f64 > LINGERING * changed.len() as f64
}

/// What a bar of another length costs if all its beats are heard. A few bars in a row that begin on the wrong beat cost
/// less, because the evidence is often as good for the middle of a bar.
const CHANGE: f64 = 40.0;
/// The same with a beat that is not heard. Then it is only counted wrong.
const SLIP: f64 = 8.0;

/// Beats are miscounted more easily in free playing, so there a bar of another length costs half.
fn bars_for(meter: usize, strength: &[f64], heard: &[bool], free: bool) -> (f64, Vec<i32>) {
    let count = strength.len();
    let ease = if free { 0.5 } else { 1.0 };
    let mut total = vec![f64::NEG_INFINITY; count + meter];
    let mut previous = vec![None; total.len()];
    total[..meter].fill(0.0);
    for i in 1..total.len() {
        for length in 2..=(2 * meter - 1).min(i) {
            let j = i - length;
            let is_heard = || heard[(j + 1).min(count)..i.min(count)].iter().all(|h| *h);
            let cost = if length == meter {
                0.0
            } else if is_heard() {
                CHANGE * ease
            } else {
                SLIP * ease
            };
            let value = total[j] - cost;
            if value > total[i] {
                total[i] = value;
                previous[i] = Some(j);
            }
        }
        if i < count {
            total[i] += strength[i];
        }
    }
    // Python adds the first downbeat only after scoring all transitions.
    total[0] += strength[0];
    let mut end = count - 1;
    for i in count..total.len() {
        if total[i] > total[end] {
            end = i;
        }
    }
    let score = total[end];
    let mut lengths = vec![];
    while let Some(j) = previous[end] {
        lengths.push((end - j) as i32);
        end = j;
    }
    if end > 0 {
        lengths.push(end as i32);
    }
    lengths.reverse();
    (score, lengths)
}

fn lay_bars(beats: &[f64], heard: &[bool], logits: &[f64], free: bool) -> (Vec<i32>, i32) {
    let strength: Vec<_> = beats
        .iter()
        .map(|b| evidence(logits, (b * FPS).round_ties_even() as usize))
        .collect();
    let mut result = (vec![], 2);
    let mut best = f64::NEG_INFINITY;
    if !strength.is_empty() {
        for m in 2..=4 {
            let (value, lengths) = bars_for(m, &strength, heard, free);
            if value > best {
                best = value;
                result = (lengths, m as i32);
            }
        }
    }
    result
}

/// Where nobody strikes a beat, the tracker goes on at its own speed and finds one too many or too few. If a bar has
/// another length only by such beats, its time is divided anew. A beat that is heard keeps the bar as it is.
fn recounted(beats: &[f64], lengths: &[i32], meter: i32, heard: &[bool]) -> (Vec<f64>, Vec<i32>) {
    /// How much longer or shorter the beats of the bar may become.
    const RATES: std::ops::RangeInclusive<f64> = 0.75..=4.0 / 3.0;
    let beat = crate::quantize::interval(beats);
    let mut counted = vec![];
    let mut bars = vec![];
    let mut first = 0;
    for (i, &length) in lengths.iter().enumerate() {
        let end = first + length as usize;
        // The first and the last bar may be parts of one.
        if length != meter && i > 0 && end < beats.len() {
            let time = beats[end] - beats[first];
            let full = (time / beat / f64::from(meter)).round().max(1.0) as i32;
            let count = full * meter;
            if heard[first + 1..end].contains(&false) && RATES.contains(&(time / f64::from(count) / beat)) {
                counted.extend((0..count).map(|k| beats[first] + time * f64::from(k) / f64::from(count)));
                bars.extend(std::iter::repeat_n(meter, full as usize));
                first = end;
                continue;
            }
        }
        counted.extend(&beats[first..end.min(beats.len())]);
        bars.push(length);
        first = end;
    }
    counted.extend(beats.iter().skip(first));
    (counted, bars)
}

/// `strikes` are the times at which something is struck, in order.
pub fn candidate_grids(logits: &[f64], downbeats: &[f64], strikes: &[f64]) -> [Grid; 3] {
    let track = |cost, silence| [65.0, 100.0, 160.0].map(|bpm| track_beats(logits, strikes, bpm, cost, silence));
    let free = is_free(&track(FREE, 0.0));
    let tracked = if free { track(FREE, SILENT) } else { track(STEADY, 0.0) };
    tracked.map(|beats| {
        let is_heard = |b: &f64| evidence(logits, (b * FPS).round_ties_even() as usize) >= 0.0;
        let heard: Vec<_> = beats.iter().map(is_heard).collect();
        let (bar_lengths, meter) = lay_bars(&beats, &heard, downbeats, free);
        let (beats, bar_lengths) = recounted(&beats, &bar_lengths, meter, &heard);
        let unheard = if free {
            beats.iter().filter(|b| !is_heard(b)).count()
        } else {
            0
        };
        Grid {
            beats,
            bar_lengths,
            meter,
            unheard,
        }
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn counted_bars_keep_their_lengths() {
        let beats: Vec<f64> = (0..20).map(|i| 0.9 + 0.5 * f64::from(i)).collect();
        let downbeats = [2, 6, 9, 12].map(|i| beats[i]).to_vec();
        let grid = super::Counted { beats, downbeats }
            .grid(&[0.5, 1.4, 8.0])
            .expect("bars");
        // One beat more before the first, for a strike that comes before it.
        assert!((grid.beats[0] - 0.4).abs() < 1e-9);
        assert_eq!(grid.bar_lengths, [3, 4, 3, 3, 3]);
        assert_eq!(grid.meter, 3);
    }

    #[test]
    fn one_bar_line_makes_no_bars() {
        let counted = super::Counted {
            beats: vec![0.0, 0.5, 1.0],
            downbeats: vec![0.0],
        };
        assert!(counted.grid(&[0.0, 1.0]).is_none());
    }
    const LENGTH: usize = 25;

    /// Beats half a second apart, and how clearly each is the first of a bar.
    fn bars(downbeats: &[f64], meter: i32) -> Vec<i32> {
        let place = |values: &[f64]| {
            let mut logits = vec![-6.0; values.len() * LENGTH + 1];
            values.iter().enumerate().for_each(|(i, v)| logits[i * LENGTH] = *v);
            logits
        };
        let end = (downbeats.len() - 1) as f64 * 0.5;
        let beats = place(&vec![6.0; downbeats.len()]);
        let [_, grid, _] = super::candidate_grids(&beats, &place(downbeats), &[0.0, end]);
        assert_eq!(grid.meter, meter);
        grid.bar_lengths
    }

    fn stressed(lengths: &[usize]) -> Vec<f64> {
        let bar = |n: &usize| (0..*n).map(|i| if i == 0 { 5.0 } else { -5.0 }).collect::<Vec<_>>();
        lengths.iter().flat_map(bar).collect()
    }

    #[test]
    fn beats_follow_a_player_who_lingers() {
        // Every fourth beat is held, each time for another while.
        let held = |i: usize| if i % 4 == 3 { 40 + i % 3 } else { 29 + i % 3 };
        let frames: Vec<usize> = (0..60)
            .scan(0, |at, i| Some(std::mem::replace(at, *at + held(i))))
            .collect();
        let strikes: Vec<f64> = frames.iter().map(|f| *f as f64 / super::FPS).collect();
        let mut logits = vec![-6.0; frames[59] + 1];
        frames.iter().for_each(|f| logits[*f] = 3.0);
        let [_, grid, _] = super::candidate_grids(&logits, &logits, &strikes);
        let follows = |beats: &[f64]| {
            beats.len() == strikes.len() && beats.iter().zip(&strikes).all(|(b, s)| (b - s).abs() < 0.03)
        };
        assert!(follows(&grid.beats), "{:?}", grid.beats);
        assert!(!follows(&super::track_beats(
            &logits,
            &strikes,
            100.0,
            super::STEADY,
            0.0
        )));

        let even: Vec<f64> = (0..60).map(|i| f64::from(i) * 0.5).collect();
        let steady = super::track_beats(&[0.0; 1500], &even, 100.0, super::FREE, 0.0);
        assert!(super::is_free(&[strikes.clone(), strikes]) && !super::is_free(&[steady.clone(), steady]));
    }

    #[test]
    fn a_clear_change_of_meter_stays() {
        let song = [vec![4; 10], vec![2], vec![4; 10]].concat();
        assert_eq!(bars(&stressed(&song), 4).iter().position(|b| *b == 2), Some(10));
        assert!(bars(&stressed(&[3; 20]), 3).iter().all(|b| *b == 3));
    }

    #[test]
    fn a_few_stresses_on_the_wrong_beat_do_not_move_the_bars() {
        let mut downbeats = stressed(&[4; 20]);
        for bar in 8..11 {
            downbeats.swap(4 * bar, 4 * bar + 2);
        }
        assert!(bars(&downbeats, 4).iter().all(|b| *b == 4));
    }

    #[test]
    fn a_beat_too_many_that_nobody_strikes_is_taken_back() {
        // The last beat of the second bar is held, and one more was counted in it.
        let beats = [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.45, 3.9, 4.4, 4.9, 5.4, 5.9, 6.4];
        let mut heard = [true; 14];
        let lengths = [4, 5, 4];
        assert_eq!(super::recounted(&beats, &lengths, 4, &heard).1, lengths);
        heard[7] = false;
        let (counted, bars) = super::recounted(&beats, &lengths, 4, &heard);
        assert_eq!(bars, [4, 4, 4]);
        assert_eq!(counted[..5], beats[..5]);
        assert_eq!(counted[8..], beats[9..]);
        assert!((counted[5] - 2.6).abs() < 1e-9, "{counted:?}");
    }
}
