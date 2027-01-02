/// Positions and lengths are counted in this many ticks a beat, which every notated subdivision divides.
pub const TICKS: i32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Note {
    pub start: i32,
    pub duration: i32,
    pub pitch: i32,
    pub velocity: i32,
    /// When it was performed, in seconds.
    pub onset: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Bar {
    pub start: i32,
    pub beats: i32,
}

/// Position and pitch. How long a note is held, and how loud, may differ between arrangements.
pub type Places = std::collections::BTreeSet<(i32, i32)>;

pub fn place(n: &crate::note::Note) -> (i32, i32) {
    (n.start, n.pitch)
}

/// The length that most bars have.
pub fn usual_beats(bars: &[crate::note::Bar]) -> i32 {
    let mut counts = std::collections::BTreeMap::new();
    bars.iter().for_each(|b| *counts.entry(b.beats).or_insert(0) += 1);
    counts.into_iter().max_by_key(|c| (c.1, c.0)).map_or(0, |c| c.0)
}

/// The number of the first bar. A song may begin with a part of a bar, and that is not counted.
pub fn first_number(bars: &[crate::note::Bar]) -> usize {
    usize::from(bars.first().is_none_or(|b| b.beats >= crate::note::usual_beats(bars)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Right,
    Left,
}

/// Notes struck together, lowest first, in the order they are played.
pub fn group_by_start(notes: &[crate::note::Note]) -> Vec<(i32, Vec<crate::note::Note>)> {
    let mut sorted = notes.to_vec();
    sorted.sort_by_key(|n| (n.start, n.pitch));
    let groups = sorted.chunk_by(|a, b| a.start == b.start);
    groups.map(|group| (group[0].start, group.to_vec())).collect()
}

/// Plays nothing in these silences.
pub fn rest(notes: &mut Vec<crate::note::Note>, silences: &[(i32, i32)]) {
    for &(from, to) in silences {
        notes.retain(|n| !(from..to).contains(&n.start));
        for n in notes.iter_mut().filter(|n| n.start < from) {
            n.duration = n.duration.min(from - n.start);
        }
    }
}

/// The right hand and the left one, which has these places.
pub(crate) fn parted(notes: &[crate::note::Note], left: &crate::note::Places) -> crate::arrange::HandPair {
    notes.iter().partition(|n| !left.contains(&crate::note::place(n)))
}

/// Where both hands rest for a beat or more between two notes.
pub fn silences(right: &[crate::note::Note], left: &[crate::note::Note]) -> Vec<(i32, i32)> {
    let mut notes: Vec<_> = right
        .iter()
        .chain(left)
        .map(|n| (n.start, n.start + n.duration))
        .collect();
    notes.sort_unstable();
    let mut until = i32::MAX;
    let mut found = vec![];
    for (start, end) in notes {
        if start.saturating_sub(until) >= TICKS {
            found.push((until, start));
        }
        until = if until == i32::MAX { end } else { until.max(end) };
    }
    found
}
