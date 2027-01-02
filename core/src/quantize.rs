const TICKS: i32 = crate::note::TICKS;
const GAP: f64 = 0.035;
const SNAP: f64 = 0.05;
const OPTIONS: [(i32, f64); 6] = [(1, 0.0), (2, 0.3), (4, 0.8), (3, 1.2), (6, 2.0), (8, 4.0)];

#[derive(Clone, Copy, Debug, serde::Deserialize, serde::Serialize)]
pub struct PerformedNote {
    pub onset: f64,
    pub offset: f64,
    pub pitch: i32,
    pub velocity: i32,
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct Transcription {
    pub notes: Vec<PerformedNote>,
    pub beat_logits: Vec<f64>,
    pub downbeat_logits: Vec<f64>,
    /// Beats and bars that were found already. Without them they are sought in the logits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted: Option<crate::beats::Counted>,
}

#[derive(Debug, serde::Serialize)]
pub struct Quantized {
    pub notes: Vec<crate::note::Note>,
    /// As in `Song`.
    #[serde(skip)]
    pub easier: Option<[Vec<crate::note::Note>; 2]>,
    /// As in `Song`.
    #[serde(skip)]
    pub easy_left: Option<crate::note::Places>,
    /// As in `Song`.
    #[serde(skip)]
    pub stops: Vec<(i32, i32)>,
    /// As in `Song`, but measured from the usual tempo.
    #[serde(skip)]
    pub slowing: Vec<(i32, f64)>,
    pub bars: Vec<crate::note::Bar>,
    pub meter: i32,
    pub beats: Vec<f64>,
}

// NumPy sums contiguous arrays in eight lanes, splitting large blocks on lane boundaries.
pub(crate) fn pairwise<T: Copy + Default + std::ops::Add<Output = T>>(values: &[T]) -> T {
    if values.len() < 8 {
        return values.iter().fold(T::default(), |sum, &v| sum + v);
    }
    if values.len() > 128 {
        let mid = values.len() / 16 * 8;
        return pairwise(&values[..mid]) + pairwise(&values[mid..]);
    }
    let mut lanes = [T::default(); 8];
    let (chunks, tail) = values.as_chunks::<8>();
    for chunk in chunks {
        for i in 0..8 {
            lanes[i] = lanes[i] + chunk[i];
        }
    }
    let [a, b, c, d, e, f, g, h] = lanes;
    let sum = ((a + b) + (c + d)) + ((e + f) + (g + h));
    tail.iter().fold(sum, |s, &v| s + v)
}

pub(crate) fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.is_empty() {
        f64::NAN
    } else if values.len().is_multiple_of(2) {
        (values[mid - 1] + values[mid]) / 2.0
    } else {
        values[mid]
    }
}

pub(crate) fn interval(beats: &[f64]) -> f64 {
    median(beats.windows(2).map(|w| w[1] - w[0]).collect())
}

pub(crate) fn ticks(time: f64, beats: &[f64]) -> f64 {
    let i = beats.partition_point(|&b| b <= time);
    if i == 0 {
        return 0.0;
    }
    let mut index = (i - 1) as f64;
    if i < beats.len() {
        index += (1.0 / (beats[i] - beats[i - 1])) * (time - beats[i - 1]);
    }
    index * TICKS as f64
}

/// The bar whose start is nearest, or none if the end of the last one is nearer.
pub(crate) fn nearest_bar(time: f64, beats: &[f64], bars: &[crate::note::Bar]) -> Option<usize> {
    let last = bars.last()?;
    let place = ticks(time, beats);
    let starts = bars.iter().map(|b| b.start).chain([last.start + last.beats * TICKS]);
    let distances: Vec<f64> = starts.map(|s| (f64::from(s) - place).abs()).collect();
    Some(argmin(&distances)).filter(|i| *i < bars.len())
}

fn argmin(values: &[f64]) -> usize {
    let mut best = 0;
    for i in 1..values.len() {
        if values[i] < values[best] {
            best = i;
        }
    }
    best
}

