//! The hand on the keys: where the wrist and the fingertips are for a grip, and how close that brings the joints to
//! their limits.
//!
//! Bone lengths and joint limits are means of published measurements. How the hand rests is an estimate. Lengths are in
//! centimetres, angles in degrees unless noted.

/// Of a white key.
pub const KEY: f64 = 2.35;
/// More than this is out of reach: 1 is the limit, and the search for a pose is not exact.
pub const REACHED: f64 = 1.03;
/// Places to the side of its natural one from which the hand can play a grip.
pub const PLACES: [f64; 5] = [-5.0, -2.5, 0.0, 2.5, 5.0];

/// Knuckles of a right hand from the wrist: to the right, away from the player, up. The left hand is its mirror image.
const KNUCKLES: [[f64; 3]; 5] = [
    [-2.1, 2.4, -0.8],
    [-2.5, 9.1, 0.0],
    [0.0, 9.2, 0.2],
    [2.2, 8.5, 0.0],
    [4.1, 7.8, -0.3],
];
/// The thumb with its metacarpal, the other fingers without (Buryanov & Kotiuk 2010).
const BONES: [[f64; 3]; 5] = [
    [4.62, 3.16, 2.74],
    [3.98, 2.24, 1.97],
    [4.46, 2.63, 2.14],
    [4.14, 2.57, 2.13],
    [3.27, 1.81, 1.97],
];
/// How far the last joint bends with the middle one (Mentzel et al. 2011). The thumb has a joint less.
const LAST_JOINT: [f64; 5] = [0.0, 0.77, 0.75, 0.75, 0.57];
/// How much a bending thumb also goes down.
const TILT: f64 = 0.3;
/// The span of a player with these bones. Flat on a table they open to 22.2 cm. With that, the model reached an octave, a
/// ninth and a tenth with spans that were 4.9% smaller than those of players who just reach them.
const SPAN: f64 = 23.29;

const ANGLES: usize = 19;
/// The place of the wrist, and the angles.
const VARIABLES: usize = 3 + ANGLES;
/// Lowest, resting, highest.
const LIMITS: [[f64; 3]; ANGLES] = [
    // The hand: to the thumb's side, up, rolled.
    [-39.0, 0.0, 29.0],
    [-35.0, -3.0, 35.0],
    [-35.0, 0.0, 35.0],
    // The thumb: spread, down, its two joints.
    [0.0, 35.0, 63.0],
    [-10.0, 30.0, 61.0],
    [-8.0, 12.0, 60.0],
    [-12.0, 15.0, 88.0],
    // The others: to the side, at the knuckle, in the middle.
    [-31.0, -3.0, 21.0],
    [-26.0, 28.0, 86.0],
    [0.0, 35.0, 97.0],
    [-29.0, 0.0, 22.0],
    [-25.0, 30.0, 87.0],
    [0.0, 37.0, 96.0],
    [-8.0, 3.0, 28.0],
    [-22.0, 30.0, 84.0],
    [0.0, 35.0, 96.0],
    [-15.0, 8.0, 48.0],
    [-26.0, 26.0, 85.0],
    [0.0, 30.0, 92.0],
];

type Point = [f64; 3];
type Variables = [f64; VARIABLES];

/// A key from the lowest of its grip, and the finger on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Touch {
    /// In half white keys, to the little finger's side.
    pub place: i32,
    pub black: bool,
    /// From 0 for the thumb.
    pub finger: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub wrist: Point,
    pub tips: [Point; 5],
    /// Of the most strained joint that the grip needs: 0 at rest, 1 at its limit.
    pub joints: f64,
}

/// The joints of a finger from the knuckle to the tip.
type Finger = [Point; 4];

/// As if the wrist lay flat at the origin.
fn bent(v: &Variables, scale: f64, finger: usize) -> Finger {
    // To the side and down, of each bone.
    let directions = if finger == 0 {
        let [spread, down, first, second] = [v[6], v[7], v[8], v[9]];
        [
            (-spread, down),
            (first - spread, down + TILT * first),
            (first + second - spread, down + TILT * (first + second)),
        ]
    } else {
        let [side, first, second] = [v[7 + 3 * finger], v[8 + 3 * finger], v[9 + 3 * finger]];
        [
            (side, first),
            (side, first + second),
            (side, first + (1.0 + LAST_JOINT[finger]) * second),
        ]
    };
    let mut at = KNUCKLES[finger].map(|x| x * scale);
    let mut result = [at; 4];
    for (i, (side, down)) in directions.into_iter().enumerate() {
        let length = BONES[finger][i] * scale;
        let (sin, cos) = down.sin_cos();
        at[0] += length * side.sin() * cos;
        at[1] += length * side.cos() * cos;
        at[2] -= length * sin;
        result[i + 1] = at;
    }
    result
}

