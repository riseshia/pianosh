//! Which fingers pianists would take, apart from what their hands can do.
//!
//! A score for each choice of fingers and for each two that follow each other, the higher the more usual. The weights
//! were fitted to fingerings printed in piano music, as those of a linear chain conditional random field.

/// Fingers from 0 for the thumb, from the thumb's side of a hand.
pub type Fingers = Vec<usize>;

/// Notes struck together, from the thumb's side.
#[derive(Clone, Debug)]
pub struct Chord {
    /// In white keys, growing to the little finger's side. Black keys lie halfway.
    pub places: Vec<f64>,
    /// In seconds, as is `end`.
    pub time: f64,
    pub end: f64,
}

fn is_black(place: f64) -> bool {
    place.rem_euclid(1.0) != 0.0
}

/// All ways to put fingers on `count` keys without crossing them.
pub fn choices(count: usize) -> Vec<Fingers> {
    crate::difficulty::finger_choices(count)
        .iter()
        .map(|fingers| fingers.iter().map(|f| f - 1).collect())
        .collect()
}

/// A feature counts up to this.
const MOST: f64 = 10.0;

struct Score(f64);

impl Score {
    fn add(&mut self, weight: f64, feature: f64) {
        self.0 += weight * feature.clamp(0.0, MOST);
    }
}

fn yes(condition: bool) -> f64 {
    f64::from(u8::from(condition))
}

/// How usual fingers are for a chord by itself, given where the music around it goes.
pub fn alone(chords: &[Chord], at: usize, fingers: &[usize]) -> f64 {
    let places = &chords[at].places;
    let last = fingers.len() - 1;
    let is_chord = yes(last > 0);
    let mut score = Score(0.0);
    // For the finger, more in a chord, more on a black key.
    for (finger, [any, chord, black]) in [
        (0, [0.13432, 0.97442, -1.84881]),
        (1, [0.44233, 0.12334, -0.2849]),
        (3, [-0.19033, -0.17357, -0.22029]),
        (4, [-0.88131, -0.42673, -1.47918]),
    ] {
        let Some(i) = fingers.iter().position(|f| *f == finger) else {
            continue;
        };
        score.add(any + chord * is_chord, 1.0);
        score.add(black, yes(is_black(places[i])));
        let more = match finger {
            0 => -0.36553,
            4 => -1.052,
            _ => 0.0,
        };
        score.add(more * is_chord, yes(is_black(places[i])));
    }
    // The thumb belongs on the lowest key around, the little finger on the highest.
    for (radius, [low, below, high, above]) in [
        (2, [-0.05463, -0.09113, 0.31307, -0.18919]),
        (5, [0.56811, -0.12725, 0.618, -0.19546]),
    ] {
        let around = &chords[at.saturating_sub(radius)..(at + radius + 1).min(chords.len())];
        let lowest = around.iter().map(|c| c.places[0]).fold(f64::INFINITY, f64::min);
        let highest = around
            .iter()
            .map(|c| c.places[c.places.len() - 1])
            .fold(f64::NEG_INFINITY, f64::max);
        let (under, over) = (places[0] - lowest, highest - places[last]);
        score.add(low, yes(under == 0.0 && fingers[0] == 0));
        score.add(below, (fingers[0] as f64 - under).abs().min(3.0));
        score.add(high, yes(over == 0.0 && fingers[last] == 4));
        score.add(above, ((4 - fingers[last]) as f64 - over).abs().min(3.0));
    }
    let mut sums = [0.0; 5];
    for (f, x) in fingers.windows(2).zip(places.windows(2)) {
        let missing = (x[1] - x[0]) - (f[1] - f[0]) as f64;
        let stretch = missing.max(0.0);
        sums[0] += missing.abs();
        sums[1] += stretch * yes(f[0] == 0);
        sums[2] += stretch * yes(f[1] == 4);
        sums[3] += stretch * stretch;
        sums[4] += yes(f[1] - f[0] == 1 && f[1] >= 3);
    }
    for (weight, sum) in [-1.46575, 0.40885, -0.32623, -0.14303, -0.73582].into_iter().zip(sums) {
        score.add(weight, sum);
    }
    let (width, between) = (places[last] - places[0], (fingers[last] - fingers[0]) as f64);
    let (thumb, little) = (yes(fingers[0] == 0), yes(fingers[last] == 4));
    score.add(0.34334, (width - between).abs());
    score.add(-0.31157, width * thumb);
    score.add(0.27472, width * little);
    // For any hand alike: how far this one opens is for `playing` to weigh. Were it counted here too, a larger hand
    // would be given wider grips and come out as the more strained one.
    let beyond = (1.1 * width - between - 2.0 * thumb - little).max(0.0);
    score.add(-0.31016, beyond * beyond);
    score.0
}

