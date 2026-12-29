//! How hard a piece is for a pair of hands.

/// The player's hand.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Size {
    /// From the tip of the thumb to that of the little finger of the spread hand, in centimetres.
    pub span: f64,
}

impl Size {
    pub const SPANS: std::ops::RangeInclusive<f64> = 14.0..=28.0;
}

impl Default for Size {
    fn default() -> Self {
        Self { span: 20.0 }
    }
}

/// Notes one hand strikes together.
#[derive(Clone, Debug)]
pub struct Attack {
    /// In seconds.
    pub time: f64,
    /// When the last of them ends.
    pub end: f64,
    pub pitches: Vec<i32>,
}

const WINDOW_SECONDS: f64 = 2.0;
const STEP_SECONDS: f64 = 0.25;

pub fn attacks(notes: &[crate::note::Note], seconds_per_beat: f64) -> Vec<Attack> {
    crate::note::group_by_start(notes)
        .into_iter()
        .map(|(start, group)| Attack {
            time: f64::from(start) * seconds_per_beat / f64::from(crate::note::TICKS),
            end: f64::from(group.iter().map(|n| n.start + n.duration).max().unwrap_or(start)) * seconds_per_beat
                / f64::from(crate::note::TICKS),
            pitches: group.iter().map(|n| n.pitch).collect(),
        })
        .collect()
}

/// From 0 to 20. Songs lie close together, and out of 10 the versions of one would hardly differ.
pub fn difficulty(
    hands: (&[crate::note::Note], &[crate::note::Note]),
    seconds_per_beat: f64,
    duration: f64,
    size: Size,
) -> f64 {
    /// The limits of the model are those of amateurs. A professional tremolo came to this much of them.
    const PROFESSIONAL: f64 = 1.36;
    const MOST: f64 = 20.0;
    (MOST * crate::hand::effort(hands, seconds_per_beat, duration, size) / PROFESSIONAL).min(MOST)
}

/// The effort in the hardest tenth of the time, as in `playing::Effort`, because a piece is as hard as its hard parts.
///
/// Of each window only the hardest attack counts. A mean over the attacks would rise when easy notes are left out.
pub fn effort(
    (right, left): (&[crate::note::Note], &[crate::note::Note]),
    seconds_per_beat: f64,
    duration: f64,
    size: Size,
) -> f64 {
    let hands = [(right, crate::note::Hand::Right), (left, crate::note::Hand::Left)].map(|(notes, hand)| {
        let attacks = attacks(notes, seconds_per_beat);
        let grips = crate::playing::play(&attacks, hand, size);
        let efforts: Vec<f64> = grips.iter().map(|g| g.effort.most()).collect();
        (attacks, efforts)
    });
    let hardest = |start: f64| {
        hands
            .iter()
            .flat_map(|(attacks, efforts)| {
                let from = attacks.partition_point(|a| a.time < start);
                let to = attacks.partition_point(|a| a.time < start + WINDOW_SECONDS);
                efforts[from..to].iter().copied()
            })
            .fold(0.0, f64::max)
    };
    let count = ((duration - WINDOW_SECONDS).max(0.0) / STEP_SECONDS) as usize + 1;
    let mut windows: Vec<f64> = (0..count).map(|i| hardest(i as f64 * STEP_SECONDS)).collect();
    windows.sort_by(|a, b| b.total_cmp(a));
    windows.truncate(windows.len().div_ceil(10));
    crate::sum::sum(windows.iter().copied()) / windows.len() as f64
}
