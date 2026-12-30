//! The physical effort of the easiest fingering.

const ATTACK_COST: f64 = 1.0;
const UNPLAYABLE_PER_SEMITONE: f64 = 25.0;

/// Notes one hand strikes together.
#[derive(Clone, Debug)]
pub struct Chord {
    pub time: f64,
    pub pitches: Vec<i32>,
}

#[derive(Clone, Debug, Default)]
pub struct Fingering {
    pub fingers: Vec<Vec<usize>>,
    pub costs: Vec<f64>,
}

/// Finger-pair spans in semitones from Parncutt et al. (1997), "An ergonomic model of keyboard fingering for melodic
/// fragments": min practical, comfortable and relaxed, then max relaxed, comfortable and practical.
fn spans(low: usize, high: usize) -> [i32; 6] {
    match (low, high) {
        (1, 2) => [-5, -3, 1, 5, 8, 10],
        (1, 3) => [-4, -2, 3, 7, 10, 12],
        (1, 4) => [-3, -1, 5, 9, 12, 14],
        (1, 5) => [-1, 1, 7, 10, 13, 15],
        (2, 3) => [1, 1, 1, 2, 3, 5],
        (2, 4) => [1, 1, 3, 4, 5, 7],
        (2, 5) => [2, 2, 5, 6, 8, 10],
        (3, 4) => [1, 1, 1, 2, 2, 4],
        (3, 5) => [1, 1, 3, 4, 5, 7],
        (4, 5) => [1, 1, 1, 2, 3, 5],
        _ => unreachable!("fingers {low} and {high}"),
    }
}

fn outside(value: i32, low: i32, high: i32) -> f64 {
    f64::from((low - value).max(value - high).max(0))
}

fn span_cost(low: usize, high: usize, span: i32, held: bool) -> f64 {
    let [
        min_practical,
        min_comfortable,
        min_relaxed,
        max_relaxed,
        max_comfortable,
        max_practical,
    ] = crate::difficulty::spans(low, high);
    let cost = crate::difficulty::outside(span, min_relaxed, max_relaxed)
        + 2.0 * crate::difficulty::outside(span, min_comfortable, max_comfortable);
    let beyond = crate::difficulty::outside(span, min_practical, max_practical);
    if beyond == 0.0 {
        return cost;
    }
    if held {
        return cost + UNPLAYABLE_PER_SEMITONE * beyond;
    }
    // Between separate attacks the whole hand can jump, so the cost must not grow like a stretch.
    let edge = if span < min_practical {
        min_practical
    } else {
        max_practical
    };
    crate::difficulty::span_cost(low, high, edge, false) + 2.0 + 0.4 * beyond
}

fn move_cost(finger: usize, pitch: i32, next_finger: usize, next_pitch: i32) -> f64 {
    let span = next_pitch - pitch;
    match (finger.cmp(&next_finger), span) {
        (std::cmp::Ordering::Equal, 0) => 0.5,
        (std::cmp::Ordering::Equal, _) => 4.0 + 0.4 * f64::from(span.abs()),
        (_, 0) => 1.5,
        (std::cmp::Ordering::Less, _) => crate::difficulty::span_cost(finger, next_finger, span, false),
        (std::cmp::Ordering::Greater, _) => crate::difficulty::span_cost(next_finger, finger, -span, false),
    }
}

fn is_black(pitch: i32) -> bool {
    matches!(pitch.abs() % 12, 1 | 3 | 6 | 8 | 10)
}

fn shape_cost(fingers: &[usize], pitches: &[i32]) -> f64 {
    let mut cost = ATTACK_COST + 0.3 * (pitches.len() - 1) as f64;
    for (&finger, &pitch) in fingers.iter().zip(pitches) {
        cost += match finger {
            4 => 0.4,
            5 => 0.2,
            _ => 0.0,
        };
        if finger == 1 && crate::difficulty::is_black(pitch) {
            cost += 1.0;
        }
    }
    for i in 0..pitches.len() {
        for j in i + 1..pitches.len() {
            cost += crate::difficulty::span_cost(fingers[i], fingers[j], pitches[j] - pitches[i], true)
                / (pitches.len() - 1) as f64;
        }
    }
    cost
}

fn transition_cost(from: (&[usize], &[i32]), to: (&[usize], &[i32])) -> f64 {
    let pairs = from.0.iter().zip(from.1).flat_map(|(&a, &p)| {
        to.0.iter()
            .zip(to.1)
            .map(move |(&b, &q)| crate::difficulty::move_cost(a, p, b, q))
    });
    crate::sum::sum(pairs) / (from.0.len() * to.0.len()) as f64
}