/// How little time there is to let go between two chords, 1 for none.
pub fn hurry(from: &Chord, to: &Chord) -> f64 {
    (-(to.time - from.time) / 0.4 - (to.time - from.end).max(0.0) / 0.15).exp()
}

const PAIRS: usize = 28;
const PAIR_WEIGHTS: [f64; PAIRS] = [
    -1.16135, 1.59446, -2.50318, -2.46146, -3.33797,
    -0.45798, // another finger, the same finger, fingers that cross
    1.39038, -0.11775, 1.14203, // crossing with the thumb
    -1.54559, 0.05836, -0.25338, 0.12292, // fingers closer together or farther apart than the keys
    0.18889, -0.17429, 0.03215, // as far apart as the keys, next to each other, the weak ones
    -0.3755, 0.10589, -0.0982, // moving the hand, outer fingers
    -0.97255, 0.42244, 0.76173, 0.40182, 0.10896, // more or less so in chords
    -0.65248, -0.69789, -0.09696, -0.26824, // thumb and little finger crossing, a black key, far with one finger
];

/// For one outer voice of the hand.
fn voice(from: (usize, f64), to: (usize, f64), hurry: f64, chords: f64) -> [f64; PAIRS] {
    let ((a, x), (b, y)) = (from, to);
    let (step, turn) = (y - x, b as f64 - a as f64);
    let far = step.abs();
    let (thumb, little) = (yes(a == 0 || b == 0), yes(a == 4 || b == 4));
    let change = yes(step == 0.0 && turn != 0.0);
    let again = yes(turn == 0.0 && step != 0.0);
    let cross = yes(step * turn < 0.0);
    let straight = yes(step * turn > 0.0);
    let missing = far - turn.abs();
    let (stretch, squeeze) = (missing.max(0.0) * straight, (-missing).max(0.0) * straight);
    let near = yes(turn.abs() == 1.0);
    let black_thumb = yes((a == 0 && is_black(x)) || (b == 0 && is_black(y)));
    [
        change,
        change * hurry,
        again,
        again * hurry,
        cross,
        cross * hurry,
        cross * thumb,
        cross * thumb * (a.max(b) + 1) as f64,
        cross * thumb * yes(far == 0.5),
        squeeze,
        stretch,
        stretch * thumb,
        stretch * little,
        straight * yes(missing == 0.0),
        straight * near,
        straight * near * yes(a + b == 5),
        (step - turn).abs().min(5.0) * hurry,
        far.min(6.0) * thumb.max(little),
        straight * thumb * little,
        chords * change,
        chords * again,
        chords * cross,
        chords * squeeze,
        chords * stretch,
        cross * thumb * little,
        cross * thumb * black_thumb,
        again * far.min(6.0),
        stretch * stretch * (1.0 - thumb),
    ]
}

/// How usual it is to go from one chord with its fingers to the next with others.
pub fn after(from: &Chord, to: &Chord) -> impl Fn(&[usize], &[usize]) -> f64 {
    let hurry = crate::fingering::hurry(from, to);
    let chords = yes(from.places.len() > 1 || to.places.len() > 1);
    // For the fingers of each outer voice, because most choices share them.
    let voices = |x: f64, y: f64| -> [[[f64; PAIRS]; 5]; 5] {
        std::array::from_fn(|a| std::array::from_fn(|b| voice((a, x), (b, y), hurry, chords)))
    };
    let last = |chord: &Chord| chord.places[chord.places.len() - 1];
    let (lows, highs) = (voices(from.places[0], to.places[0]), voices(last(from), last(to)));
    move |from, to| {
        let low = &lows[from[0]][to[0]];
        let high = &highs[from[from.len() - 1]][to[to.len() - 1]];
        let mut score = Score(0.0);
        for (i, weight) in PAIR_WEIGHTS.into_iter().enumerate() {
            score.add(weight, (low[i] + high[i]) / 2.0);
        }
        score.0
    }
}
