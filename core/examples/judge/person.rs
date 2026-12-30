//! Puts what a person plays in their own time onto the beats of the song.
//!
//! People keep a tempo, or drift slowly away from it, and they leave out whole passages. So the song is laid over the
//! person's time in groups of beats. Each goes on from the one before at nearly the same rate, or comes after a jump.
//! Warping one onto the other moment by moment cannot tell where in a chord it is, because all its moments are alike.

/// Seconds. The person's time is divided into these.
const CELL: f64 = 0.04;
/// Beats that are placed together.
const GROUP: usize = 4;
/// The seconds that the person needs for a second of the song, in steps around 1.
const RATES: usize = 21;
const RATE_STEP: f64 = 1.025;
/// What it takes for a group to have a place at all, to begin a cell earlier or later, to be played at another rate, or
/// to come after a jump: how much likelier the notes have to become by that, as a logarithm.
const PLACED: f32 = 1.5;
const SHIFTED: f32 = 1.0;
const FASTER: f32 = 2.0;
/// With 20, pieces of other songs find a place more often. With 45, short passages that differ are bridged.
const JUMP: f32 = 30.0;
/// The ways into a group from the one before: change of rate, cells later, and what it takes.
const WAYS: [(isize, isize, f32); 5] = [
    (0, 0, 0.0),
    (0, 1, SHIFTED),
    (0, -1, SHIFTED),
    (1, 0, FASTER),
    (-1, 0, FASTER),
];
const AFTER_JUMP: u8 = WAYS.len() as u8;
/// The state between two passages, after those of the rates, and how it goes on. Any other way into it is the rate of
/// the group that a passage ends with.
const APART: usize = RATES;
const SONG_ALONE: u8 = RATES as u8;
const PERSON_ALONE: u8 = SONG_ALONE + 1;

/// How often a note of the tune, and a tone of a chord where it begins, is struck by a person who plays the song.
const STRUCK: [f32; 2] = [0.6, 0.4];
/// Cells to each side in which a note is still on time.
const NEAR: usize = 2;

/// Start and end in seconds, pitch and velocity.
pub type Played = Vec<(f64, f64, i32, i32)>;

/// What of the song a person would strike: time, pitch class, and which of `STRUCK`.
type Expected = (f64, usize, usize);

pub struct Aligned {
    /// Beats and pitches of the person's notes, in the key of the song. What the song does not have is left out.
    pub notes: Vec<(f64, i32)>,
    /// From which beat to which the person plays the song.
    pub passages: Vec<(f64, f64)>,
    /// How much likelier the notes of the song are in these places than elsewhere, as a mean of logarithms and less
    /// what the places took, times the share of the person's notes that have a place.
    pub certainty: f64,
}

impl Aligned {
    /// Nine recordings came to 0.47 and more beside their own songs, and to 0.04 at most beside each other's.
    pub fn is_sure(&self) -> bool {
        self.certainty >= 0.1
    }

    /// Whether the person plays all of this, but for a few beats at its edges.
    pub fn plays(&self, from: f64, to: f64) -> bool {
        let edge = GROUP as f64;
        self.passages.iter().any(|p| p.0 <= from + edge && p.1 >= to - edge)
    }
}

