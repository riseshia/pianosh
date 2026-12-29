//! Split notes between the hands and thin chords to fit a playing level.

pub type HandPair = (Vec<crate::note::Note>, Vec<crate::note::Note>);
pub(crate) type NoteKeys = std::collections::BTreeSet<Key>;
pub(crate) type Key = (i32, i32, i32, i32, u64);

pub(crate) fn key(n: &crate::note::Note) -> Key {
    (
        n.start,
        n.pitch,
        n.duration,
        n.velocity,
        if n.onset == 0.0 { 0 } else { n.onset.to_bits() },
    )
}

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct Tune {
    pub notes: Vec<crate::note::Note>,
    pub spans: Vec<(i32, i32)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub max_span: i32,
    pub max_notes: usize,
    pub stage: usize,
}

pub const LEVELS: [(&str, Level); 3] = [
    (
        "easy",
        Level {
            max_span: 9,
            max_notes: 2,
            stage: 3,
        },
    ),
    (
        "medium",
        Level {
            max_span: 12,
            max_notes: 2,
            stage: 2,
        },
    ),
    (
        "full",
        Level {
            max_span: 16,
            max_notes: 5,
            stage: 0,
        },
    ),
];

#[derive(Clone)]
struct Position {
    held: Vec<crate::note::Note>,
    center: f64,
    last: i32,
}

impl Position {
    fn strike(&mut self, start: i32, notes: &[crate::note::Note], left: bool) -> f64 {
        self.held
            .retain(|n| n.start + n.duration > start + crate::note::TICKS / 8);
        if notes.is_empty() {
            return 0.0;
        }
        let low = notes[0].pitch;
        let high = notes[notes.len() - 1].pitch;
        let mut stretch = f64::from(3 * (high - low - 12).max(0)) + 8.0 * notes.len().saturating_sub(5) as f64;
        if !self.held.is_empty() {
            // Moving fingers under a held note is possible but is what the free hand is for.
            let (bottom, top) = self
                .held
                .iter()
                .fold((low, high), |(a, b), n| (a.min(n.pitch), b.max(n.pitch)));
            stretch += 3.0 + 0.75 * f64::from((top - bottom - 9).max(0));
        }
        let outside = notes
            .iter()
            .map(|n| if left { n.pitch - 64 } else { 57 - n.pitch })
            .map(|d| d.max(0))
            .sum::<i32>() as f64
            / notes.len() as f64;
        let center = notes.iter().map(|n| n.pitch).sum::<i32>() as f64 / notes.len() as f64;
        let travel =
            (center - self.center).abs() / (1.0 + f64::from(start - self.last) / f64::from(crate::note::TICKS));
        self.center = center;
        self.last = start;
        self.held.extend_from_slice(notes);
        stretch + 0.15 * outside + 0.25 * travel
    }
}

