//! Find the beats and bars of a recording in what a network heard, also where the meter or the tempo changes.
//!
//! The search and its numbers follow `bar_tracker` of SheetSage2-Refined by the network's authors (MIT License,
//! https://huggingface.co/anime-song/SheetSage2-Refined).

/// What the network heard at each frame, as probabilities.
#[derive(Clone, Debug, Default)]
pub struct Heard {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    /// How much later than the middle of its frame a beat is, in frames.
    pub late: Vec<f64>,
    /// How many beats the bar has: one, two …
    pub lengths: Vec<[f64; LONGEST]>,
    /// In how many beats the next bar begins: one, two …
    pub left: Vec<[f64; LONGEST]>,
    /// Which note is the beat: a half, a quarter, an eighth or a sixteenth.
    pub units: Vec<[f64; 4]>,
}

/// Beats in the longest bar.
pub const LONGEST: usize = 16;
/// Frames a second that the network tells of, and steps in each for the search.
const RATE: usize = 25;
const STEPS: usize = 4;
const FPS: usize = RATE * STEPS;
/// Steps before and after a beat in which it may be heard.
const REACH: usize = 4;
const LEAST: f64 = 1e-6;

/// A beat within its bar.
#[derive(Clone, Copy)]
struct Place {
    length: usize,
    beat: usize,
}

impl Place {
    fn is_first(self) -> bool {
        self.beat == 0
    }

    fn is_last(self) -> bool {
        self.beat + 1 == self.length
    }
}

/// Lengths of a bar that are worth a try.
fn lengths(heard: &Heard) -> Vec<usize> {
    /// Of the whole recording, or of some passage.
    const USUAL: f64 = 0.04;
    const PASSAGE: (usize, f64) = (2 * RATE, 0.5);
    /// The search takes time and memory for each.
    const MOST: usize = 5;
    let sums: [f64; LONGEST] = std::array::from_fn(|i| heard.lengths.iter().map(|l| l[i]).sum());
    let most = (1..LONGEST).max_by(|a, b| sums[*a].total_cmp(&sums[*b]));
    let in_a_passage = |i: usize| {
        let mut passages = heard.lengths.windows(PASSAGE.0);
        passages.any(|w| w.iter().map(|l| l[i]).sum::<f64>() >= PASSAGE.1 * PASSAGE.0 as f64)
    };
    let mut found: Vec<_> = (1..LONGEST)
        .filter(|i| Some(*i) == most || sums[*i] >= USUAL * heard.lengths.len() as f64 || in_a_passage(*i))
        .collect();
    found.sort_by(|a, b| sums[*b].total_cmp(&sums[*a]));
    found.truncate(MOST);
    found.sort_unstable();
    found.iter().map(|i| i + 1).collect()
}

/// For each length of a beat how likely the next is so long, with `jumps` also twice or half as long.
fn changes(intervals: &[usize], jumps: bool) -> Vec<Vec<f64>> {
    const STIFFNESS: f64 = 100.0;
    const JUMP: f64 = 0.02;
    let rows = intervals.iter().map(|from| {
        let likely = |to: &usize| {
            let ratio = *to as f64 / *from as f64;
            let near = |r: f64| (-STIFFNESS * (r - 1.0).abs()).exp();
            near(ratio)
                + if jumps {
                    JUMP * (near(2.0 * ratio) + near(ratio / 2.0))
                } else {
                    0.0
                }
        };
        let row: Vec<_> = intervals.iter().map(likely).collect();
        let sum: f64 = row.iter().sum();
        // What is next to impossible still has to be comparable.
        row.iter().map(|l| (l / sum).max(f64::MIN_POSITIVE).ln()).collect()
    });
    rows.collect()
}

/// The best way to each length of a beat from any other.
fn best(from: &[f64], changes: &[Vec<f64>]) -> Vec<(f64, usize)> {
    let mut found = vec![(f64::NEG_INFINITY, 0); from.len()];
    for (i, (score, changes)) in from.iter().zip(changes).enumerate() {
        for (found, change) in found.iter_mut().zip(changes) {
            if score + change > found.0 {
                *found = (score + change, i);
            }
        }
    }
    found
}

/// What is heard around the beats, added up over the steps so far.
struct Around {
    first: Vec<f64>,
    other: Vec<f64>,
}