fn expected(lead: &crate::score::Lead) -> Vec<Expected> {
    // Not the score, or another conversion would seem to be heard differently.
    let tune = lead.vocal.iter().chain(&lead.instrumental);
    let tune = tune.map(|n| (n.0, n.2.rem_euclid(12) as usize, 0));
    let chords = lead.chords.iter();
    let chords = chords.flat_map(|c| c.tones.iter().map(|t| (c.start, t.rem_euclid(12) as usize, 1)));
    let mut all: Vec<_> = tune.chain(chords).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

/// Semitones from the person's key up to that of the song.
fn transposed(expected: &[Expected], played: &[(f64, f64, i32, i32)]) -> i32 {
    let (mut song, mut person) = ([0.0; 12], [0.0; 12]);
    expected.iter().for_each(|e| song[e.1] += 1.0);
    played.iter().for_each(|n| person[n.2.rem_euclid(12) as usize] += 1.0);
    let alike = |up: i32| -> f64 {
        (0..12)
            .map(|i| song[(i + up).rem_euclid(12) as usize] * person[i as usize])
            .sum()
    };
    (-5..=6).max_by(|a, b| alike(*a).total_cmp(&alike(*b))).unwrap()
}

/// How much likelier than by chance a note is struck in each cell, for each of `STRUCK` and each pitch class.
fn evidence(played: &[(f64, f64, i32, i32)], up: i32, cells: usize) -> Vec<Vec<f32>> {
    let mut on_time = vec![vec![0.0_f32; cells]; 12];
    for n in played {
        let (at, row) = (cell(n.0), &mut on_time[(n.2 + up).rem_euclid(12) as usize]);
        let near = at.saturating_sub(NEAR)..(at + NEAR + 1).min(cells);
        for c in near {
            row[c] = row[c].max(1.0 - at.abs_diff(c) as f32 / (NEAR + 1) as f32);
        }
    }
    let kinds = STRUCK.iter().flat_map(|share| {
        on_time.iter().map(move |row| {
            let chance = (row.iter().sum::<f32>() / cells as f32).clamp(0.001, 0.9 * share);
            let (hit, miss) = ((share / chance).ln(), ((1.0 - share) / (1.0 - chance)).ln());
            row.iter().map(|near| miss + (hit - miss) * near).collect()
        })
    });
    kinds.collect()
}

fn cell(seconds: f64) -> usize {
    (seconds.max(0.0) / CELL).round() as usize
}

fn rate(i: usize) -> f64 {
    RATE_STEP.powi(i as i32 - (RATES / 2) as i32)
}

pub fn on_beats(played: &[(f64, f64, i32, i32)], lead: &crate::score::Lead) -> Aligned {
    let beats = &lead.beats;
    let expected = expected(lead);
    let groups: Vec<(usize, usize)> = (0..beats.len() - 1)
        .step_by(GROUP)
        .map(|i| (i, (i + GROUP).min(beats.len() - 1)))
        .collect();
    let cells = cell(played.iter().map(|n| n.0).fold(0.0, f64::max)) + 2;
    let up = transposed(&expected, played);
    let evidence = evidence(played, up, cells);

    // The likeliest way to each state in each cell between two groups, and from where it came.
    let mut apart = vec![0.0_f32; cells];
    let mut starts = vec![apart.clone(); RATES];
    let mut came = vec![vec![]];
    for &(first, last) in &groups {
        let before = |beat: usize| expected.partition_point(|e| e.0 < beats[beat] - CELL);
        let own = &expected[before(first)..before(last)];
        let mut ends = vec![vec![f32::NEG_INFINITY; cells]; RATES];
        for (i, ends) in ends.iter_mut().enumerate() {
            let place = |time: f64| cell((time - beats[first]) * rate(i)).min(cells);
            let length = place(beats[last]);
            ends[length..].copy_from_slice(&starts[i][..cells - length]);
            ends[length..].iter_mut().for_each(|sum| *sum -= PLACED);
            for (time, class, kind) in own {
                let row = &evidence[12 * kind + class][place(*time)..];
                ends[length..].iter_mut().zip(row).for_each(|(sum, e)| *sum += e);
            }
        }
        let mut left = vec![SONG_ALONE; cells];
        for (i, ends) in ends.iter().enumerate() {
            for c in 0..cells {
                if ends[c] - JUMP > apart[c] {
                    (apart[c], left[c]) = (ends[c] - JUMP, i as u8);
                }
            }
        }
        for c in 1..cells {
            if apart[c - 1] > apart[c] {
                (apart[c], left[c]) = (apart[c - 1], PERSON_ALONE);
            }
        }
        let mut ways = vec![vec![AFTER_JUMP; cells]; RATES];
        for i in 0..RATES {
            starts[i].copy_from_slice(&apart);
            for (way, (rates, later, cost)) in WAYS.iter().enumerate() {
                let Some(ends) = i.checked_add_signed(*rates).and_then(|other| ends.get(other)) else {
                    continue;
                };
                let (skip, keep) = (later.max(&0).unsigned_abs(), later.min(&0).unsigned_abs());
                for c in skip..cells - keep {
                    let reached = ends[c.wrapping_add_signed(-later)] - cost;
                    if reached > starts[i][c] {
                        (starts[i][c], ways[i][c]) = (reached, way as u8);
                    }
                }
            }
        }
        ways.push(left);
        came.push(ways);
    }

    // The way back. A passage has the beats between its groups, with the person's time.
    let mut passages: Vec<Vec<(usize, f64)>> = vec![];
    let (mut g, mut state, mut c) = (groups.len(), APART, cells - 1);
    while g > 0 {
        match (state, came[g][state][c]) {
            (APART, SONG_ALONE) => {
                g -= 1;
                continue;
            }
            (APART, PERSON_ALONE) => {
                c -= 1;
                continue;
            }
            (APART, rate) => {
                state = rate.into();
                passages.push(vec![(groups[g - 1].1, c as f64 * CELL)]);
            }
            (_, AFTER_JUMP) => {
                state = APART;
                continue;
            }
            (_, way) => {
                let (rates, later, _) = WAYS[usize::from(way)];
                (state, c) = (state.wrapping_add_signed(rates), c.wrapping_add_signed(-later));
            }
        }
        g -= 1;
        let (first, last) = groups[g];
        c -= cell((beats[last] - beats[first]) * rate(state));
        passages.last_mut().unwrap().push((first, c as f64 * CELL));
    }

    let pairs: Vec<_> = passages.iter().flat_map(|p| p.windows(2)).collect();
    let place = |time: f64| {
        let pair = pairs.iter().find(|w| (w[1].1 - CELL..w[0].1 - CELL).contains(&time))?;
        let [to, from] = [pair[0], pair[1]].map(|(beat, at)| (beats[beat], at));
        let share = (time - from.1) / (to.1 - from.1);
        Some(crate::score::beat(from.0 + share * (to.0 - from.0), beats))
    };
    let notes: Vec<_> = played.iter().filter_map(|n| Some((place(n.0)?, n.2 + up))).collect();
    let passages: Vec<_> = passages
        .iter()
        .rev()
        .map(|p| (p[p.len() - 1].0 as f64, p[0].0 as f64))
        .collect();
    let is_played = |e: &&Expected| {
        let at = crate::score::beat(e.0, beats);
        passages.iter().any(|p| (p.0..p.1).contains(&at))
    };
    let count = expected.iter().filter(is_played).count().max(1) * played.len().max(1);
    Aligned {
        certainty: f64::from(apart[cells - 1]) * notes.len() as f64 / count as f64,
        notes,
        passages,
    }
}