fn assign_slots(phases: &[f64], length: f64, parts: i32) -> (f64, Vec<i32>) {
    if phases.is_empty() {
        return (0.0, vec![]);
    }
    let sigma = 0.02_f64.hypot(0.06 * length);
    let fit = |phase: f64, k: usize| ((phase - k as f64 / parts as f64) * length / sigma).powi(2) / 2.0;
    let mut total: Vec<_> = (0..=parts).map(|k| fit(phases[0], k as usize)).collect();
    let mut back = vec![];
    for w in phases.windows(2) {
        let penalty = (((w[1] - w[0]) * length) / 0.04).powi(2) / 2.0;
        let mut pointers = [0; 9];
        let mut later = f64::INFINITY;
        let mut origin = 0;
        for (k, v) in total.iter_mut().enumerate() {
            let old = *v;
            let same = old + penalty;
            pointers[k] = if same <= later { k } else { origin };
            *v = same.min(later) + fit(w[1], k);
            if old < later {
                later = old;
                origin = k;
            }
        }
        back.push(pointers);
    }
    let mut slot = argmin(&total);
    let cost = total[slot];
    let mut path = vec![slot as i32];
    for row in back.iter().rev() {
        slot = row[slot];
        path.push(slot as i32);
    }
    path.reverse();
    (cost, path)
}

pub fn place_attacks(beats: &[f64], onsets: &[f64]) -> (Vec<i32>, Vec<i32>, f64) {
    let mut totals = [0.0; 6];
    let mut back = vec![];
    let mut assigned = vec![];
    let mut groups = vec![vec![]; beats.len()];
    for &o in onsets {
        let beat = beats.partition_point(|b| b - GAP / 2.0 <= o).saturating_sub(1);
        if beat + 1 < beats.len() {
            groups[beat].push((o - beats[beat]) / (beats[beat + 1] - beats[beat]));
        }
    }
    for (w, phases) in beats.windows(2).zip(groups) {
        let mut pointers = [0; 6];
        let mut slots = Vec::new();
        let next = std::array::from_fn(|i| {
            let (parts, complexity) = OPTIONS[i];
            let (cost, path) = assign_slots(&phases, w[1] - w[0], parts);
            slots.push(path);
            let switch: [f64; 6] = std::array::from_fn(|j| totals[j] + if i == j { 0.0 } else { 2.5 });
            pointers[i] = argmin(&switch);
            switch[pointers[i]] + (complexity + cost)
        });
        totals = next;
        back.push(pointers);
        assigned.push(slots);
    }
    let mut choice = argmin(&totals);
    let cost = totals[choice];
    let mut path = vec![0; back.len()];
    for i in (0..back.len()).rev() {
        path[i] = choice;
        choice = back[i][choice];
    }
    let mut positions = vec![];
    let mut parts = vec![];
    for (i, j) in path.into_iter().enumerate() {
        let count = OPTIONS[j].0;
        parts.push(count);
        positions.extend(assigned[i][j].iter().map(|s| i as i32 * TICKS + s * TICKS / count));
    }
    (positions, parts, cost)
}

fn snapped(grid: &crate::beats::Grid, onsets: &[f64]) -> Option<Vec<f64>> {
    let mut beats = grid.beats.clone();
    let end = onsets.last()? + GAP + SNAP;
    while *beats.last()? <= end {
        let [.., a, b] = beats.as_slice() else { return None };
        if b <= a {
            return None;
        }
        beats.push(2.0 * b - a);
    }
    for i in 0..beats.len() {
        let nearest = *onsets
            .iter()
            .min_by(|a, b| (**a - beats[i]).abs().total_cmp(&(**b - beats[i]).abs()))?;
        if (nearest - beats[i]).abs() <= SNAP && (i == 0 || nearest - beats[i - 1] > 0.1) {
            beats[i] = nearest;
        }
    }
    Some(beats)
}

