//! How a hand plays a line of notes: its fingers and its movements, and how much of what the body can do they take.
//!
//! The fingers are those that pianists would usually take unless that is hard for this hand. Notes that ring on do not
//! hold the hand, because the pedal keeps them.

/// Centimetres in a second from one attack to the next, and in a second squared. Nobody has measured these at the
/// piano. They are set so that what students have to play in examinations is possible.
const FASTEST: f64 = 130.0;
const STRONGEST: f64 = 1500.0;
/// Of a fingertip from the hand, in a second squared: an estimate.
const FINGERTIP: f64 = 6000.0;
/// Strikes in a second with one finger, of people who are not musicians (Kimoto et al. 2019). The thumb is an estimate.
const TAPS: [f64; 5] = [5.9, 5.92, 5.4, 4.77, 4.62];
/// Strikes in a second from the wrist (Furuya et al. 2015).
const WRIST_TAPS: f64 = 7.0;
/// Seconds that a finger stays on its key.
const TOUCH: f64 = 0.03;
/// Seconds for fingers to climb over each other. Only the thumb passes the others without lifting the hand.
const CLIMB: f64 = 0.1;
/// What counts for one note too many in a hand.
const EXTRA_NOTE: f64 = 0.5;

/// What effort weighs against usual fingers. It hardly counts until it comes near the limit.
const EFFORT: f64 = 4.0;
/// Above this, usual fingers are given up for easier ones. Without it, a slower tempo would seem harder where there is
/// just enough time for usual but strained fingers.
const TIGHT: f64 = 0.6;
const STRAINED: f64 = 50.0;
const OUT_OF_REACH: f64 = 30.0;

/// Of the hand's limits, 1 for all. The square root for forces, so that all grow alike with the tempo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effort {
    /// Opening and bending the hand.
    pub joints: f64,
    /// Getting there in time.
    pub movement: f64,
    /// Striking again in time.
    pub repetition: f64,
}

impl Effort {
    pub fn most(&self) -> f64 {
        self.joints.max(self.movement).max(self.repetition)
    }

    /// Whether it is beyond a limit that has been measured. Those of movement are not known well enough.
    pub fn is_impossible(&self) -> bool {
        self.joints > crate::pose::REACHED || self.repetition > 1.25
    }
}

/// How an attack is played.
#[derive(Clone, Debug)]
pub struct Grip {
    /// With the finger for each, 1 for the thumb. Notes that are too many have none.
    pub keys: Vec<(i32, usize)>,
    pub effort: Effort,
    /// Of the hand, one of `pose::PLACES`.
    pub place: f64,
}

/// Fingers on keys, with the place of the first key in centimetres. Both are mirrored for the left hand.
pub fn touches(keys: &[(i32, usize)], hand: crate::note::Hand) -> (Vec<crate::pose::Touch>, f64) {
    let side = if hand == crate::note::Hand::Left { -1 } else { 1 };
    let first = side * place(keys[0].0);
    let touch = |&(pitch, finger): &(i32, usize)| crate::pose::Touch {
        place: side * place(pitch) - first,
        black: is_black(pitch),
        finger: finger - 1,
    };
    (
        keys.iter().map(touch).collect(),
        f64::from(first) * crate::pose::KEY / 2.0,
    )
}

/// In half white keys from the lowest C.
pub(crate) fn place(pitch: i32) -> i32 {
    const PLACES: [i32; 12] = [0, 1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12];
    14 * pitch.div_euclid(12) + PLACES[pitch.rem_euclid(12) as usize]
}

fn is_black(pitch: i32) -> bool {
    place(pitch) % 2 != 0
}

struct State {
    choice: usize,
    place: f64,
    pose: crate::pose::Pose,
}

struct Moment {
    chord: crate::fingering::Chord,
    pitches: Vec<i32>,
    extra: usize,
    choices: Vec<crate::fingering::Fingers>,
    /// How usual each choice is.
    usual: Vec<f64>,
    states: Vec<State>,
}

/// What a way to play has left behind when it comes to a state.
#[derive(Clone)]
struct Trace {
    cost: f64,
    /// The state before, and what the attack took.
    from: usize,
    effort: Effort,
    velocity: [f64; 3],
    /// When each finger last struck, and where its tip then was from the wrist.
    struck: [f64; 5],
    tips: [[f64; 3]; 5],
}

