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

fn joints(v: &Variables, scale: f64) -> [[Point; 4]; 5] {
    let (sin, cos) = (
        [v[3].sin(), v[4].sin(), v[5].sin()],
        [v[3].cos(), v[4].cos(), v[5].cos()],
    );
    let turned = |p: Point| {
        [
            (cos[0] * cos[2] - sin[0] * sin[1] * sin[2]) * p[0] - sin[0] * cos[1] * p[1]
                + (cos[0] * sin[2] + sin[0] * sin[1] * cos[2]) * p[2]
                + v[0],
            (sin[0] * cos[2] + cos[0] * sin[1] * sin[2]) * p[0]
                + cos[0] * cos[1] * p[1]
                + (sin[0] * sin[2] - cos[0] * sin[1] * cos[2]) * p[2]
                + v[1],
            -cos[1] * sin[2] * p[0] + sin[1] * p[1] + cos[1] * cos[2] * p[2] + v[2],
        ]
    };
    std::array::from_fn(|finger| {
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
        let mut result = [turned(at); 4];
        for (i, (side, down)) in directions.into_iter().enumerate() {
            let length = BONES[finger][i] * scale;
            at[0] += length * side.sin() * down.cos();
            at[1] += length * side.cos() * down.cos();
            at[2] -= length * down.sin();
            result[i + 1] = turned(at);
        }
        result
    })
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

/// At most: a chord of five.
const MISSES: usize = 99;

impl Target {
    /// What is wrong with a pose. The least squares of these are searched for.
    fn misses(&self, v: &Variables) -> [f64; MISSES] {
        let mut result = [0.0; MISSES];
        let mut next = 0;
        let mut add = |miss: f64| {
            result[next] = miss;
            next += 1;
        };
        let over = |x: f64| x.max(0.0);
        let hand = crate::pose::joints(v, self.scale);
        for (finger, key) in hand.iter().zip(self.keys) {
            let [x, y, z] = finger[3];
            if let Some(key) = key {
                add(8.0 * over((x - key.side).abs() - key.margin));
                add(0.15 * (x - key.side));
                add(8.0 * (z - key.height));
                add(8.0 * over(key.edge - y) + 3.0 * over(y - 13.5));
                add(if self.any_black { 0.0 } else { 2.0 * over(y - 4.6) });
            } else {
                // Clear of the keys, of the black ones too where they are.
                let clear = if y > 5.0 { 1.9 } else { 0.7 };
                add(3.0 * over(clear - z) + 0.1 * (z - 1.6));
            }
            add(3.0 * over(1.6 - finger[1][2]));
            // The last bone is too short to hold its joint as high as the others over a key that is down.
            add(3.0 * over(key.map_or(1.6, |k| k.height + 1.2) - finger[2][2]));
        }
        for pair in hand[1..].windows(2) {
            add(2.5 * over(1.2 - (pair[1][3][0] - pair[0][3][0])));
        }
        for (angle, &value) in v[3..].iter().enumerate() {
            let strain = crate::pose::strain(angle, value);
            let [low, _, high] = crate::pose::limits(angle);
            add(0.5 * strain);
            add(2.0 * strain.powi(4));
            add(30.0 * over(low - value) + 30.0 * over(value - high));
        }
        add(0.35 * (v[0] - self.side));
        add(0.05 * (v[1] + 10.0));
        add(0.05 * (v[2] - 6.5));
        add(0.5 * over(3.0 - v[2]));
        result
    }

    /// Levenberg-Marquardt.
    fn solve(&self) -> Variables {
        const STEPS: usize = 45;
        const NUDGE: f64 = 1e-5;
        let mut v = [0.0; VARIABLES];
        v[..3].copy_from_slice(&[self.side, if self.any_black { -7.0 } else { -10.0 }, 6.5]);
        for angle in 0..ANGLES {
            v[3 + angle] = crate::pose::limits(angle)[1];
        }
        let squares = |misses: &[f64; MISSES]| misses.iter().map(|m| m * m).sum::<f64>();
        let mut misses = self.misses(&v);
        let mut cost = squares(&misses);
        let mut damping = 1e-2;
        for _ in 0..STEPS {
            let slopes: [[f64; MISSES]; VARIABLES] = std::array::from_fn(|i| {
                let mut nudged = v;
                nudged[i] += NUDGE;
                let mut slope = self.misses(&nudged);
                slope.iter_mut().zip(&misses).for_each(|(s, m)| *s = (*s - m) / NUDGE);
                slope
            });
            let product = |a: &[f64; MISSES], b: &[f64; MISSES]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
            let mut matrix = [[0.0; VARIABLES]; VARIABLES];
            for i in 0..VARIABLES {
                for j in 0..=i {
                    matrix[i][j] = product(&slopes[i], &slopes[j]);
                }
            }
            let gradient: Variables = std::array::from_fn(|i| product(&slopes[i], &misses));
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
type Poses = [Pose; PLACES.len()];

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
pub fn skeleton(grip: &[Touch], place: f64, span: f64) -> ([[Point; 4]; 5], [f64; ANGLES]) {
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
        let needed = |angle: usize| match angle {
            0..3 => true,
            3..7 => target.keys[0].is_some(),
            _ => target.keys[(angle - 4) / 3].is_some(),
        };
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

type Grip = Vec<Touch>;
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
        let next = std::sync::atomic::AtomicUsize::new(0);
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .div_ceil(2)
            .min(missing.len());
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    while let Some(&grip) = missing.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let found = std::sync::Arc::new(crate::pose::poses(grip, span));
                        KNOWN.write().unwrap().insert((size, grip.clone()), found);
                    }
                });
            }
        });
    }
    let known = KNOWN.read().unwrap();
    grips.iter().map(|g| known[&(size, g.clone())].clone()).collect()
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
