//! Let the tune come through without a player who can strike the notes of one hand, or the two hands, unlike each other.
//!
//! A chord under the tune is only softer than it if some fingers of a hand hold back, which is hard. With fewer notes
//! the accompaniment is softer by itself.

const OCTAVE: i32 = 12;
/// The velocity of the accompaniment is at most this share of that of the tune, which is 4 dB.
const LESS: f64 = 0.79;

/// How much is left out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Thinner {
    /// Only tones that sound in another octave as well.
    Doubled,
    /// All that the harmony can do without.
    Spare,
}

/// Leaves out notes that are struck together with the tune. The bass, every attack of either hand and the tone that
/// makes a chord major or minor stay. What remains may be struck with more force, as it is as loud as before then.
pub fn thinner(
    right: &[crate::note::Note],
    left: &[crate::note::Note],
    bars: &[crate::note::Bar],
    sung: &[crate::note::Note],
    how: Thinner,
) -> crate::arrange::HandPair {
    let keys: crate::arrange::NoteKeys = sung.iter().map(crate::arrange::key).collect();
    let is_sung = |n: &crate::note::Note| keys.contains(&crate::arrange::key(n));
    let line: std::collections::BTreeMap<i32, i32> = sung.iter().map(|n| (n.start, n.velocity)).collect();
    let chords: Vec<_> = bars
        .iter()
        .flat_map(|&bar| crate::restyle::harmony(right, left, bar))
        .collect();
    let chord_at = |tick: i32| {
        let next = chords.partition_point(|c| c.start <= tick);
        next.checked_sub(1).map(|i| &chords[i]).filter(|c| tick < c.end)
    };
    let sounding = |hand: &[crate::note::Note], tick: i32| -> Vec<crate::note::Note> {
        hand.iter()
            .filter(|n| n.start <= tick && n.start + n.duration > tick)
            .copied()
            .collect()
    };
    let mut above = vec![];
    for (start, group) in crate::note::group_by_start(right) {
        if !group.iter().any(is_sung) {
            above.extend(group);
            continue;
        }
        // A long note dies away on a piano, and then the chord is what is heard.
        let is_long = group.iter().any(|n| is_sung(n) && n.duration >= 2 * crate::note::TICKS);
        let mut others: Vec<i32> = sounding(left, start).iter().map(|n| n.pitch % OCTAVE).collect();
        others.extend(group.iter().filter(|n| is_sung(n)).map(|n| n.pitch % OCTAVE));
        for n in group {
            let tone = n.pitch % OCTAVE;
            let is_needed = match how {
                Thinner::Doubled => true,
                Thinner::Spare if is_long => true,
                Thinner::Spare => chord_at(start).is_some_and(|c| {
                    let is_played = left
                        .iter()
                        .any(|m| m.pitch % OCTAVE == tone && m.start < c.end && m.start + m.duration > c.start);
                    is_third(c, tone) && !is_played
                }),
            };
            if is_sung(&n) || is_needed && !others.contains(&tone) {
                others.push(tone);
                above.push(n);
            }
        }
    }
    let mut below = vec![];
    for (start, mut group) in crate::note::group_by_start(left) {
        let is_under_tune = sounding(right, start).iter().any(is_sung);
        if is_under_tune && how == Thinner::Spare && !group.iter().any(is_sung) {
            group.sort_by_key(|n| n.pitch);
            let mut kept: Vec<crate::note::Note> = vec![];
            for n in &group {
                if !kept.iter().any(|k| (k.pitch - n.pitch) % OCTAVE == 0) {
                    kept.push(*n);
                }
            }
            // The fifth says the least about a chord, but at the bottom it may be the bass.
            if let Some(c) = chord_at(start) {
                let is_over_bass = left.iter().any(|m| {
                    m.start >= c.start && m.start < start && m.pitch < kept[0].pitch && m.pitch % OCTAVE == c.chord[0]
                });
                let fifth = kept.iter().position(|n| (n.pitch - c.chord[0]).rem_euclid(OCTAVE) == 7);
                if let Some(i) = fifth
                    && (kept.len() > 2 && i > 0 || kept.len() > 1 && is_over_bass)
                {
                    kept.remove(i);
                }
            }
            group = kept;
        }
        below.extend(group);
    }
    let before = loudness(right, left, &is_sung);
    let after = loudness(&above, &below, &is_sung);
    for n in above.iter_mut().chain(&mut below).filter(|n| !is_sung(n)) {
        let Some(tune) = line.range(..=n.start).next_back().map(|(_, v)| *v) else {
            continue;
        };
        let louder = (before[&n.start] / after[&n.start]).powf(0.25);
        let most = (LESS * f64::from(tune)).max(f64::from(n.velocity));
        n.velocity = (f64::from(n.velocity) * louder).min(most).round() as i32;
    }
    crate::arrange::separate_hands(above, below)
}

