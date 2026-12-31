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

/// From 0 to 20, with the looking for keys, which the aims in `ease` leave out because no single attack shows it. Songs
/// lie close together, and out of 10 the versions of one would hardly differ.
pub fn difficulty(
    hands: (&[crate::note::Note], &[crate::note::Note]),
    seconds_per_beat: f64,
    duration: f64,
    size: Size,
) -> f64 {
    /// The limits of the model are those of amateurs. The median of classical pieces with the highest published grade
    /// came to this much of them. A rough estimate, good enough to compare versions of the same song.
    const HIGHEST_GRADE: f64 = 1.72;
    const MOST: f64 = 20.0;
    (MOST * hardest_tenth(hands, seconds_per_beat, duration, size, looks) / HIGHEST_GRADE).min(MOST)
}

/// What it takes to find the keys of each attack that the hand cannot reach from the one before.
///
/// Who has to look at the keys cannot look at the score, and a far key is easier to miss, also when there is time. As
/// in Fitts's law, the logarithm of the way counts, in widths of a key.
fn looks(attacks: &[Attack], size: Size) -> Vec<f64> {
    /// Nobody has measured it at the piano. With it, the numbers of classical pieces follow their published grades better,
    /// above all those of hard ones, and slow, far travel stays easier than haste, as a player reported.
    const LOOK: f64 = 0.02;
    let look = |w: &[Attack]| {
        let pitches = || w.iter().flat_map(|a| &a.pitches).copied();
        let (Some(low), Some(high)) = (pitches().min(), pitches().max()) else {
            return 0.0;
        };
        let width = f64::from(crate::playing::place(high) - crate::playing::place(low)) * crate::pose::KEY / 2.0;
        LOOK * (1.0 + (width - size.span).max(0.0) / crate::pose::KEY).log2()
    };
    std::iter::once(0.0).chain(attacks.windows(2).map(look)).collect()
}

/// The effort in the hardest tenth of the time, as in `playing::Effort`, because a piece is as hard as its hard parts.
pub fn effort(
    hands: (&[crate::note::Note], &[crate::note::Note]),
    seconds_per_beat: f64,
    duration: f64,
    size: Size,
) -> f64 {
    hardest_tenth(hands, seconds_per_beat, duration, size, |attacks, _| {
        vec![0.0; attacks.len()]
    })
}

/// Of each window only the hardest attack counts. A mean over the attacks would rise when easy notes are left out. What
/// is on top of that adds up.
fn hardest_tenth(
    (right, left): (&[crate::note::Note], &[crate::note::Note]),
    seconds_per_beat: f64,
    duration: f64,
    size: Size,
    on_top: fn(&[Attack], Size) -> Vec<f64>,
) -> f64 {
    let hands = [(right, crate::note::Hand::Right), (left, crate::note::Hand::Left)].map(|(notes, hand)| {
        let attacks = attacks(notes, seconds_per_beat);
        let grips = crate::playing::play(&attacks, hand, size);
        let efforts: Vec<f64> = grips.iter().map(|g| g.effort.most()).collect();
        let on_top = on_top(&attacks, size);
        (attacks, efforts, on_top)
    });
    let hardest = |start: f64| {
        let mut most: f64 = 0.0;
        let mut added = 0.0;
        for (attacks, efforts, on_top) in &hands {
            let from = attacks.partition_point(|a| a.time < start);
            let to = attacks.partition_point(|a| a.time < start + WINDOW_SECONDS);
            most = efforts[from..to].iter().copied().fold(most, f64::max);
            added += crate::sum::sum(on_top[from..to].iter().copied());
        }
        most + added
    };
    let count = ((duration - WINDOW_SECONDS).max(0.0) / STEP_SECONDS) as usize + 1;
    let mut windows: Vec<f64> = (0..count).map(|i| hardest(i as f64 * STEP_SECONDS)).collect();
    windows.sort_by(|a, b| b.total_cmp(a));
    windows.truncate(windows.len().div_ceil(10));
    crate::sum::sum(windows.iter().copied()) / windows.len() as f64
}

#[cfg(test)]
mod tests {
    /// For notes to and fro, with a beat of half a second.
    fn difficulty(width: i32, ticks: i32, is_left: bool) -> f64 {
        let (base, side) = if is_left { (36, 1) } else { (84, -1) };
        let notes: Vec<_> = (0..384 / ticks)
            .map(|i| crate::note::Note {
                start: i * ticks,
                duration: ticks,
                pitch: base + i % 2 * side * width,
                velocity: 80,
                onset: 0.0,
            })
            .collect();
        let hands: (&[_], &[_]) = if is_left { (&[], &notes) } else { (&notes, &[]) };
        crate::hand::difficulty(hands, 0.5, 8.0, crate::hand::Size::default())
    }

    #[test]
    fn a_farther_jump_is_harder_at_any_tempo_and_a_quicker_one_at_any_width() {
        for is_left in [true, false] {
            for ticks in [12, 24, 48, 96] {
                let by_width = [12, 16, 19, 24, 36].map(|width| difficulty(width, ticks, is_left));
                assert!(by_width.is_sorted_by(|a, b| a < b), "{ticks}: {by_width:?}");
            }
            for width in [16, 19, 24, 36] {
                let by_tempo = [96, 48, 24, 12].map(|ticks| difficulty(width, ticks, is_left));
                assert!(by_tempo.is_sorted_by(|a, b| a < b), "{width}: {by_tempo:?}");
            }
        }
        assert!(difficulty(24, 48, true) < difficulty(12, 12, true));
    }
}