/// Every choice of this many fingers, in dictionary order. None of more than a hand has.
pub(crate) fn finger_choices(count: usize) -> &'static [Vec<usize>] {
    static CHOICES: std::sync::LazyLock<[Vec<Vec<usize>>; 6]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|count| {
            let mut choices: Vec<Vec<usize>> = (0_u32..32)
                .filter(|mask| mask.count_ones() as usize == count)
                .map(|mask| (1..=5).filter(|finger| mask >> (finger - 1) & 1 == 1).collect())
                .collect();
            choices.sort();
            choices
        })
    });
    CHOICES.get(count).map_or(&[], |choices| choices)
}

/// The first of the smallest, where `Iterator::min_by` also gives the first but cannot compare floats by itself.
pub(crate) fn cheapest(costs: &[f64]) -> usize {
    (0..costs.len()).fold(0, |best, i| if costs[i] < costs[best] { i } else { best })
}

struct Shapes {
    pitches: Vec<i32>,
    options: Vec<(&'static [usize], f64)>,
}

fn shapes_of(chord: &crate::difficulty::Chord, hand: crate::note::Hand) -> crate::difficulty::Shapes {
    let mut real = chord.pitches.clone();
    real.sort_unstable();
    // The left hand is the mirror image. 120 keeps octaves aligned, but mirroring moves the black keys
    // (C -> C, D -> Bb), so shape costs must see the real pitches.
    let pitches: Vec<i32> = match hand {
        crate::note::Hand::Right => real.clone(),
        crate::note::Hand::Left => {
            real.reverse();
            real.iter().map(|p| 120 - p).collect()
        }
    };
    let black = |pitch: i32| f64::from(u8::from(crate::difficulty::is_black(pitch)));
    let options = crate::difficulty::finger_choices(pitches.len())
        .iter()
        .map(|fingers| {
            let thumb = if fingers[0] == 1 {
                black(real[0]) - black(pitches[0])
            } else {
                0.0
            };
            let cost = crate::difficulty::shape_cost(fingers, &pitches) + thumb;
            (&fingers[..], cost)
        })
        .collect();
    crate::difficulty::Shapes { pitches, options }
}

/// The cheapest fingering for a sequence of chords.
///
/// # Panics
///
/// More than five simultaneous notes cannot be fingered, so callers must reduce them first.
pub fn finger_hand(chords: &[crate::difficulty::Chord], hand: crate::note::Hand) -> crate::difficulty::Fingering {
    let shapes: Vec<_> = chords.iter().map(|c| crate::difficulty::shapes_of(c, hand)).collect();
    let Some(first) = shapes.first() else {
        return crate::difficulty::Fingering::default();
    };
    assert!(shapes.iter().all(|s| !s.options.is_empty()), "a hand has five fingers");

    let mut totals: Vec<f64> = first.options.iter().map(|(_, cost)| *cost).collect();
    let mut back = Vec::new();
    for pair in shapes.windows(2) {
        let (before, after) = (&pair[0], &pair[1]);
        let mut pointers = Vec::new();
        let next = after.options.iter().map(|(fingers, shape)| {
            let ways = before.options.iter().zip(&totals).map(|((previous, _), total)| {
                total + crate::difficulty::transition_cost((previous, &before.pitches), (fingers, &after.pitches))
            });
            let better = |best: (usize, f64), way: (usize, f64)| if way.1 < best.1 { way } else { best };
            let (best, cost) = ways.enumerate().reduce(better).expect("a hand has fingers");
            pointers.push(best);
            cost + shape
        });
        totals = next.collect();
        back.push(pointers);
    }

    let mut path = vec![crate::difficulty::cheapest(&totals)];
    for pointers in back.iter().rev() {
        path.push(pointers[path[path.len() - 1]]);
    }
    path.reverse();

    let fingers: Vec<Vec<usize>> = path
        .iter()
        .zip(&shapes)
        .map(|(&i, s)| s.options[i].0.to_vec())
        .collect();
    let costs = (0..path.len())
        .map(|i| {
            let shape = shapes[i].options[path[i]].1;
            if i == 0 {
                return shape;
            }
            let from = (fingers[i - 1].as_slice(), shapes[i - 1].pitches.as_slice());
            shape + crate::difficulty::transition_cost(from, (&fingers[i], &shapes[i].pitches))
        })
        .collect();
    crate::difficulty::Fingering { fingers, costs }
}