/// Where the wrist is and how it is turned.
struct Wrist {
    at: Point,
    sin: Point,
    cos: Point,
}

impl Wrist {
    fn new(v: &Variables) -> Self {
        Wrist {
            at: [v[0], v[1], v[2]],
            sin: [v[3].sin(), v[4].sin(), v[5].sin()],
            cos: [v[3].cos(), v[4].cos(), v[5].cos()],
        }
    }

    fn carries(&self, finger: &Finger) -> Finger {
        let Wrist { at, sin, cos } = self;
        finger.map(|p| {
            [
                (cos[0] * cos[2] - sin[0] * sin[1] * sin[2]) * p[0] - sin[0] * cos[1] * p[1]
                    + (cos[0] * sin[2] + sin[0] * sin[1] * cos[2]) * p[2]
                    + at[0],
                (sin[0] * cos[2] + cos[0] * sin[1] * sin[2]) * p[0]
                    + cos[0] * cos[1] * p[1]
                    + (sin[0] * sin[2] - cos[0] * sin[1] * cos[2]) * p[2]
                    + at[1],
                -cos[1] * sin[2] * p[0] + sin[1] * p[1] + cos[1] * cos[2] * p[2] + at[2],
            ]
        })
    }
}

fn joints(v: &Variables, scale: f64) -> [Finger; 5] {
    let wrist = Wrist::new(v);
    std::array::from_fn(|finger| wrist.carries(&crate::pose::bent(v, scale, finger)))
}

/// The finger that an angle belongs to. None for those of the wrist.
fn finger_of(angle: usize) -> Option<usize> {
    match angle {
        0..3 => None,
        3..7 => Some(0),
        _ => Some((angle - 4) / 3),
    }
}

fn limits(angle: usize) -> [f64; 3] {
    LIMITS[angle].map(f64::to_radians)
}

fn strain(angle: usize, value: f64) -> f64 {
    let [low, rest, high] = crate::pose::limits(angle);
    if value > rest {
        (value - rest) / (high - rest)
    } else {
        (rest - value) / (rest - low)
    }
}

struct Target {
    keys: [Option<Key>; 5],
    any_black: bool,
    /// Where the wrist should be, from side to side.
    side: f64,
    scale: f64,
}

#[derive(Clone, Copy)]
struct Key {
    side: f64,
    height: f64,
    /// How far from its middle it is still hit.
    margin: f64,
    /// Where it begins, from the edge of the white ones.
    edge: f64,
}

/// Places of what can be wrong: with each finger, between fingers besides the thumb, with each angle, with the wrist.
const OF_FINGER: usize = 7;
const PAIRS: usize = 5 * OF_FINGER;
const STRAINS: usize = PAIRS + 3;
const OF_ANGLE: usize = 3;
const WRIST: usize = STRAINS + ANGLES * OF_ANGLE;
const MISSES: usize = WRIST + 4;
type Misses = [f64; MISSES];

fn over(x: f64) -> f64 {
    x.max(0.0)
}

impl Target {
    /// What is wrong with a pose. The least squares of these are searched for.
    fn misses(&self, v: &Variables) -> Misses {
        let mut result = [0.0; MISSES];
        self.miss_with_fingers(&crate::pose::joints(v, self.scale), &mut result);
        for (angle, value) in v[3..].iter().enumerate() {
            crate::pose::miss_with_angle(angle, *value, &mut result);
        }
        self.miss_with_wrist(v, &mut result);
        result
    }

    fn miss_with_fingers(&self, hand: &[Finger; 5], result: &mut Misses) {
        for (finger, joints) in hand.iter().enumerate() {
            self.miss_with_finger(finger, joints, result);
        }
        for pair in 0..3 {
            result[PAIRS + pair] = crate::pose::miss_between(&hand[pair + 1], &hand[pair + 2]);
        }
    }