impl Around {
    fn new(heard: &Heard) -> Self {
        let sum = |evidence: fn(f64, f64) -> f64| {
            let mut sum = 0.0;
            let steps = (0..STEPS * heard.beats.len() - 1).map(|step| {
                let at = |values: &[f64]| {
                    let place = (step as f64 / STEPS as f64 - 0.5).clamp(0.0, values.len() as f64 - 1.0);
                    let next = values[(place as usize + 1).min(values.len() - 1)];
                    let value = values[place as usize] + (next - values[place as usize]) * place.fract();
                    value.clamp(LEAST, 1.0 - LEAST)
                };
                let beat = at(&heard.beats);
                sum += beat.ln() + evidence(at(&heard.downbeats), 1.0) - (1.0 - beat).ln();
                sum
            });
            std::iter::once(0.0).chain(steps).collect()
        };
        Self {
            first: sum(|downbeat, _| downbeat.ln()),
            other: sum(|downbeat, one| (one - downbeat).ln()),
        }
    }

    fn steps(&self) -> usize {
        self.first.len() - 1
    }

    /// Between two steps, as far as they are within the recording.
    fn between(&self, first: bool, from: isize, to: isize) -> f64 {
        let sums = if first { &self.first } else { &self.other };
        let at = |step: isize| sums[step.clamp(0, self.steps() as isize) as usize];
        at(to.max(from)) - at(from)
    }
}

/// Steps at which the beats are, and for each whether it is the first of a bar.
///
/// This is the most likely way through all places of a beat within bars of all lengths and all tempos, as in the bar
/// pointer model of Whiteley, Cemgil and Godsill. None if `is_stopped` says so on the way.
fn search(heard: &Heard, is_stopped: &dyn Fn() -> bool) -> Option<Vec<(usize, bool)>> {
    const TEMPOS: (f64, f64) = (50.0, 440.0);
    const COUNT: usize = 60;
    /// That a bar has another length than the one before.
    const CHANGE: f64 = 0.02;
    let (slow, fast) = TEMPOS;
    let mut intervals: Vec<_> = (0..COUNT)
        .map(|i| 60.0 * FPS as f64 / fast * (fast / slow).powf(i as f64 / (COUNT - 1) as f64))
        .map(|interval| interval.round() as usize)
        .collect();
    intervals.dedup();
    let longest = intervals[intervals.len() - 1];
    let lengths = lengths(heard);
    let places: Vec<_> = lengths
        .iter()
        .flat_map(|length| (0..*length).map(|beat| Place { length: *length, beat }))
        .collect();
    let lasts: Vec<_> = (0..places.len()).filter(|i| places[*i].is_last()).collect();
    let (within, across) = (changes(&intervals, false), changes(&intervals, true));
    let others = (lengths.len() - 1).max(1) as f64;
    let change = |same: bool| match (same, lengths.len()) {
        (true, 1) => 0.0,
        (true, _) => (1.0 - CHANGE).ln(),
        (false, _) => (CHANGE / others).ln(),
    };
    let around = Around::new(heard);
    let steps = around.steps();
    // For each of the last steps, place and interval, the score of a beat that begins there.
    let mut begun = vec![vec![vec![0.0; intervals.len()]; places.len()]; longest];
    // How long the beat before was, and for the first of a bar which length the bar before had. Within a bar its place
    // is clear.
    let mut before = vec![0_u8; steps * places.len() * intervals.len()];
    let mut bars_before = vec![0_u8; steps * lengths.len() * intervals.len()];
    let at = |step: usize, place: usize, interval: usize| (step * places.len() + place) * intervals.len() + interval;
    let bar_at = |step: usize, length: usize, interval: usize| {
        let length = lengths.partition_point(|l| *l < length);
        (step * lengths.len() + length) * intervals.len() + interval
    };
    for step in 0..steps {
        if step.is_multiple_of(FPS) && is_stopped() {
            return None;
        }
        let now = step as isize;
        let ends: Vec<Vec<f64>> = places
            .iter()
            .enumerate()
            .map(|(p, place)| {
                let next = around.between(place.is_last(), now - REACH as isize, now);
                let ends = intervals.iter().enumerate().map(|(i, interval)| {
                    let from = now - *interval as isize;
                    let score = usize::try_from(from).map_or(0.0, |from| begun[from % longest][p][i]);
                    score + around.between(place.is_first(), from, from + REACH as isize + 1) + next
                });
                ends.collect()
            })
            .collect();
        let bar_ends: Vec<_> = lasts.iter().map(|p| best(&ends[*p], &across)).collect();
        let frame = step / STEPS;
        let log = |likely: f64| likely.max(LEAST).ln();
        for (p, place) in places.iter().enumerate() {
            let ways: Vec<_> = if place.is_first() {
                let from = |i: usize| {
                    let scores = lengths.iter().zip(&bar_ends).enumerate().map(|(bar, (length, ends))| {
                        let (score, before) = ends[i];
                        (score + change(*length == place.length), before, bar)
                    });
                    let (score, interval, bar) = scores.max_by(|a, b| a.0.total_cmp(&b.0))?;
                    bars_before[bar_at(step, place.length, i)] = bar as u8;
                    Some((score, interval))
                };
                (0..intervals.len()).filter_map(from).collect()
            } else {
                best(&ends[p - 1], &within)
            };
            let mut evidence = log(heard.left[frame][place.length - place.beat - 1]);
            if place.is_first() {
                evidence += log(heard.lengths[frame][place.length - 1]);
            }
            for (i, (score, way)) in ways.into_iter().enumerate() {
                begun[step % longest][p][i] = score + evidence;
                before[at(step, p, i)] = way as u8;
            }
        }
    }
    // The recording may end at any time within a beat.
    let mut end = (f64::NEG_INFINITY, 0, 0, 0);
    for (p, place) in places.iter().enumerate() {
        for (i, interval) in intervals.iter().enumerate() {
            for since in 1..=*interval {
                let from = steps as isize - since as isize;
                let reach = REACH as isize;
                let next = from + *interval as isize - reach;
                let score = usize::try_from(from).map_or(0.0, |from| begun[from % longest][p][i])
                    + around.between(place.is_first(), from, from + reach + 1)
                    + around.between(place.is_last(), next, steps as isize);
                if score > end.0 {
                    end = (score, from, p, i);
                }
            }
        }
    }
    let (_, mut step, mut place, mut interval) = end;
    let mut found = vec![];
    while let Ok(from) = usize::try_from(step) {
        found.push((from, places[place].is_first()));
        let way = usize::from(before[at(from, place, interval)]);
        place = if places[place].is_first() {
            lasts[usize::from(bars_before[bar_at(from, places[place].length, interval)])]
        } else {
            place - 1
        };
        interval = way;
        step -= intervals[interval] as isize;
    }
    found.reverse();
    Some(found)
}

