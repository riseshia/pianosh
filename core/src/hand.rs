//! How hard something is for a pair of hands: how far they have to open, and whether there is time to get to the next
//! keys. The easiest way to play a hand's notes is searched for, with the hand's place on the keyboard and the fingers
//! that strike.
//!
//! Only the spans between fingers are measured values. The other numbers are estimates until players have judged them.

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

/// The widest grip that lies comfortably in the hand, in semitones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach(pub f64);

impl From<Size> for Reach {
    fn from(size: Size) -> Self {
        /// Seven white keys of 23.5 mm.
        const OCTAVE: f64 = 16.45;
        // A player whose hand spans 20 cm can just strike an octave, so a semitone less is comfortable.
        Self(11.0 + (size.span - 20.0) * 12.0 / OCTAVE)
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

/// What makes an attack hard, each in the same unit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strain {
    /// Opening the hand.
    pub grip: f64,
    /// Getting there in time.
    pub leap: f64,
    /// The same or a weak finger again too soon.
    pub fingers: f64,
}

impl Strain {
    pub fn total(&self) -> f64 {
        EACH + self.grip + self.leap + self.fingers
    }
}

const EACH: f64 = 0.5;
/// White keys from the middle finger to each finger of a resting hand.
const OFFSETS: [f64; 5] = [-2.5, -1.0, 0.0, 1.0, 2.0];
/// White keys that the hand gives way without moving.
const SLACK: f64 = 0.75;
const LONGEST: f64 = 20.0;
/// A finger that turns under or over keeps the hand on its way.
const TURNING: f64 = 0.35;
const WINDOW_SECONDS: f64 = 2.0;
const STEP_SECONDS: f64 = 0.25;

/// White keys from the lowest C, with the black ones halfway.
fn place(pitch: i32) -> f64 {
    const PLACES: [f64; 12] = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0];
    f64::from(7 * pitch.div_euclid(12)) + PLACES[pitch.rem_euclid(12) as usize]
}