    fn miss_with_finger(&self, finger: usize, joints: &Finger, result: &mut Misses) {
        let result = &mut result[finger * OF_FINGER..][..OF_FINGER];
        let [x, y, z] = joints[3];
        let key = self.keys[finger];
        if let Some(key) = key {
            result[0] = 8.0 * over((x - key.side).abs() - key.margin);
            result[1] = 0.15 * (x - key.side);
            result[2] = 8.0 * (z - key.height);
            result[3] = 8.0 * over(key.edge - y) + 3.0 * over(y - 13.5);
            result[4] = if self.any_black { 0.0 } else { 2.0 * over(y - 4.6) };
        } else {
            // Clear of the keys, of the black ones too where they are.
            let clear = if y > 5.0 { 1.9 } else { 0.7 };
            result[0] = 3.0 * over(clear - z) + 0.1 * (z - 1.6);
        }
        result[5] = 3.0 * over(1.6 - joints[1][2]);
        // The last bone is too short to hold its joint as high as the others over a key that is down.
        result[6] = 3.0 * over(key.map_or(1.6, |k| k.height + 1.2) - joints[2][2]);
    }

    fn miss_with_wrist(&self, v: &Variables, result: &mut Misses) {
        result[WRIST..].copy_from_slice(&[
            0.35 * (v[0] - self.side),
            0.05 * (v[1] + 10.0),
            0.05 * (v[2] - 6.5),
            0.5 * over(3.0 - v[2]),
        ]);
    }

    /// How the misses change with each variable. An angle of a finger changes nothing for the others, and the wrist does
    /// not bend the fingers, which saves most of the work.
    fn slopes(&self, v: &Variables, misses: &Misses) -> [Misses; VARIABLES] {
        const NUDGE: f64 = 1e-5;
        let wrist = Wrist::new(v);
        let fingers: [Finger; 5] = std::array::from_fn(|finger| crate::pose::bent(v, self.scale, finger));
        let hand = fingers.map(|finger| wrist.carries(&finger));
        std::array::from_fn(|i| {
            let mut nudged = *v;
            nudged[i] += NUDGE;
            let mut slope = *misses;
            if let Some(finger) = i.checked_sub(3).and_then(crate::pose::finger_of) {
                let mut hand = hand;
                hand[finger] = wrist.carries(&crate::pose::bent(&nudged, self.scale, finger));
                self.miss_with_finger(finger, &hand[finger], &mut slope);
                for pair in finger.saturating_sub(2)..finger.min(3) {
                    slope[PAIRS + pair] = crate::pose::miss_between(&hand[pair + 1], &hand[pair + 2]);
                }
            } else {
                let wrist = Wrist::new(&nudged);
                self.miss_with_fingers(&fingers.map(|finger| wrist.carries(&finger)), &mut slope);
                self.miss_with_wrist(&nudged, &mut slope);
            }
            if let Some(angle) = i.checked_sub(3) {
                crate::pose::miss_with_angle(angle, nudged[i], &mut slope);
            }
            slope.iter_mut().zip(misses).for_each(|(s, m)| *s = (*s - m) / NUDGE);
            slope
        })
    }