pub fn quantize(input: &Transcription) -> Option<Quantized> {
    let mut notes = input.notes.clone();
    notes.sort_by(|a, b| a.onset.total_cmp(&b.onset));
    let strikes: Vec<_> = notes.iter().map(|n| n.onset).collect();
    let grids = match input.counted.as_ref().and_then(|c| c.grid(&strikes)) {
        Some(counted) => vec![counted],
        None => crate::beats::candidate_grids(&input.beat_logits, &input.downbeat_logits, &strikes).into(),
    };
    let mut groups: Vec<Vec<PerformedNote>> = vec![];
    for n in notes {
        if let Some(g) = groups.last_mut()
            && n.onset - g[0].onset <= GAP
        {
            g.push(n);
        } else {
            groups.push(vec![n]);
        }
    }
    let times: Vec<_> = groups
        .iter()
        .map(|g| pairwise(&g.iter().map(|n| n.onset).collect::<Vec<_>>()) / g.len() as f64)
        .collect();
    let mut best = f64::INFINITY;
    let mut chosen = None;
    for grid in grids {
        let beats = snapped(&grid, &times)?;
        let cost = place_attacks(&beats, &times).2 + 0.5 * beats.len() as f64 + grid.unheard as f64;
        if cost < best {
            chosen = Some(grid);
            best = cost;
        }
    }
    let grid = chosen?;
    let onsets: Vec<_> = groups.iter().map(|g| g[0].onset).collect();
    let beats = snapped(&grid, &onsets)?;
    let mut bars = vec![];
    let mut start = 0;
    for length in grid.bar_lengths.into_iter().chain(std::iter::repeat(grid.meter)) {
        bars.push(crate::note::Bar { start, beats: length });
        start += length * TICKS;
        if start >= (beats.len() as i32 - 1) * TICKS {
            break;
        }
    }
    let (positions, parts, _) = place_attacks(&beats, &times);
    if positions.len() != groups.len() || parts.is_empty() {
        return None;
    }
    let last_tick = parts.len() as i32 * TICKS;
    let mut result = std::collections::BTreeMap::new();
    for (group, start) in groups.into_iter().zip(positions) {
        for n in group {
            let i = beats
                .partition_point(|&t| t <= n.offset)
                .saturating_sub(1)
                .min(parts.len() - 1);
            let phase = (n.offset - beats[i]) / (beats[i + 1] - beats[i]);
            let end = i as i32 * TICKS + (phase * parts[i] as f64).round_ties_even() as i32 * (TICKS / parts[i]);
            let duration = end.clamp(start + TICKS / 8, last_tick.max(start + TICKS)) - start;
            let candidate = crate::note::Note {
                start,
                duration,
                pitch: n.pitch,
                velocity: n.velocity,
                onset: n.onset,
            };
            let known = result.entry((start, n.pitch)).or_insert(candidate);
            if duration > known.duration {
                *known = candidate;
            }
        }
    }
    Some(Quantized {
        easier: None,
        easy_left: None,
        stops: vec![],
        slowing: vec![],
        notes: result.into_values().collect(),
        bars,
        meter: grid.meter,
        beats,
    })
}

pub fn in_common_time(mut q: Quantized) -> Quantized {
    if q.meter != 2 {
        return q;
    }
    q.meter = 4;
    if 120.0 / interval(&q.beats) <= 220.0 {
        q.beats = q
            .beats
            .windows(2)
            .flat_map(|w| [w[0], (w[0] + w[1]) / 2.0])
            .chain(q.beats.last().copied())
            .collect();
        for n in &mut q.notes {
            n.start *= 2;
            n.duration *= 2;
        }
        for b in &mut q.bars {
            b.start *= 2;
            b.beats *= 2;
        }
    } else {
        let mut paired: Vec<crate::note::Bar> = vec![];
        for b in q.bars {
            if let Some(prev) = paired.last_mut()
                && prev.beats == 2
                && b.beats == 2
            {
                prev.beats = 4;
            } else {
                paired.push(b);
            }
        }
        q.bars = paired;
    }
    q
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_begins_near_the_end_of_the_last_bar_is_in_none() {
        let beats: Vec<f64> = (0..13).map(f64::from).collect();
        let bars = [0, 96].map(|start| crate::note::Bar { start, beats: 4 });
        let nearest = |time| super::nearest_bar(time, &beats, &bars);
        assert_eq!([0.5, 3.5, 5.5].map(nearest), [Some(0), Some(1), Some(1)]);
        assert_eq!([6.5, 8.0, 11.0].map(nearest), [None, None, None]);
    }
}
