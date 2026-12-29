const FPS: f64 = 50.0;
const MIN: usize = 13;
const MAX: usize = 75;
const N: usize = MAX - MIN + 1;

#[derive(Debug, serde::Serialize)]
pub struct Grid {
    pub beats: Vec<f64>,
    pub bar_lengths: Vec<i32>,
    pub meter: i32,
}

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

pub fn track_beats(logits: &[f64], start: f64, end: f64, bpm: f64) -> Vec<f64> {
    let first = (start * FPS) as usize;
    let last = (end * FPS).ceil() as usize;
    let logs: [f64; N] = std::array::from_fn(|i| ((MIN + i) as f64).log2());
    let change: [[f64; N]; N] = logs.map(|a| logs.map(|b| 300.0 * (a - b).powi(2)));
    let prior: [f64; N] = std::array::from_fn(|i| 3.0 * (3000.0 / (MIN + i) as f64 / bpm).log2().powi(2));
    let mut arrival = vec![[0u8; N]; last + MAX + 1];
    let mut leaving = [[f64::NEG_INFINITY; N]; MAX + 1];
    let mut best = f64::NEG_INFINITY;
    let (mut t, mut p) = (last, 0);
    for (frame, row) in arrival.iter_mut().enumerate().skip(first.saturating_sub(MAX)) {
        let hit = evidence(logits, frame);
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

fn bars_for(meter: usize, strength: &[f64]) -> (f64, Vec<i32>) {
    let count = strength.len();
    let mut total = vec![f64::NEG_INFINITY; count + meter];
    let mut previous = vec![None; total.len()];
    total[..meter].fill(0.0);
    for i in 1..total.len() {
        for length in 2..=(2 * meter - 1).min(i) {
            let j = i - length;
            let value = total[j] - if length == meter { 0.0 } else { 8.0 };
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

pub fn lay_bars(beats: &[f64], logits: &[f64]) -> (Vec<i32>, i32) {
    let strength: Vec<_> = beats
        .iter()
        .map(|b| evidence(logits, (b * FPS).round_ties_even() as usize))
        .collect();
    let mut result = (vec![], 2);
    let mut best = f64::NEG_INFINITY;
    if !strength.is_empty() {
        for m in 2..=4 {
            let (value, lengths) = bars_for(m, &strength);
            if value > best {
                best = value;
                result = (lengths, m as i32);
            }
        }
    }
    result
}

pub fn candidate_grids(logits: &[f64], downbeats: &[f64], start: f64, end: f64) -> [Grid; 3] {
    [65.0, 100.0, 160.0].map(|bpm| {
        let beats = track_beats(logits, start, end, bpm);
        let (bar_lengths, meter) = lay_bars(&beats, downbeats);
        Grid {
            beats,
            bar_lengths,
            meter,
        }
    })
}
