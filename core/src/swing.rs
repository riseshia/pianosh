//! Whether sixteenths are played long and short in turn.

/// Where the second sixteenth of a pair begins when both are as long.
pub const STRAIGHT: f64 = 0.5;
/// Halfway from there to the two to one of a triplet, less is a matter of touch.
const LEAST: f64 = 0.58;
const MOST: f64 = 0.75;
/// In seconds. Musicians hardly ever play the short note of a pair faster (Friberg and Sundstrom, 2002), however fast
/// the song is. What seems to be shorter is an eighth that was found late.
const SHORTEST: f64 = 0.1;
/// Fewer strokes between the eighths, or fewer of them in one place, prove nothing.
const ENOUGH: usize = 24;
const AGREEING: f64 = 0.7;

/// Distance on a circle of length one, with its sign.
fn apart(a: f64, b: f64) -> f64 {
    (a - b + 0.5).rem_euclid(1.0) - 0.5
}

/// The values around the place where most of them are.
fn cluster(values: &[f64], places: impl Iterator<Item = f64>, reach: f64) -> Vec<f64> {
    let near = |place: f64| {
        values
            .iter()
            .copied()
            .filter(|v| apart(*v, place).abs() < reach)
            .collect::<Vec<_>>()
    };
    places.map(near).max_by_key(Vec::len).unwrap_or_default()
}

fn middle(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// Share of an eighth after which its second sixteenth begins, judged by the strokes of the bass.
pub fn swing(beats: &[f64], strokes: &[f64]) -> f64 {
    let places: Vec<f64> = strokes
        .iter()
        .filter(|t| beats.first().is_some_and(|b| b <= t) && beats.last().is_some_and(|b| *t < b))
        .map(|t| (2.0 * crate::quantize::ticks(*t, beats) / f64::from(crate::note::TICKS)).rem_euclid(1.0))
        .collect();
    // Strokes are all found a little late, by the same time.
    let on_eighths = cluster(&places, (-8..=14).map(|i| f64::from(i) / 48.0), 0.08);
    if on_eighths.is_empty() {
        return STRAIGHT;
    }
    let late = middle(on_eighths.iter().map(|p| apart(*p, 0.0)).collect());
    let between: Vec<f64> = places
        .iter()
        .map(|p| (p - late).rem_euclid(1.0))
        .filter(|p| (0.3..0.85).contains(p))
        .collect();
    let together = cluster(&between, (30..=85).map(|i| f64::from(i) / 100.0), 0.12);
    if together.len() < ENOUGH || (together.len() as f64) < AGREEING * between.len() as f64 {
        return STRAIGHT;
    }
    let found = middle(together);
    let short = (1.0 - found) * crate::quantize::interval(beats) / 2.0;
    if found < LEAST || short < SHORTEST {
        STRAIGHT
    } else {
        found.min(MOST)
    }
}

/// Position in the beat's own ticks at which a written position is played.
pub fn played(position: i32, swing: f64) -> f64 {
    let eighth = crate::note::TICKS / 2;
    let share = f64::from(position.rem_euclid(eighth)) / f64::from(eighth);
    let moved = if share <= 0.5 {
        2.0 * share * swing
    } else {
        1.0 - 2.0 * (1.0 - share) * (1.0 - swing)
    };
    f64::from(position - position.rem_euclid(eighth)) + moved * f64::from(eighth)
}

#[cfg(test)]
mod tests {
    /// Strokes on every eighth and at `share` of each, 30 ms late.
    fn strokes(share: f64) -> (Vec<f64>, Vec<f64>) {
        let beats: Vec<f64> = (0..65).map(|i| f64::from(i) * 0.66).collect();
        let strokes = (0..128).flat_map(|i| [f64::from(i), f64::from(i) + share].map(|e| e * 0.33 + 0.03));
        (beats, strokes.collect())
    }

    #[test]
    fn swing_is_heard_and_straight_playing_is_not_taken_for_it() {
        for (share, expected) in [(0.5, 0.5), (0.54, 0.5), (0.64, 0.64), (0.667, 0.667)] {
            let (beats, strokes) = strokes(share);
            assert!((super::swing(&beats, &strokes) - expected).abs() < 0.01, "{share}");
        }
        let (beats, _) = strokes(0.5);
        // Triplets fall on both sides of the middle.
        let triplets: Vec<f64> = (0..192).map(|i| f64::from(i) * 0.22 + 0.03).collect();
        for other in [vec![], beats.clone(), triplets] {
            assert!((super::swing(&beats, &other) - super::STRAIGHT).abs() < 1e-9);
        }
    }

    #[test]
    fn a_fast_song_with_a_late_bass_is_straight() {
        let beats: Vec<f64> = (0..200).map(|i| f64::from(i) * 0.31).collect();
        // Eighths that are found up to 50 ms late.
        let late = |i: i32| f64::from(i) * 0.155 + 0.01 * f64::from(i * 7 % 6) - if i % 3 == 0 { 0.04 } else { 0.0 };
        let strokes: Vec<f64> = (1..390).map(late).collect();
        assert!((super::swing(&beats, &strokes) - super::STRAIGHT).abs() < 1e-9);
    }

    #[test]
    fn only_what_is_between_the_eighths_moves() {
        let played: Vec<f64> = [0, 6, 12, 18, 24]
            .iter()
            .map(|p| super::played(*p, 2.0 / 3.0))
            .collect();
        assert_eq!(played, [0.0, 8.0, 12.0, 20.0, 24.0]);
        assert!((super::played(7, 0.5) - 7.0).abs() < 1e-9);
    }
}