fn is_black(pitch: i32) -> bool {
    matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

struct Shape {
    /// From the thumb. The left hand is mirrored, so that both open to the right.
    fingers: Vec<usize>,
    /// Where the middle finger rests.
    center: f64,
    grip: f64,
}

struct Moment {
    time: f64,
    places: Vec<f64>,
    shapes: Vec<Shape>,
}

fn moment(attack: &Attack, hand: crate::note::Hand, reach: Reach) -> Moment {
    let mut pitches = attack.pitches.clone();
    pitches.sort_unstable();
    pitches.dedup();
    if hand == crate::note::Hand::Left {
        pitches.reverse();
    }
    let side = if hand == crate::note::Hand::Left { -1.0 } else { 1.0 };
    let places: Vec<f64> = pitches.iter().map(|p| side * place(*p)).collect();
    let span = (pitches[pitches.len() - 1] - pitches[0]).abs();
    let beyond = (f64::from(span) - reach.0).max(0.0);
    let shapes = crate::difficulty::finger_choices(pitches.len().min(5))
        .into_iter()
        .map(|fingers| {
            let mut grip: f64 = 0.0;
            for i in 0..fingers.len() {
                for j in i + 1..fingers.len() {
                    let between = f64::from((pitches[j] - pitches[i]).abs());
                    grip = grip.max(crate::difficulty::grip_cost(fingers[i], fingers[j], between, reach.0));
                }
            }
            if fingers.len() > 1 {
                let black = |i: usize| is_black(pitches[i]);
                let inner_white = (0..fingers.len()).any(|i| matches!(fingers[i], 2..=4) && !black(i));
                let outer_black = (0..fingers.len()).any(|i| matches!(fingers[i], 1 | 5) && black(i));
                grip += if inner_white && outer_black { 0.4 } else { 0.0 };
            }
            let mut centers: Vec<f64> = fingers.iter().zip(&places).map(|(f, x)| x - OFFSETS[f - 1]).collect();
            centers.sort_by(f64::total_cmp);
            Shape {
                center: (centers[(centers.len() - 1) / 2] + centers[centers.len() / 2]) / 2.0,
                fingers,
                grip: grip + 2.0 * beyond * beyond,
            }
        })
        .collect();
    Moment {
        time: attack.time,
        places,
        shapes,
    }
}

/// Seconds that a hand needs to travel this many white keys and land.
fn travel_seconds(distance: f64) -> f64 {
    0.045 + 0.065 * (1.0 + distance / 0.7).log2()
}

/// Whether one finger passes the thumb, or the thumb a finger, as in a scale.
fn turns(from: (&Shape, &Moment), to: (&Shape, &Moment)) -> bool {
    let ([a], [b]) = (from.0.fingers.as_slice(), to.0.fingers.as_slice()) else {
        return false;
    };
    let step = to.1.places[0] - from.1.places[0];
    (*b == 1 && matches!(a, 2..=4) && step > 0.0 && step <= 3.0)
        || (*a == 1 && matches!(b, 2..=4) && (-3.0..0.0).contains(&step))
}

fn going(from: (&Shape, &Moment), to: (&Shape, &Moment)) -> (f64, f64) {
    let seconds = (to.1.time - from.1.time).max(0.02);
    let late = |needed: f64, margin: f64| (needed / seconds - margin).max(0.0);
    let mut distance = ((to.0.center - from.0.center).abs() - SLACK).max(0.0);
    if turns(from, to) {
        distance *= TURNING;
    }
    let mut leap = 0.04 * distance;
    if distance > 0.0 {
        leap += 6.0 * late(travel_seconds(distance), 0.75).powi(2);
    }
    let mut fingers: f64 = 0.0;
    for (a, x) in from.0.fingers.iter().zip(&from.1.places) {
        for (b, y) in to.0.fingers.iter().zip(&to.1.places) {
            if a == b {
                fingers = fingers.max(3.0 * late(if x == y { 0.14 } else { 0.18 }, 1.0).powi(2));
            } else if from.0.fingers.len() == 1 && to.0.fingers.len() == 1 && a.min(b) >= &3 && a.abs_diff(*b) == 1 {
                fingers = fingers.max(0.6 * late(0.18, 1.0));
            }
        }
    }
    (leap.min(LONGEST), fingers.min(LONGEST))
}

/// The strain of each attack in the easiest way to play them all.
pub fn play(attacks: &[Attack], hand: crate::note::Hand, reach: Reach) -> Vec<Strain> {
    let moments: Vec<Moment> = attacks.iter().map(|a| moment(a, hand, reach)).collect();
    let Some(first) = moments.first() else {
        return vec![];
    };
    let mut totals: Vec<f64> = first.shapes.iter().map(|s| s.grip).collect();
    let mut back = Vec::with_capacity(moments.len());
    for pair in moments.windows(2) {
        let mut pointers = vec![];
        let next = pair[1].shapes.iter().map(|shape| {
            let mut best = (f64::INFINITY, 0);
            for (i, (before, total)) in pair[0].shapes.iter().zip(&totals).enumerate() {
                if *total >= best.0 {
                    continue;
                }
                let (leap, fingers) = going((before, &pair[0]), (shape, &pair[1]));
                if total + leap + fingers < best.0 {
                    best = (total + leap + fingers, i);
                }
            }
            pointers.push(best.1);
            best.0 + shape.grip
        });
        totals = next.collect();
        back.push(pointers);
    }
    let mut path = vec![crate::difficulty::cheapest(&totals)];
    for pointers in back.iter().rev() {
        path.push(pointers[path[path.len() - 1]]);
    }
    path.reverse();
    (0..path.len())
        .map(|i| {
            let shape = &moments[i].shapes[path[i]];
            let (leap, fingers) = if i == 0 {
                (0.0, 0.0)
            } else {
                going(
                    (&moments[i - 1].shapes[path[i - 1]], &moments[i - 1]),
                    (shape, &moments[i]),
                )
            };
            Strain {
                grip: shape.grip,
                leap,
                fingers,
            }
        })
        .collect()
}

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

/// How close the hands come to their limit in the hardest tenth of the time, because a piece is as hard as its hard
/// parts. 10 is the limit.
///
/// Of each window only the hardest attack counts. A mean over the attacks would rise when easy notes are left out.
pub fn difficulty(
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
    10.0 * crate::sum::sum(windows.iter().copied()) / windows.len() as f64
}

#[cfg(test)]
mod tests {
    use super::{Attack, Reach, play};

    fn strain(attacks: &[(f64, &[i32])], reach: f64) -> f64 {
        let attacks: Vec<Attack> = attacks
            .iter()
            .map(|(time, pitches)| Attack {
                time: *time,
                end: *time,
                pitches: pitches.to_vec(),
            })
            .collect();
        play(&attacks, crate::note::Hand::Left, Reach(reach))
            .iter()
            .map(super::Strain::total)
            .sum()
    }

    #[test]
    fn a_third_note_within_the_hand_costs_next_to_nothing() {
        let (two, three) = (strain(&[(0.0, &[48, 55])], 11.0), strain(&[(0.0, &[48, 52, 55])], 11.0));
        assert!(three - two < 0.3, "{two} {three}");
        assert!(strain(&[(0.0, &[48, 60])], 11.0) > three + 1.5);
    }

    #[test]
    fn an_octave_is_easy_for_a_large_hand() {
        let octave: &[(f64, &[i32])] = &[(0.0, &[48, 60])];
        assert!(strain(octave, 9.0) > strain(octave, 11.0) && strain(octave, 11.0) > strain(octave, 14.0));
        assert!(strain(octave, 14.0) < 1.0);
    }

    #[test]
    fn a_leap_is_hard_only_in_a_hurry() {
        let leap = |seconds: f64| strain(&[(0.0, &[36]), (seconds, &[58])], 11.0);
        assert!(leap(0.17) > leap(1.0) + 4.0);
        assert!(leap(1.0) < 2.0);
    }

    #[test]
    fn a_scale_is_no_row_of_leaps() {
        let pitches = [48, 50, 52, 53, 55, 57, 59, 60];
        let scale: Vec<(f64, &[i32])> = pitches
            .iter()
            .enumerate()
            .map(|(i, p)| (i as f64 * 0.15, std::slice::from_ref(p)))
            .collect();
        assert!(strain(&scale, 11.0) < 1.6 * pitches.len() as f64);
    }
}
