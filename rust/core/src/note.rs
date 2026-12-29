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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Right,
    Left,
}

/// Notes struck together, lowest first, in the order they are played.
pub fn group_by_start(notes: &[crate::note::Note]) -> Vec<(i32, Vec<crate::note::Note>)> {
    let mut groups = std::collections::BTreeMap::<i32, Vec<crate::note::Note>>::new();
    for note in notes {
        groups.entry(note.start).or_default().push(*note);
    }
    for group in groups.values_mut() {
        group.sort_by_key(|n| n.pitch);
    }
    groups.into_iter().collect()
}