/// The frames around a time.
fn near(frames: usize, time: f64) -> std::ops::Range<usize> {
    let frame = (time * RATE as f64) as usize;
    frame.saturating_sub(1).min(frames)..(frame + 2).min(frames)
}

/// When exactly a beat is that was found at `time`.
fn exactly(heard: &Heard, time: f64) -> f64 {
    const FURTHEST: f64 = 0.06;
    let frames = near(heard.beats.len(), time);
    let Some(frame) = frames.rev().max_by(|a, b| heard.beats[*a].total_cmp(&heard.beats[*b])) else {
        return time;
    };
    let exact = (frame as f64 + 0.5 + heard.late[frame].clamp(-1.5, 1.5)) / RATE as f64;
    if (exact - time).abs() <= FURTHEST { exact } else { time }
}

/// Whether the bars can be believed. Much of what has no band has no clear bars for the network.
fn is_sure(heard: &Heard, beats: &[(f64, bool)], bars: &[Vec<f64>]) -> bool {
    /// By how much more likely a bar begins at its first beat than at the others. Pop played on a piano is at 0.8 or more.
    const SURE: f64 = 0.75;
    /// Where most beats are eighths or halves, for a score is written in quarters.
    const OTHERS: f64 = 0.2;
    let mean = |first: bool| {
        let times = beats.iter().filter(|b| b.1 == first).map(|b| b.0);
        let likely = times.map(|t| {
            heard.downbeats[near(heard.downbeats.len(), t)]
                .iter()
                .copied()
                .fold(0.0, f64::max)
        });
        let (sum, count) = likely.fold((0.0, 0.0), |(sum, count), l| (sum + l, count + 1.0));
        if count > 0.0 { sum / count } else { 0.0 }
    };
    let is_in_quarters = |bar: &&Vec<f64>| {
        let frame = |time: f64| ((time * RATE as f64) as usize).min(heard.units.len());
        let sums = heard.units[frame(bar[0])..frame(bar[bar.len() - 1])].iter();
        let sums = sums.fold([0.0; 4], |sums, unit| std::array::from_fn(|i| sums[i] + unit[i]));
        sums.iter().all(|s| *s <= sums[1])
    };
    let others = bars.len() - bars.iter().filter(is_in_quarters).count();
    mean(true) - mean(false) >= SURE && others as f64 <= OTHERS * bars.len() as f64
}