fn minus(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn moments(attacks: &[crate::hand::Attack], hand: crate::note::Hand, size: crate::hand::Size) -> Vec<Moment> {
    let side = if hand == crate::note::Hand::Left { -1 } else { 1 };
    let mut grips = vec![];
    let mut result: Vec<Moment> = vec![];
    let mut starts = vec![];
    for attack in attacks {
        let mut pitches = attack.pitches.clone();
        pitches.sort_unstable();
        pitches.dedup();
        if hand == crate::note::Hand::Left {
            pitches.reverse();
        }
        let extra = pitches.len().saturating_sub(5);
        pitches.truncate(5);
        let choices = crate::fingering::choices(pitches.len());
        let first = side * place(pitches[0]);
        starts.push(f64::from(first) * crate::pose::KEY / 2.0);
        grips.extend(choices.iter().map(|fingers| {
            let keys: Vec<_> = pitches.iter().zip(fingers).map(|(p, f)| (*p, f + 1)).collect();
            touches(&keys, hand).0
        }));
        result.push(Moment {
            chord: crate::fingering::Chord {
                places: pitches.iter().map(|p| f64::from(side * place(*p)) / 2.0).collect(),
                time: attack.time,
                end: attack.end,
            },
            pitches,
            extra,
            choices,
            usual: vec![],
            states: vec![],
        });
    }
    let mut poses = crate::pose::poses_of(&grips, size.span).into_iter();
    for (moment, start) in result.iter_mut().zip(starts) {
        for choice in 0..moment.choices.len() {
            for (mut pose, place) in poses.next().unwrap().into_iter().zip(crate::pose::PLACES) {
                pose.wrist[0] += start;
                pose.tips.iter_mut().for_each(|t| t[0] += start);
                pose.joints += EXTRA_NOTE * moment.extra as f64;
                moment.states.push(State { choice, place, pose });
            }
        }
    }
    let chords: Vec<_> = result.iter().map(|m| m.chord.clone()).collect();
    for (i, moment) in result.iter_mut().enumerate() {
        moment.usual = moment
            .choices
            .iter()
            .map(|fingers| crate::fingering::alone(&chords, i, fingers))
            .collect();
    }
    result
}

/// Whether fingers other than the thumb have to pass each other.
fn climbs(from: (&[usize], &State), to: (&[usize], &State)) -> bool {
    let ends = |fingers: &[usize]| {
        let low = fingers.iter().copied().find(|f| *f > 0)?;
        Some((low, fingers[fingers.len() - 1]))
    };
    let (Some((from_low, from_high)), Some((to_low, to_high))) = (ends(from.0), ends(to.0)) else {
        return false;
    };
    let side = |state: &State, finger: usize| state.pose.tips[finger][0];
    (to_low < from_high && side(to.1, to_low) > side(from.1, from_high) + 1.0)
        || (to_high > from_low && side(to.1, to_high) < side(from.1, from_low) - 1.0)
}

/// What it takes to go from one state to the next, with the velocity of the hand on the way.
fn going(from: (&Moment, &State, &Trace), to: (&Moment, &State), before: f64) -> (Effort, [f64; 3]) {
    let seconds = (to.0.chord.time - from.0.chord.time).max(0.02);
    let velocity = minus(to.1.pose.wrist, from.1.pose.wrist).map(|x| x / seconds);
    let force = 2.0 * length(minus(velocity, from.2.velocity)) / (seconds + before);
    let mut movement = (length(velocity) / FASTEST).max((force / STRONGEST).sqrt());
    let mut repetition: f64 = 0.0;
    let (old, new) = (&from.0.choices[from.1.choice], &to.0.choices[to.1.choice]);
    for &finger in new {
        let since = to.0.chord.time - from.2.struck[finger];
        // The wrist can help a finger that strikes twice in a row, but not one that others come between.
        let taps = if new.len() > 1 || old.contains(&finger) {
            WRIST_TAPS
        } else {
            TAPS[finger]
        };
        repetition = repetition.max(1.0 / since.max(1e-3) / taps);
        // A finger gets ready as soon as it has left its last key, and the hand carries it.
        let tip = minus(to.1.pose.tips[finger], to.1.pose.wrist);
        /// Peak acceleration of the smoothest movement from rest to rest, for a distance and a time of 1.
        const SMOOTHEST: f64 = 5.774;
        let force = SMOOTHEST * length(minus(tip, from.2.tips[finger])) / FINGERTIP;
        movement = movement.max(force.sqrt() / (since - TOUCH).max(0.02));
    }
    if climbs((old, from.1), (new, to.1)) {
        movement = movement.max(CLIMB / (seconds - TOUCH).max(0.02));
    }
    (
        Effort {
            joints: to.1.pose.joints,
            movement,
            repetition,
        },
        velocity,
    )
}

fn cost(effort: &Effort) -> f64 {
    let most = effort.most();
    EFFORT * most.powi(4)
        + STRAINED * (most - TIGHT).max(0.0)
        + if effort.joints > crate::pose::REACHED {
            OUT_OF_REACH
        } else {
            0.0
        }
}

fn left_behind(moment: &Moment, state: &State, before: Option<&Trace>) -> ([f64; 5], [[f64; 3]; 5]) {
    let own: [_; 5] = std::array::from_fn(|f| minus(state.pose.tips[f], state.pose.wrist));
    let (mut struck, mut tips) = before.map_or(([f64::NEG_INFINITY; 5], own), |t| (t.struck, t.tips));
    for &finger in &moment.choices[state.choice] {
        struck[finger] = moment.chord.time;
        tips[finger] = own[finger];
    }
    (struck, tips)
}

/// Begin, end and pitches of each attack, whether it is the left hand, and the span. The bits of the numbers can be
/// compared.
type Line = (Vec<(u64, u64, Vec<i32>)>, bool, u64);

/// Versions of a song share most of their lines, and a change is often tried on a line that was played before.
#[derive(Default)]
struct Played {
    lines: std::collections::HashMap<Line, std::sync::Arc<std::sync::OnceLock<Vec<Grip>>>>,
    attacks: usize,
}

static PLAYED: std::sync::LazyLock<std::sync::Mutex<Played>> = std::sync::LazyLock::new(std::sync::Mutex::default);

impl Played {
    /// Empty for a new line. Who finds it empty fills it, and others wait for that.
    fn place(&mut self, line: Line) -> std::sync::Arc<std::sync::OnceLock<Vec<Grip>>> {
        /// About 40 MB. The app may be open for days.
        const MOST: usize = 200_000;
        if self.attacks > MOST {
            *self = Self::default();
        }
        let length = line.0.len();
        let place = self.lines.entry(line).or_insert_with(|| {
            self.attacks += length;
            std::sync::Arc::default()
        });
        place.clone()
    }
}

/// The best way to play all attacks of a hand.
pub fn play(attacks: &[crate::hand::Attack], hand: crate::note::Hand, size: crate::hand::Size) -> Vec<Grip> {
    let line = (
        attacks
            .iter()
            .map(|a| (a.time.to_bits(), a.end.to_bits(), a.pitches.clone()))
            .collect(),
        hand == crate::note::Hand::Left,
        size.span.to_bits(),
    );
    let place = PLAYED.lock().unwrap().place(line);
    place.get_or_init(|| search(attacks, hand, size)).clone()
}

/// By dynamic programming.
fn search(attacks: &[crate::hand::Attack], hand: crate::note::Hand, size: crate::hand::Size) -> Vec<Grip> {
    let moments = moments(attacks, hand, size);
    let Some(first) = moments.first() else {
        return vec![];
    };
    let mut traces: Vec<Vec<Trace>> = Vec::with_capacity(moments.len());
    traces.push(
        first
            .states
            .iter()
            .map(|state| {
                let effort = Effort {
                    joints: state.pose.joints,
                    ..Effort::default()
                };
                let (struck, tips) = left_behind(first, state, None);
                Trace {
                    cost: cost(&effort) - first.usual[state.choice],
                    from: 0,
                    effort,
                    velocity: [0.0; 3],
                    struck,
                    tips,
                }
            })
            .collect(),
    );
    /// Time to come to the first note.
    const READY: f64 = 9.0;
    let mut before = READY;
    for pair in moments.windows(2) {
        let (old, new) = (&pair[0], &pair[1]);
        let after = crate::fingering::after(&old.chord, &new.chord);
        let usual: Vec<Vec<f64>> = new
            .choices
            .iter()
            .map(|b| old.choices.iter().map(|a| after(a, b)).collect())
            .collect();
        let last = &traces[traces.len() - 1];
        // By choice of fingers, what each way costs at least, the cheapest first. Most need not be looked at then.
        let ways: Vec<Vec<(f64, usize)>> = usual
            .iter()
            .map(|usual| {
                let states = old.states.iter().zip(last).enumerate();
                let mut ways: Vec<_> = states.map(|(i, (from, t))| (t.cost - usual[from.choice], i)).collect();
                ways.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                ways
            })
            .collect();
        let next = new
            .states
            .iter()
            .map(|state| {
                let holding = cost(&Effort {
                    joints: state.pose.joints,
                    ..Effort::default()
                });
                let mut best: Option<(f64, usize, Effort, [f64; 3])> = None;
                for &(least, i) in &ways[state.choice] {
                    if best.as_ref().is_some_and(|b| least + holding > b.0) {
                        break;
                    }
                    let (effort, velocity) = going((old, &old.states[i], &last[i]), (new, state), before);
                    let total = least + cost(&effort);
                    if best.as_ref().is_none_or(|b| (total, i) < (b.0, b.1)) {
                        best = Some((total, i, effort, velocity));
                    }
                }
                let (total, from, effort, velocity) = best.unwrap();
                let (struck, tips) = left_behind(new, state, Some(&last[from]));
                Trace {
                    cost: total - new.usual[state.choice],
                    from,
                    effort,
                    velocity,
                    struck,
                    tips,
                }
            })
            .collect();
        traces.push(next);
        before = (new.chord.time - old.chord.time).max(0.02);
    }
    let costs: Vec<f64> = traces[traces.len() - 1].iter().map(|t| t.cost).collect();
    let mut at = crate::difficulty::cheapest(&costs);
    let mut result = Vec::with_capacity(moments.len());
    for (moment, traces) in moments.iter().zip(&traces).rev() {
        let (state, trace) = (&moment.states[at], &traces[at]);
        let fingers = &moment.choices[state.choice];
        result.push(Grip {
            keys: moment.pitches.iter().zip(fingers).map(|(p, f)| (*p, f + 1)).collect(),
            effort: trace.effort,
            place: state.place,
        });
        at = trace.from;
    }
    result.reverse();
    result
}

#[cfg(test)]
mod tests {
    /// Chords one after another.
    fn played(chords: &[&[i32]], seconds: f64, span: f64) -> Vec<super::Grip> {
        let attacks: Vec<_> = chords
            .iter()
            .enumerate()
            .map(|(i, pitches)| crate::hand::Attack {
                time: i as f64 * seconds,
                end: (i + 1) as f64 * seconds,
                pitches: pitches.to_vec(),
            })
            .collect();
        crate::playing::play(&attacks, crate::note::Hand::Right, crate::hand::Size { span })
    }

    fn hardest(chords: &[&[i32]], seconds: f64, span: f64) -> f64 {
        let grips = played(chords, seconds, span);
        grips.iter().map(|g| g.effort.most()).fold(0.0, f64::max)
    }

    const SCALE: [&[i32]; 15] = [
        &[60],
        &[62],
        &[64],
        &[65],
        &[67],
        &[69],
        &[71],
        &[72],
        &[71],
        &[69],
        &[67],
        &[65],
        &[64],
        &[62],
        &[60],
    ];

    #[test]
    fn a_scale_has_the_fingers_of_the_textbooks() {
        let fingers: Vec<usize> = played(&SCALE, 0.2, 20.0).iter().map(|g| g.keys[0].1).collect();
        assert_eq!(fingers, [1, 2, 3, 1, 2, 3, 4, 5, 4, 3, 2, 1, 3, 2, 1]);
    }

    #[test]
    fn an_octave_is_for_the_outer_fingers() {
        assert_eq!(played(&[&[60, 72]], 1.0, 20.0)[0].keys, [(60, 1), (72, 5)]);
    }

    #[test]
    fn haste_and_small_hands_make_it_harder() {
        let octaves: [&[i32]; 4] = [&[60, 72], &[62, 74], &[64, 76], &[65, 77]];
        assert!(hardest(&octaves, 0.1, 20.0) > 1.0);
        assert!(hardest(&octaves, 0.5, 20.0) < 0.9);
        assert!(hardest(&octaves, 0.5, 15.0) > 1.0);
        assert!(hardest(&SCALE, 0.1, 20.0) > hardest(&SCALE, 0.3, 20.0));
    }

    #[test]
    fn it_is_not_harder_when_it_is_slower() {
        let chords: [&[i32]; 8] = [
            &[60, 64, 67],
            &[64],
            &[60, 67],
            &[64],
            &[60, 72],
            &[67],
            &[72, 76],
            &[74],
        ];
        let efforts = [0.15, 0.17, 0.2, 0.25, 0.3].map(|seconds| hardest(&chords, seconds, 20.0));
        assert!(efforts.windows(2).all(|e| e[1] <= e[0] + 0.03), "{efforts:?}");
    }

    #[test]
    fn what_the_hand_cannot_reach_is_impossible() {
        let tenth = |span| played(&[&[60, 76]], 1.0, span)[0].effort.is_impossible();
        assert!(tenth(20.0) && !tenth(23.0));
    }
}