pub fn split_hands(notes: &[crate::note::Note], sung: &[crate::note::Note]) -> HandPair {
    let sung: std::collections::BTreeSet<_> = sung.iter().map(key).collect();
    let groups = crate::note::group_by_start(notes);
    let mut states = vec![(
        0.0,
        [48.0, 72.0].map(|center| Position {
            held: vec![],
            center,
            last: 0,
        }),
    )];
    let mut history = Vec::new();
    for (start, group) in &groups {
        let mut next = Vec::new();
        let mut previous = Vec::new();
        for split in 0..=group.len() {
            let (left, right) = group.split_at(split);
            // The right hand should carry the singer's line unless that is truly awkward.
            let penalty = 6.0 * left.iter().filter(|n| sung.contains(&key(n))).count() as f64;
            let (cost, index, hands) = states
                .iter()
                .enumerate()
                .map(|(i, (total, positions))| {
                    let mut hands = positions.clone();
                    let mut cost = total + penalty;
                    cost += hands[0].strike(*start, left, true);
                    cost += hands[1].strike(*start, right, false);
                    cost += 0.5 * (hands[0].center + 3.0 - hands[1].center).max(0.0);
                    (cost, i, hands)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            next.push((cost, hands));
            previous.push(index);
        }
        history.push(previous);
        states = next;
    }
    let mut split = states
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
        .unwrap()
        .0;
    let mut splits = Vec::new();
    for layer in history.iter().rev() {
        splits.push(split);
        split = layer[split];
    }
    let (mut right, mut left) = (vec![], vec![]);
    for ((_, group), split) in groups.iter().zip(splits.into_iter().rev()) {
        left.extend_from_slice(&group[..split]);
        right.extend_from_slice(&group[split..]);
    }
    (right, left)
}

pub fn separate_hands(right: Vec<crate::note::Note>, left: Vec<crate::note::Note>) -> HandPair {
    let lowest: std::collections::BTreeMap<_, _> = crate::note::group_by_start(&right)
        .into_iter()
        .map(|(s, g)| (s, g[0].pitch))
        .collect();
    let mut cleared = vec![];
    for (s, g) in crate::note::group_by_start(&left) {
        let ceiling = lowest.get(&s).copied().unwrap_or(128);
        let mut bass = g[0];
        if bass.pitch >= ceiling {
            // An octave lower keeps the harmony and the rhythm of the attack.
            while bass.pitch >= ceiling {
                bass.pitch -= 12;
            }
            cleared.push(bass);
        } else {
            cleared.extend(g.into_iter().take_while(|n| n.pitch < ceiling));
        }
    }
    (right, cleared)
}

pub(crate) fn fit(
    group: &[crate::note::Note],
    limit: usize,
    max_span: i32,
    anchor: &crate::note::Note,
) -> Vec<crate::note::Note> {
    let mut chosen = vec![*anchor];
    let mut others: Vec<_> = group.iter().filter(|n| !std::ptr::eq(*n, anchor)).collect();
    others.sort_by_key(|n| ((n.pitch - anchor.pitch) % 12 == 0, -n.velocity));
    for n in others {
        if chosen.len() < limit && chosen.iter().all(|m| (m.pitch - n.pitch).abs() <= max_span) {
            chosen.push(*n);
        }
    }
    chosen
}

pub fn melody_notes(right: &[crate::note::Note]) -> Vec<crate::note::Note> {
    let mut melody = Vec::<crate::note::Note>::new();
    for (s, g) in crate::note::group_by_start(right) {
        let top = g[g.len() - 1];
        // With the pedal down every note seems held. Tunes mostly move in small steps.
        if !melody
            .last()
            .is_some_and(|n| s < n.start + n.duration.min(2 * crate::note::TICKS) && n.pitch - top.pitch > 7)
        {
            melody.push(top);
        }
    }
    melody
}

pub fn melody_of(right: &[crate::note::Note], tune: Option<&Tune>) -> Vec<crate::note::Note> {
    let top = melody_notes(right);
    let Some(tune) = tune else { return top };
    let sung: std::collections::BTreeSet<_> = tune.notes.iter().map(key).collect();
    let line: std::collections::BTreeSet<_> = top.iter().map(key).collect();
    let mut melody = std::collections::BTreeMap::new();
    for n in right {
        if sung.contains(&key(n))
            || (line.contains(&key(n)) && !tune.spans.iter().any(|&(a, b)| a <= n.start && n.start < b))
        {
            melody.insert(key(n), *n);
        }
    }
    // The singer's line is incomplete, so give a beat left silent back to the top line.
    let mut known: Vec<_> = melody.values().copied().collect();
    // Of notes struck together the longest comes last, as the one that can still be held.
    known.sort_by_key(|n| (n.start, n.duration));
    for n in top {
        let i = known.partition_point(|m| m.start <= n.start);
        let held = i > 0 && known[i - 1].start + known[i - 1].duration > n.start;
        if n.start % crate::note::TICKS == 0
            && known.get(i).is_none_or(|m| m.start - n.start >= crate::note::TICKS)
            && !held
        {
            melody.insert(key(&n), n);
        }
    }
    melody.into_values().collect()
}