/// How the beats of a bar are counted.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Twice as many.
    Double,
    Same,
    /// Every other one.
    Half,
}

/// How to count each bar, so that there is one way for one tempo. The network counts half or double in some passages,
/// though the tempo stays. Each bar has its beats and the first of the next.
fn ways(bars: &[Vec<f64>]) -> Vec<Way> {
    /// Of a bar that is counted in another way.
    const CHANGE: f64 = 0.015;
    /// A tempo this far from the one before, as a power of two, has nothing to do with it.
    const FAR: f64 = 0.3;
    const WAYS: [(Way, f64); 3] = [(Way::Double, -1.0), (Way::Same, 0.0), (Way::Half, 1.0)];
    let size = |bar: &Vec<f64>| ((bar[bar.len() - 1] - bar[0]) / (bar.len() - 1) as f64).log2();
    let sizes: Vec<_> = bars.iter().map(size).collect();
    let mut costs = WAYS.map(|(_, way)| CHANGE * way.abs());
    let mut before = vec![];
    for pair in sizes.windows(2) {
        let found: [(f64, usize); 3] = WAYS.map(|(_, way)| {
            let from = |j: usize| costs[j] + ((pair[1] + way - pair[0] - WAYS[j].1).abs() / FAR).min(1.0);
            let best = (0..3).map(|j| (from(j), j)).min_by(|a, b| a.0.total_cmp(&b.0));
            let (cost, j) = best.unwrap_or((f64::INFINITY, 0));
            (cost + CHANGE * way.abs(), j)
        });
        costs = found.map(|f| f.0);
        before.push(found.map(|f| f.1));
    }
    let mut way = (0..3).min_by(|a, b| costs[*a].total_cmp(&costs[*b])).unwrap_or(1);
    let mut found = vec![WAYS[way].0];
    for before in before.iter().rev() {
        way = before[way];
        found.push(WAYS[way].0);
    }
    found.reverse();
    found
}

/// The bars of a passage with every other beat. None if that leaves half a beat.
fn halved(bars: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let mut found = vec![];
    let mut rest = bars;
    while let [bar, after @ ..] = rest {
        let count = bar.len() - 1;
        let next = after
            .first()
            .filter(|next| next.len() == bar.len() || (count % 2 == 1 && next.len().is_multiple_of(2)));
        let mut beats = bar[..count].to_vec();
        if let Some(next) = next {
            beats.extend(&next[..next.len() - 1]);
        }
        if !beats.len().is_multiple_of(2) {
            return None;
        }
        found.push(beats.into_iter().step_by(2).collect());
        rest = &after[usize::from(next.is_some())..];
    }
    Some(found)
}

fn doubled(beats: &[f64]) -> Vec<f64> {
    let between = beats.windows(2).flat_map(|b| [b[0], f64::midpoint(b[0], b[1])]);
    between.chain(beats.last().copied()).collect()
}

/// Whether beats so far apart still need what was done to the bar next to them, which has this interval now. The search
/// may have changed the tempo just there.
fn needs(way: Way, interval: f64, wanted: f64) -> bool {
    let far = (interval / wanted).log2();
    match way {
        Way::Double => far > 0.5,
        Way::Same => false,
        Way::Half => far < -0.5,
    }
}