    /// Levenberg-Marquardt.
    fn solve(&self) -> Variables {
        const STEPS: usize = 45;
        let mut v = [0.0; VARIABLES];
        v[..3].copy_from_slice(&[self.side, if self.any_black { -7.0 } else { -10.0 }, 6.5]);
        for angle in 0..ANGLES {
            v[3 + angle] = crate::pose::limits(angle)[1];
        }
        let squares = |misses: &Misses| misses.iter().map(|m| m * m).sum::<f64>();
        let mut misses = self.misses(&v);
        let mut cost = squares(&misses);
        let mut damping = 1e-2;
        for _ in 0..STEPS {
            let slopes = self.slopes(&v, &misses);
            // Without the places in which the slope of `i` is zero.
            let product = |i: usize, other: &Misses| {
                let own = |range: std::ops::Range<usize>| slopes[i][range.clone()].iter().zip(&other[range]);
                let finger = i.checked_sub(3).and_then(crate::pose::finger_of);
                let Some(finger) = finger else {
                    return own(0..MISSES).map(|(a, b)| a * b).sum::<f64>();
                };
                let of_angle = STRAINS + (i - 3) * OF_ANGLE;
                own(finger * OF_FINGER..(finger + 1) * OF_FINGER)
                    .chain(own(PAIRS..STRAINS))
                    .chain(own(of_angle..of_angle + OF_ANGLE))
                    .map(|(a, b)| a * b)
                    .sum()
            };
            let mut matrix = [[0.0; VARIABLES]; VARIABLES];
            for (i, row) in matrix.iter_mut().enumerate() {
                for (j, slope) in slopes.iter().enumerate().take(i + 1) {
                    row[j] = product(i, slope);
                }
            }
            let gradient: Variables = std::array::from_fn(|i| product(i, &misses));
            // The slopes stay the same until a step is taken.
            let mut taken = None;
            while taken.is_none() && damping < 1e5 {
                let mut damped = matrix;
                for (i, row) in damped.iter_mut().enumerate() {
                    row[i] = row[i] * (1.0 + damping) + 1e-6;
                }
                let step = crate::pose::solved(damped, gradient);
                let mut moved = v;
                for i in 0..VARIABLES {
                    moved[i] -= if i < 3 { step[i] } else { step[i].clamp(-0.35, 0.35) };
                }
                let found = self.misses(&moved);
                let now = squares(&found);
                if now < cost {
                    taken = Some(cost - now);
                    (v, misses, cost) = (moved, found, now);
                    damping = (damping * 0.4).max(1e-5);
                } else {
                    damping *= 5.0;
                }
            }
            if taken.is_none_or(|gain| gain < 1e-7) {
                break;
            }
        }
        v
    }
}

fn miss_between(finger: &Finger, next: &Finger) -> f64 {
    2.5 * over(1.2 - (next[3][0] - finger[3][0]))
}

fn miss_with_angle(angle: usize, value: f64, result: &mut Misses) {
    let strain = crate::pose::strain(angle, value);
    let [low, _, high] = crate::pose::limits(angle);
    result[STRAINS + angle * OF_ANGLE..][..OF_ANGLE].copy_from_slice(&[
        0.5 * strain,
        2.0 * strain.powi(4),
        30.0 * over(low - value) + 30.0 * over(value - high),
    ]);
}

/// The solution of a system whose symmetric matrix is given by its lower half (Cholesky).
fn solved(mut matrix: [[f64; VARIABLES]; VARIABLES], mut right: Variables) -> Variables {
    for i in 0..VARIABLES {
        for j in 0..=i {
            let rest: f64 = (0..j).map(|k| matrix[i][k] * matrix[j][k]).sum();
            matrix[i][j] = if i == j {
                (matrix[i][i] - rest).max(1e-12).sqrt()
            } else {
                (matrix[i][j] - rest) / matrix[j][j]
            };
        }
    }
    for i in 0..VARIABLES {
        let rest: f64 = (0..i).map(|k| matrix[i][k] * right[k]).sum();
        right[i] = (right[i] - rest) / matrix[i][i];
    }
    for i in (0..VARIABLES).rev() {
        let rest: f64 = (i + 1..VARIABLES).map(|k| matrix[k][i] * right[k]).sum();
        right[i] = (right[i] - rest) / matrix[i][i];
    }
    right
}

/// One pose for each of the `PLACES`.
pub type Poses = [Pose; PLACES.len()];

fn target(grip: &[Touch], place: f64, span: f64) -> Target {
    let mut keys = [None; 5];
    for touch in grip {
        keys[touch.finger] = Some(Key {
            side: f64::from(touch.place) * KEY / 2.0,
            height: if touch.black { 0.45 } else { -0.7 },
            margin: if touch.black { 0.3 } else { 0.7 },
            edge: if touch.black { 5.6 } else { 0.8 },
        });
    }
    let middle = grip
        .iter()
        .map(|t| f64::from(t.place) * KEY / 2.0 - (t.finger as f64 - 2.0) * KEY * 0.95)
        .sum::<f64>()
        / grip.len() as f64
        - 0.5;
    Target {
        keys,
        any_black: grip.iter().any(|t| t.black),
        side: middle + place,
        scale: span / SPAN,
    }
}