/// Of all that is struck at a time besides the tune. A piano is as loud as the square of the velocity, and notes add up
/// by the square of that.
fn loudness(
    right: &[crate::note::Note],
    left: &[crate::note::Note],
    is_sung: &impl Fn(&crate::note::Note) -> bool,
) -> std::collections::BTreeMap<i32, f64> {
    let mut result = std::collections::BTreeMap::new();
    for n in right.iter().chain(left).filter(|n| !is_sung(n)) {
        *result.entry(n.start).or_insert(0.0) += f64::from(n.velocity).powi(4);
    }
    result
}

fn is_third(chord: &crate::restyle::Change, tone: i32) -> bool {
    matches!((tone - chord.chord[0]).rem_euclid(OCTAVE), 3 | 4)
}

#[cfg(test)]
mod tests {
    use super::{Thinner, thinner};

    fn note(start: i32, pitch: i32, velocity: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration: crate::note::TICKS,
            pitch,
            velocity,
            onset: 0.0,
        }
    }

    fn pitches(notes: &[crate::note::Note]) -> Vec<i32> {
        let mut result: Vec<_> = notes.iter().map(|n| n.pitch).collect();
        result.sort_unstable();
        result
    }

    /// G over a chord of C with an octave below it.
    fn chord(low: &[i32]) -> (Vec<crate::note::Note>, Vec<crate::note::Note>, Vec<crate::note::Note>) {
        let right = vec![note(0, 60, 60), note(0, 64, 60), note(0, 67, 96)];
        let left = low.iter().map(|p| note(0, *p, 60)).collect();
        (right, left, vec![note(0, 67, 96)])
    }

    const BAR: [crate::note::Bar; 1] = [crate::note::Bar { start: 0, beats: 4 }];

    #[test]
    fn a_tone_is_struck_once_under_the_tune() {
        let (right, left, sung) = chord(&[36, 48]);
        let hands = thinner(&right, &left, &BAR, &sung, Thinner::Doubled);
        assert_eq!((pitches(&hands.0), pitches(&hands.1)), (vec![64, 67], vec![36, 48]));
    }

    #[test]
    fn the_third_and_the_bass_stay() {
        let (right, left, sung) = chord(&[36, 48]);
        let hands = thinner(&right, &left, &BAR, &sung, Thinner::Spare);
        assert_eq!((pitches(&hands.0), pitches(&hands.1)), (vec![64, 67], vec![36]));
        let (right, left, sung) = chord(&[36, 52]);
        let hands = thinner(&right, &left, &BAR, &sung, Thinner::Spare);
        assert_eq!((pitches(&hands.0), pitches(&hands.1)), (vec![67], vec![36, 52]));
    }

    #[test]
    fn what_remains_is_as_loud_as_all_was_but_below_the_tune() {
        let (right, left, sung) = chord(&[36, 48]);
        let hands = thinner(&right, &left, &BAR, &sung, Thinner::Spare);
        // Two of four notes, each by half as much energy again.
        assert_eq!(hands.1[0].velocity, 71);
        let loud: Vec<_> = left.iter().map(|n| crate::note::Note { velocity: 74, ..*n }).collect();
        let hands = thinner(&right, &loud, &BAR, &sung, Thinner::Spare);
        assert_eq!(hands.1[0].velocity, 76);
    }

    #[test]
    fn a_figure_loses_the_fifth_but_no_attack() {
        let tick = crate::note::TICKS;
        let sung = vec![crate::note::Note {
            duration: 2 * tick,
            ..note(0, 72, 96)
        }];
        let left = [note(0, 36, 60), note(tick, 43, 60), note(tick, 52, 60)];
        let hands = thinner(&sung, &left, &BAR, &sung, Thinner::Spare);
        assert_eq!(pitches(&hands.1), vec![36, 52]);
    }

    #[test]
    fn a_third_that_the_figure_plays_later_is_not_needed_under_the_tune() {
        let (right, _, sung) = chord(&[]);
        let left = [note(0, 36, 60), note(crate::note::TICKS, 52, 60)];
        let hands = thinner(&right, &left, &BAR, &sung, Thinner::Spare);
        assert_eq!(pitches(&hands.0), vec![67]);
    }

    #[test]
    fn chords_beside_the_tune_are_kept() {
        let (right, left, _) = chord(&[36, 48]);
        let hands = thinner(&right, &left, &BAR, &[], Thinner::Spare);
        assert_eq!((pitches(&hands.0), pitches(&hands.1)), (vec![60, 64, 67], vec![36, 48]));
    }
}