/// Beats and bar lines, counted in one way for one tempo. What is before the first and after the last whole bar is
/// counted like the bar next to it.
fn levelled(beats: &[f64], lines: &[usize]) -> crate::beats::Counted {
    let bars: Vec<_> = lines.windows(2).map(|w| beats[w[0]..=w[1]].to_vec()).collect();
    let ways = ways(&bars);
    let mut found = vec![];
    let mut start = 0;
    for passage in ways.chunk_by(|a, b| a == b) {
        let bars = &bars[start..start + passage.len()];
        start += passage.len();
        let whole = || bars.iter().map(|bar| bar[..bar.len() - 1].to_vec()).collect();
        let level: Vec<_> = match passage[0] {
            Way::Double => {
                let halves = bars.iter().flat_map(|bar| {
                    let fine = doubled(bar);
                    let count = bar.len() - 1;
                    [fine[..count].to_vec(), fine[count..2 * count].to_vec()]
                });
                halves.collect()
            }
            Way::Half => halved(bars).unwrap_or_else(whole),
            Way::Same => whole(),
        };
        found.extend(level);
    }
    let mut upbeat = beats[..=lines[0]].to_vec();
    let mut rest = beats[lines[lines.len() - 1]..].to_vec();
    let mut downbeats: Vec<_> = found.iter().map(|bar| bar[0]).collect();
    downbeats.extend(rest.first());
    let interval = |bar: usize| (downbeats[bar + 1] - downbeats[bar]) / found[bar].len() as f64;
    let last = found.len() - 1;
    let (at_first, at_last) = (interval(0), interval(last));
    if let [.., before, line] = upbeat[..]
        && needs(ways[0], line - before, at_first)
    {
        upbeat = match ways[0] {
            Way::Double => doubled(&upbeat),
            _ => upbeat.into_iter().rev().step_by(2).rev().collect(),
        };
    }
    upbeat.pop();
    let way = ways[ways.len() - 1];
    if let [line, after, ..] = rest[..]
        && needs(way, after - line, at_last)
    {
        if way == Way::Double {
            rest = doubled(&rest);
            // What was one bar is two now.
            downbeats.extend(rest.get(found[last].len()));
        } else {
            rest = rest.into_iter().step_by(2).collect();
        }
    }
    crate::beats::Counted {
        beats: [upbeat, found.concat(), rest].concat(),
        downbeats,
    }
}