/// The joints of each finger from the knuckle to the tip, and how far each angle is from rest to its limit. To look at:
/// the search needs less.
pub fn skeleton(grip: &[Touch], place: f64, span: f64) -> ([Finger; 5], [f64; ANGLES]) {
    let target = crate::pose::target(grip, place, span);
    let v = target.solve();
    (
        crate::pose::joints(&v, target.scale),
        std::array::from_fn(|angle| crate::pose::strain(angle, v[3 + angle])),
    )
}

fn poses(grip: &[Touch], span: f64) -> Poses {
    PLACES.map(|place| {
        let target = crate::pose::target(grip, place, span);
        let v = target.solve();
        let tips = crate::pose::joints(&v, target.scale).map(|finger| finger[3]);
        let missed = tips
            .iter()
            .zip(target.keys)
            .filter_map(|([x, y, z], key)| {
                let key = key?;
                let side = (x - key.side).abs() - key.margin;
                Some(side.max((z - key.height).abs() - 0.15).max(key.edge - y))
            })
            .fold(0.0, f64::max);
        let needed = |angle: usize| crate::pose::finger_of(angle).is_none_or(|f| target.keys[f].is_some());
        let strained = (0..ANGLES)
            .filter(|a| needed(*a))
            .map(|a| crate::pose::strain(a, v[3 + a]))
            .fold(0.0, f64::max);
        Pose {
            wrist: [v[0], v[1], v[2]],
            tips,
            // Each centimetre that a finger falls short of its key is as bad as a tenth beyond the limit.
            joints: strained + if missed > 0.1 { 0.1 + 0.1 * missed } else { 0.0 },
        }
    })
}

pub type Grip = Vec<Touch>;
/// By span in tenths of a millimetre. Songs share most of their grips.
type Known = std::collections::HashMap<(i32, Grip), std::sync::Arc<Poses>>;
static KNOWN: std::sync::LazyLock<std::sync::RwLock<Known>> = std::sync::LazyLock::new(std::sync::RwLock::default);

/// The poses of many grips, in their order.
pub fn poses_of(grips: &[Grip], span: f64) -> Vec<std::sync::Arc<Poses>> {
    let size = (span * 100.0).round() as i32;
    let missing: Vec<&Grip> = {
        let known = KNOWN.read().unwrap();
        let missing: std::collections::BTreeSet<&Grip> = grips
            .iter()
            .filter(|g| !known.contains_key(&(size, (*g).clone())))
            .collect();
        missing.into_iter().collect()
    };
    if !missing.is_empty() {
        crate::threads::at_once(missing.len(), |i| {
            let found = std::sync::Arc::new(crate::pose::poses(missing[i], span));
            KNOWN.write().unwrap().insert((size, missing[i].clone()), found);
        });
    }
    let known = KNOWN.read().unwrap();
    grips.iter().map(|g| known[&(size, g.clone())].clone()).collect()
}

/// All that has been found, for a program that runs again and again.
pub fn known() -> Vec<((i32, Grip), std::sync::Arc<Poses>)> {
    let known = KNOWN.read().unwrap();
    known
        .iter()
        .map(|(grip, poses)| (grip.clone(), poses.clone()))
        .collect()
}

pub fn remember(known: impl Iterator<Item = ((i32, Grip), std::sync::Arc<Poses>)>) {
    KNOWN.write().unwrap().extend(known);
}

#[cfg(test)]
mod tests {
    /// The strain of holding two white keys with thumb and little finger.
    fn holding(steps: i32, span: f64) -> f64 {
        let touch = |place, finger| super::Touch {
            place,
            black: false,
            finger,
        };
        let grip = vec![touch(0, 0), touch(2 * steps, 4)];
        let poses = crate::pose::poses_of(&[grip], span);
        poses[0].iter().map(|p| p.joints).fold(f64::INFINITY, f64::min)
    }

    /// Spans that Boyle, Boyle & Booker (2015) give for what can just be played.
    #[test]
    fn hands_reach_what_players_of_their_span_reach() {
        for (steps, span) in [(7, 17.0), (8, 19.3), (9, 21.6)] {
            let strain = holding(steps, span);
            assert!(
                (0.9..super::REACHED).contains(&strain),
                "{steps} keys with {span} cm: {strain}"
            );
            assert!(holding(steps, span - 2.0) > super::REACHED);
            assert!(holding(steps, span + 2.0) < 0.85);
        }
    }
}