/// The beats and bars of a recording with these strikes, if they can be believed and `is_stopped` does not end the search.
pub fn count(heard: &Heard, strikes: &[f64], is_stopped: &dyn Fn() -> bool) -> Option<crate::beats::Counted> {
    /// Seconds before the first strike and after the last one that may belong to the music.
    const EDGE: f64 = 0.1;
    if heard.beats.len() < 2 {
        return None;
    }
    let (start, end) = strikes
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), s| (a.min(*s), b.max(*s)));
    let played = start - EDGE..=end + EDGE;
    let beats: Vec<_> = search(heard, is_stopped)?
        .into_iter()
        .map(|(step, is_first)| (exactly(heard, step as f64 / FPS as f64), is_first))
        .map(|(time, is_first)| (time, is_first && played.contains(&time)))
        .collect();
    let lines: Vec<_> = (0..beats.len()).filter(|i| beats[*i].1).collect();
    let bars: Vec<Vec<_>> = lines
        .windows(2)
        .map(|w| beats[w[0]..=w[1]].iter().map(|b| b.0).collect())
        .collect();
    let heard_beats: Vec<_> = beats.iter().copied().filter(|b| played.contains(&b.0)).collect();
    if bars.is_empty() || !is_sure(heard, &heard_beats, &bars) {
        return None;
    }
    let times: Vec<_> = beats.iter().map(|b| b.0).collect();
    Some(levelled(&times, &lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the network would hear of bars with so many beats of so many seconds.
    fn heard(bars: &[(usize, f64)], unit: usize) -> Heard {
        let seconds: f64 = bars.iter().map(|(beats, interval)| *beats as f64 * interval).sum();
        let frames = (seconds * RATE as f64) as usize + RATE;
        let mut heard = Heard {
            beats: vec![0.01; frames],
            downbeats: vec![0.01; frames],
            late: vec![0.0; frames],
            lengths: vec![[0.01; LONGEST]; frames],
            left: vec![[0.01; LONGEST]; frames],
            units: vec![[0.01; 4]; frames],
        };
        let mut time = 0.0;
        for (beats, interval) in bars {
            for beat in 0..*beats {
                let frame = (time * RATE as f64) as usize;
                for (frame, likely) in [(frame.saturating_sub(1), 0.6), (frame + 1, 0.6), (frame, 0.95)] {
                    heard.beats[frame] = likely;
                    heard.downbeats[frame] = if beat == 0 { likely } else { 0.01 };
                }
                heard.late[frame] = time * RATE as f64 - frame as f64 - 0.5;
                time += interval;
                for frame in frame..(time * RATE as f64) as usize {
                    heard.lengths[frame][beats - 1] = 0.9;
                    heard.left[frame][beats - beat - 1] = 0.9;
                    heard.units[frame][unit] = 0.9;
                }
            }
        }
        heard
    }

    fn lines(bars: &[(usize, f64)]) -> Vec<f64> {
        let ends = bars.iter().scan(0.0, |time, (beats, interval)| {
            *time += *beats as f64 * interval;
            Some(*time)
        });
        std::iter::once(0.0).chain(ends).take(bars.len()).collect()
    }

    fn strikes(bars: &[(usize, f64)]) -> [f64; 2] {
        let lines = lines(bars);
        [0.0, lines[lines.len() - 1]]
    }

    fn assert_close(found: &[f64], expected: &[f64]) {
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for (f, e) in found.iter().zip(expected) {
            assert!((f - e).abs() < 0.02, "{f} instead of {e}");
        }
    }

    #[test]
    fn another_meter_and_another_tempo_are_followed() {
        let bars = [vec![(4, 0.5); 8], vec![(3, 0.42); 8], vec![(3, 0.6); 8]].concat();
        let found = count(&heard(&bars, 1), &strikes(&bars), &|| false).expect("clear bars");
        assert_close(&found.downbeats, &lines(&bars));
    }

    #[test]
    fn a_passage_counted_twice_as_fast_is_counted_like_the_rest() {
        let bars = [vec![(4, 0.6); 8], vec![(4, 0.3); 6], vec![(4, 0.6); 8]].concat();
        let found = count(&heard(&bars, 1), &strikes(&bars), &|| false).expect("clear bars");
        assert_close(&found.downbeats, &lines(&[(4, 0.6); 19]));
    }

    #[test]
    fn a_passage_counted_half_as_fast_is_counted_like_the_rest() {
        let bars = [vec![(4, 0.4); 12], vec![(4, 0.8); 3], vec![(4, 0.4); 12]].concat();
        let found = count(&heard(&bars, 1), &strikes(&bars), &|| false).expect("clear bars");
        assert_close(&found.downbeats, &lines(&[(4, 0.4); 30]));
    }

    fn beats(bars: &[(usize, f64)]) -> (Vec<f64>, Vec<usize>) {
        let (mut beats, mut lines) = (vec![], vec![]);
        for ((count, interval), line) in bars.iter().zip(super::tests::lines(bars)) {
            lines.push(beats.len());
            beats.extend((0..*count).map(|beat| line + beat as f64 * interval));
        }
        (beats, lines)
    }

    #[test]
    fn the_end_is_counted_like_the_bar_before_it() {
        let fast_end = [vec![(4, 0.6); 10], vec![(4, 0.3); 5]].concat();
        let found = count(&heard(&fast_end, 1), &strikes(&fast_end), &|| false).expect("clear bars");
        let end: Vec<_> = found.beats.into_iter().filter(|b| *b > 28.5).take(2).collect();
        assert_close(&end, &[28.8, 29.4]);

        let (beats, mut lines) = beats(&[vec![(4, 0.6); 3], vec![(4, 0.3); 10]].concat());
        // The music begins with an upbeat.
        lines.remove(0);
        let found = levelled(&beats, &lines);
        assert_close(&found.beats, &(0..64).map(|i| 0.3 * f64::from(i)).collect::<Vec<_>>());
    }

    #[test]
    fn what_cannot_be_halved_stays_as_it_is() {
        let three = [vec![(3, 0.6); 10], vec![(3, 0.3); 3], vec![(3, 0.6); 10]].concat();
        let (beats, lines) = beats(&three);
        let found = levelled(&beats, &lines);
        assert_close(&found.beats, &beats);
        assert_eq!(found.downbeats.len(), lines.len());
    }

    #[test]
    fn two_odd_bars_become_one() {
        let bars = [vec![(4, 0.6); 10], vec![(3, 0.3), (5, 0.3)], vec![(4, 0.6); 10]].concat();
        let (beats, lines) = beats(&bars);
        assert_close(
            &levelled(&beats, &lines).downbeats,
            &super::tests::lines(&[(4, 0.6); 21]),
        );
    }

    #[test]
    fn the_search_can_be_stopped() {
        assert!(search(&heard(&[(4, 0.5); 8], 1), &|| true).is_none());
    }

    #[test]
    fn bars_that_are_not_clear_are_not_believed() {
        let bars = [(4, 0.5); 16];
        let mut vague = heard(&bars, 1);
        vague.downbeats.iter_mut().for_each(|d| *d = d.min(0.6));
        assert!(count(&vague, &strikes(&bars), &|| false).is_none());
    }

    #[test]
    fn bars_counted_in_eighths_are_not_taken() {
        let bars = [(6, 0.3); 16];
        assert!(count(&heard(&bars, 2), &strikes(&bars), &|| false).is_none());
    }

    #[test]
    fn silence_has_no_bars() {
        assert!(count(&Heard::default(), &[], &|| false).is_none());
        assert!(count(&heard(&[(4, 0.5); 4], 1), &[], &|| false).is_none());
    }
}
