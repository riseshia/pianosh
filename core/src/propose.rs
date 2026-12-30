//! Rank playable accompaniments once per passage so rejection can reuse the same ranking.
const TICKS: i32 = crate::note::TICKS;
const SIXTEENTH: i32 = TICKS / 4;
const LOW: i32 = crate::restyle::LOWEST_BASS;
const HIGH: i32 = crate::restyle::HIGHEST_CHORD;
type Pattern = Vec<Vec<Attack>>;
type Times = std::collections::BTreeSet<i32>;
type Marks = std::collections::BTreeSet<(i32, Option<i32>)>;

#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Attack {
    pub at: i32,
    pub length: i32,
    pub tones: Vec<usize>,
}
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Fill {
    pub bar: i32,
    pub at: i32,
    pub length: i32,
    pub pitch: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    Plain,
    Ninth,
    Seventh,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Bass {
    Plain,
    Walking,
    Pedal,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Right {
    AsWritten,
    Tune,
    TuneWithHarmony,
    Octaves,
    ThirdsAndSixths,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    Plain,
    Turn,
}
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Spec {
    /// The keys of the texts that describe it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub name: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figure: Option<String>,
    pub left: Pattern,
    pub color: Color,
    // Older proposals have neither a bass setting nor an editor key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bass: Option<Bass>,
    pub right: Right,
    pub fills: Vec<Fill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending: Option<Ending>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Passage {
    pub right: Vec<crate::note::Note>,
    pub left: Vec<crate::note::Note>,
    pub bars: Vec<crate::note::Bar>,
    pub first_number: i32,
    pub signatures: Vec<i32>,
    pub melody: Vec<crate::note::Note>,
    pub sung: Vec<crate::note::Note>,
}

struct Idea {
    figure: String,
    name: Vec<String>,
    pattern: Pattern,
    common: f64,
}
fn name(parts: &[&str]) -> Vec<String> {
    parts
        .iter()
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}
fn describe_rhythm(attacks: &[Attack], beats: i32) -> &'static str {
    let gaps: Times = attacks
        .iter()
        .enumerate()
        .map(|(i, a)| attacks.get(i + 1).map_or(4 * beats, |b| b.at) - a.at)
        .collect();
    if gaps == Times::from([2]) {
        "rhythm.eighths"
    } else if gaps == Times::from([4]) {
        "rhythm.quarters"
    } else if gaps.iter().all(|&g| g >= 8) {
        "rhythm.held"
    } else if attacks.iter().any(|a| a.at % 2 != 0) {
        "rhythm.sixteenths"
    } else if gaps.contains(&6) {
        "rhythm.dotted"
    } else if attacks.len() <= beats as usize {
        "rhythm.sparse"
    } else if 3 * attacks.len() >= 5 * beats as usize {
        "rhythm.dense"
    } else {
        ""
    }
}
fn describe_figure(pattern: &Pattern) -> &'static str {
    let attacks = pattern.iter().flatten();
    let single: Vec<_> = attacks
        .clone()
        .filter(|a| a.tones.len() == 1)
        .map(|a| a.tones[0])
        .collect();
    if single.is_empty() {
        return if attacks.clone().all(|a| matches!(&a.tones[..],[0,t] if *t>=3)) {
            "figure.bass-octave"
        } else {
            "figure.chords"
        };
    }
    if attacks.clone().any(|a| a.tones.len() > 1) {
        return if pattern[0][0].tones.len() > 1 {
            "figure.chord-then-broken"
        } else if single == [0] {
            "figure.bass-then-chord"
        } else if single.iter().all(|&t| t == 0) {
            "figure.bass-and-chord"
        } else {
            "figure.mixed"
        };
    }
    if single.iter().all(|&t| t <= 2) {
        "figure.narrow"
    } else if single.is_sorted() {
        "figure.rising"
    } else if single[1..].iter().rev().is_sorted() {
        "figure.falling"
    } else {
        "figure.wave"
    }
}
fn rhythms(beats: i32) -> std::collections::BTreeSet<Vec<i32>> {
    let pairs: &[&[i32]] = &[
        &[0],
        &[0, 4],
        &[0, 2, 4, 6],
        &[0, 6],
        &[0, 2, 4],
        &[0, 4, 6],
        &[0, 2, 6],
    ];
    let singles: &[&[i32]] = &[&[0], &[0, 2]];
    let groups = match beats {
        2 => vec![2],
        3 => vec![1, 2],
        4 => vec![2, 2],
        5 => vec![1, 2, 2],
        6 => vec![1, 2, 1, 2],
        _ => vec![1; beats as usize],
    };
    let mut result = std::collections::BTreeSet::new();
    // Only the two halves of a four-beat bar may differ. Repeated groups give the other meters shape.
    for first in if beats == 4 { pairs } else { singles } {
        for second in pairs {
            let mut at = 0;
            let mut rhythm = vec![];
            for &size in &groups {
                let part = if size == 1 || beats == 4 && at == 0 {
                    first
                } else {
                    second
                };
                rhythm.extend(part.iter().map(|s| s + at));
                at += 4 * size;
            }
            result.insert(rhythm);
        }
    }
    result
}

// Tone zero is the bass. Play the prefix once, then cycle through the rest.
struct Figure {
    once: &'static [&'static [usize]],
    again: &'static [&'static [usize]],
}
struct Genre {
    beats: i32,
    name: &'static str,
    bars: &'static [&'static [Strike]],
}
struct Strike(i32, &'static [usize], Option<i32>);
const FIGURES: &[Figure] = &[
    Figure {
        once: &[&[0], &[2], &[3], &[4], &[5], &[6]],
        again: &[&[5], &[6]],
    },
    Figure {
        once: &[],
        again: &[&[0], &[2], &[3], &[4], &[3], &[2]],
    },
    Figure {
        once: &[],
        again: &[&[0], &[2], &[1], &[2]],
    },
    Figure {
        once: &[],
        again: &[&[0], &[1, 2]],
    },
    Figure {
        once: &[],
        again: &[&[0], &[2, 3], &[2], &[2, 3]],
    },
    Figure {
        once: &[&[0]],
        again: &[&[1, 2]],
    },
    Figure {
        once: &[&[0]],
        again: &[&[2, 3]],
    },
    Figure {
        once: &[],
        again: &[&[0, 1, 2]],
    },
    Figure {
        once: &[],
        again: &[&[0, 3]],
    },
    Figure {
        once: &[&[0, 2]],
        again: &[&[3], &[2]],
    },
    Figure {
        once: &[&[0]],
        again: &[&[3], &[2], &[1]],
    },
];
const GENRES: &[Genre] = &[
    Genre {
        beats: 4,
        name: "genre.tresillo",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(6, &[1, 2], None),
            Strike(12, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.broken-tresillo",
        bars: &[&[Strike(0, &[0], None), Strike(6, &[2], None), Strike(12, &[3], None)]],
    },
    Genre {
        beats: 4,
        name: "genre.habanera",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(6, &[2], None),
            Strike(8, &[1, 2], None),
            Strike(12, &[2], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.charleston",
        bars: &[&[Strike(0, &[0, 1, 2], None), Strike(6, &[0, 1, 2], None)]],
    },
    Genre {
        beats: 4,
        name: "genre.cinquillo",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(4, &[1, 2], None),
            Strike(6, &[0], None),
            Strike(10, &[1, 2], None),
            Strike(12, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.march",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(4, &[1, 2], None),
            Strike(8, &[2], None),
            Strike(12, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.offbeat-chords",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(4, &[1, 2], None),
            Strike(12, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.anticipated-chords",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(4, &[1, 2], None),
            Strike(8, &[0], None),
            Strike(14, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.rock-bass",
        bars: &[&[
            Strike(0, &[0, 2], None),
            Strike(2, &[0], None),
            Strike(4, &[0], None),
            Strike(6, &[0], None),
            Strike(8, &[0], None),
            Strike(10, &[0], None),
            Strike(12, &[0], None),
            Strike(14, &[0], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.rock-riff",
        bars: &[&[
            Strike(0, &[0, 2], None),
            Strike(2, &[0, 2], None),
            Strike(4, &[0, 1], None),
            Strike(6, &[0, 2], None),
            Strike(8, &[0, 2], None),
            Strike(10, &[0, 2], None),
            Strike(12, &[0, 1], None),
            Strike(14, &[0, 2], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.syncopated-chords",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(2, &[1, 2], None),
            Strike(6, &[1, 2], None),
            Strike(10, &[1, 2], None),
            Strike(14, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.ostinato",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(2, &[2], None),
            Strike(4, &[3], None),
            Strike(6, &[1], None),
            Strike(8, &[3], None),
            Strike(10, &[2], None),
            Strike(12, &[3], None),
            Strike(14, &[1], None),
        ]],
    },
    Genre {
        beats: 4,
        name: "genre.stop-and-go",
        bars: &[
            &[
                Strike(0, &[0], None),
                Strike(4, &[1, 2], None),
                Strike(8, &[0], None),
                Strike(12, &[1, 2], None),
            ],
            &[Strike(0, &[0, 1, 2], Some(4))],
        ],
    },
    Genre {
        beats: 3,
        name: "genre.waltz",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(4, &[1, 2], None),
            Strike(8, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 3,
        name: "genre.broken-waltz",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(4, &[2], None),
            Strike(6, &[3], None),
            Strike(8, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 3,
        name: "genre.rock-bass",
        bars: &[&[
            Strike(0, &[0, 2], None),
            Strike(2, &[0], None),
            Strike(4, &[0], None),
            Strike(6, &[0], None),
            Strike(8, &[0], None),
            Strike(10, &[0], None),
        ]],
    },
    Genre {
        beats: 3,
        name: "genre.syncopated-chords",
        bars: &[&[
            Strike(0, &[0], None),
            Strike(2, &[1, 2], None),
            Strike(6, &[1, 2], None),
            Strike(10, &[1, 2], None),
        ]],
    },
    Genre {
        beats: 3,
        name: "genre.stop-and-go",
        bars: &[
            &[
                Strike(0, &[0], None),
                Strike(4, &[1, 2], None),
                Strike(8, &[1, 2], None),
            ],
            &[Strike(0, &[0, 1, 2], Some(4))],
        ],
    },
    Genre {
        beats: 3,
        name: "genre.two-bar-waltz",
        bars: &[
            &[
                Strike(0, &[0], None),
                Strike(4, &[1, 2], None),
                Strike(8, &[1, 2], None),
            ],
            &[
                Strike(0, &[2], None),
                Strike(4, &[1, 2], None),
                Strike(8, &[1, 2], None),
            ],
        ],
    },
];
fn patterns(beats: i32) -> Vec<Idea> {
    #[derive(serde::Deserialize)]
    struct Shared {
        beats: i32,
        songs: i32,
        bars: Pattern,
    }
    #[derive(serde::Deserialize)]
    struct Collection {
        patterns: Vec<Shared>,
    }
    let collection: Collection =
        serde_json::from_str(include_str!("../assets/patterns.json")).expect("embedded patterns must be valid");
    let shared: Vec<_> = collection.patterns.into_iter().filter(|p| p.beats == beats).collect();
    let most = (shared.iter().map(|p| p.songs).max().unwrap_or(2) as f64).ln();
    let mut ideas = vec![];
    for p in shared {
        let figure = describe_figure(&p.bars);
        ideas.push(Idea {
            figure: figure.into(),
            name: name(&[figure, describe_rhythm(&p.bars[0], beats)]),
            pattern: p.bars,
            common: (p.songs as f64).ln() / most,
        });
    }
    for genre in GENRES.iter().filter(|g| g.beats == beats) {
        for short in [false, true] {
            let pattern = genre
                .bars
                .iter()
                .map(|bar| {
                    bar.iter()
                        .enumerate()
                        .map(|(i, Strike(at, tones, length))| Attack {
                            at: *at,
                            tones: tones.to_vec(),
                            length: length.unwrap_or_else(|| {
                                if short && tones.len() > 1 {
                                    2
                                } else {
                                    bar.get(i + 1).map_or(4 * beats, |a| a.0) - at
                                }
                            }),
                        })
                        .collect()
                })
                .collect();
            ideas.push(Idea {
                figure: genre.name.into(),
                name: name(&[genre.name, if short { "rhythm.short" } else { "" }]),
                pattern,
                common: 0.5,
            });
        }
    }
    for times in rhythms(beats) {
        for shape in FIGURES {
            let mut pattern = vec![
                times
                    .iter()
                    .zip(shape.once.iter().chain(shape.again.iter().cycle()))
                    .enumerate()
                    .map(|(i, (&at, tones))| Attack {
                        at,
                        tones: tones.to_vec(),
                        length: times.get(i + 1).copied().unwrap_or(4 * beats) - at,
                    })
                    .collect::<Vec<_>>(),
            ];
            // A bar that strikes nothing but its bass has no chord.
            if pattern[0].iter().all(|a| a.tones == [0]) {
                continue;
            }
            let figure = describe_figure(&pattern);
            let rhythm = describe_rhythm(&pattern[0], beats);
            ideas.push(Idea {
                figure: figure.into(),
                name: name(&[figure, rhythm]),
                pattern: pattern.clone(),
                common: 0.3,
            });
            if times.len() > 2 && pattern[0].iter().any(|a| a.tones.len() > 1) {
                // Short chords after a bass keep their place in the rhythm but let the sound stop.
                for a in &mut pattern[0] {
                    if a.tones.len() > 1 {
                        a.length = 2;
                    }
                }
                ideas.push(Idea {
                    figure: format!("{figure} short"),
                    name: name(&[figure, rhythm, "rhythm.short"]),
                    pattern,
                    common: 0.3,
                });
            }
        }
    }
    ideas
}

fn following(tune: &[crate::note::Note], bars: &[crate::note::Bar]) -> Vec<Idea> {
    let mut gaps = vec![];
    let mut along = vec![];
    let mut late = vec![];
    for &bar in bars {
        let onsets: Times = crate::restyle::in_bar(tune, bar)
            .iter()
            .map(|n| ((n.start - bar.start) as f64 / SIXTEENTH as f64).round_ties_even() as i32)
            .collect();
        let length = 4 * bar.beats;
        let free: Vec<_> = (2..length)
            .step_by(2)
            .filter(|at| onsets.iter().all(|o| (at - o).abs() >= 2))
            .collect();
        let spaced: Vec<_> = free
            .iter()
            .copied()
            .enumerate()
            .filter(|&(i, at)| i == 0 || at - free[i - 1] > 2 || (at - free[0]) % 4 == 0)
            .take(4)
            .map(|(_, at)| at)
            .collect();
        let answer = |times: Vec<i32>| {
            let mut attacks = vec![Attack {
                at: 0,
                length: times.first().copied().unwrap_or(length),
                tones: vec![0],
            }];
            attacks.extend(times.into_iter().map(|at| Attack {
                at,
                length: 2,
                tones: vec![1, 2],
            }));
            attacks
        };
        gaps.push(answer(spaced));
        let mut together = vec![0];
        for &o in &onsets {
            if together.last().unwrap() + 3 <= o && o < length {
                together.push(o);
            }
        }
        together.push(length);
        along.push(
            together
                .windows(2)
                .map(|p| Attack {
                    at: p[0],
                    length: 2.max((p[1] - p[0]) / 2),
                    tones: vec![0, 2],
                })
                .collect(),
        );
        late.push(answer(
            onsets
                .iter()
                .filter(|&&o| o % 4 == 0 && o + 2 < length && !onsets.contains(&(o + 2)))
                .map(|o| o + 2)
                .collect(),
        ));
    }
    [("follow.gaps", gaps), ("follow.along", along), ("follow.late", late)]
        .into_iter()
        .map(|(name, pattern)| Idea {
            figure: name.into(),
            name: vec![name.into()],
            pattern,
            common: 0.5,
        })
        .collect()
}

fn overlaps(n: &crate::note::Note, start: i32, end: i32) -> bool {
    n.start < end && n.start + n.duration > start
}
fn neighboring(a: i32, b: i32) -> bool {
    matches!((a - b).rem_euclid(12), 1 | 11)
}
fn colored(change: &crate::restyle::Change, color: Color, sharps: i32, above: &[crate::note::Note]) -> i32 {
    let tones = &change.chord;
    let root = tones[0];
    let steps: &[i32] = match color {
        Color::Ninth => &[2],
        Color::Seventh => &[10, 11],
        Color::Plain => &[],
    };
    for step in steps {
        let added = (root + step).rem_euclid(12);
        // A semitone against the tune makes an added note sound wrong.
        if crate::key::in_key(added, sharps)
            && !tones.contains(&added)
            && tones.iter().any(|t| matches!((t - root).rem_euclid(12), 3 | 4))
            && !above
                .iter()
                .any(|n| overlaps(n, change.start, change.end) && neighboring(n.pitch, added))
        {
            return added;
        }
    }
    root
}
fn bass_pitch(root: i32) -> i32 {
    LOW + (root - LOW).rem_euclid(12)
}
fn with_turn(bar: &[Attack], beats: i32) -> Pattern {
    let last = 4 * (beats - 1);
    let mut ending: Vec<_> = bar
        .iter()
        .filter(|a| a.at < last)
        .cloned()
        .map(|mut a| {
            a.length = a.length.min(last - a.at);
            a
        })
        .collect();
    ending.extend([
        Attack {
            at: last,
            length: 2,
            tones: vec![3],
        },
        Attack {
            at: last + 2,
            length: 2,
            tones: vec![2],
        },
    ]);
    let mut pattern = vec![bar.to_vec(); 3];
    pattern.push(ending);
    pattern
}

struct Measure {
    own: Vec<crate::note::Note>,
    keep: bool,
    loudness: i32,
    harmony: crate::restyle::Harmony,
}
struct Known {
    passage: Passage,
    measures: Vec<Measure>,
    original: crate::lighten::Original,
    usual: i32,
    held: Vec<crate::note::Note>,
}
impl Passage {
    fn held(&self) -> Vec<crate::note::Note> {
        let start = self.bars[0].start;
        self.right
            .iter()
            .copied()
            .filter(|n| n.start < start && start < n.start + n.duration)
            .collect()
    }
    fn inside(&self, notes: &[crate::note::Note]) -> Vec<crate::note::Note> {
        self.bars
            .iter()
            .flat_map(|&b| crate::restyle::in_bar(notes, b))
            .collect()
    }
    fn index(&self, start: i32) -> usize {
        self.bars.partition_point(|b| b.start <= start).saturating_sub(1)
    }
}
impl Known {
    fn new(p: Passage) -> Self {
        assert!(
            !p.bars.is_empty() && p.signatures.len() == p.bars.len(),
            "a passage needs bars with key signatures"
        );
        let harmonies: Vec<_> = p
            .bars
            .iter()
            .map(|&b| crate::restyle::harmony(&p.right, &p.left, b))
            .collect();
        let original = crate::lighten::Original::new(&p.right, &p.left, &p.bars, &harmonies);
        let mut counts = std::collections::BTreeMap::new();
        for b in &p.bars {
            *counts.entry(b.beats).or_insert(0) += 1;
        }
        // Counter.most_common breaks ties by the first occurrence.
        let usual = p
            .bars
            .iter()
            .min_by_key(|b| std::cmp::Reverse(counts[&b.beats]))
            .unwrap()
            .beats;
        let sung: crate::arrange::NoteKeys = p.sung.iter().map(crate::arrange::key).collect();
        let voices =
            |notes: &[crate::note::Note]| notes.iter().filter(|n| sung.contains(&crate::arrange::key(n))).count();
        let measures = p
            .bars
            .iter()
            .zip(harmonies)
            .map(|(&bar, harmony)| {
                let own = crate::restyle::in_bar(&p.left, bar);
                let above = crate::restyle::in_bar(&p.right, bar);
                // The tune must not be lost where the left hand has it.
                let keep = above.is_empty() || voices(&own) > voices(&above);
                let loudness = (own.iter().map(|n| n.velocity).sum::<i32>() as f64 / own.len().max(1) as f64)
                    .round_ties_even() as i32;
                Measure {
                    own,
                    keep,
                    loudness,
                    harmony,
                }
            })
            .collect();
        Self {
            measures,
            original,
            usual,
            held: p.held(),
            passage: p,
        }
    }

    fn accompaniment(
        &self,
        pattern: &Pattern,
        color: Color,
        right: &[crate::note::Note],
    ) -> (Vec<crate::note::Note>, Times) {
        let mut result = vec![];
        let mut kept = Times::new();
        for (i, m) in self.measures.iter().enumerate() {
            if m.own.is_empty() {
                continue;
            }
            if m.keep {
                result.extend_from_slice(&m.own);
                kept.extend(m.own.iter().map(|n| n.start));
                continue;
            }
            let bar = self.passage.bars[i];
            let end_bar = crate::restyle::bar_end(bar);
            let over: Vec<_> = self
                .held
                .iter()
                .chain(right)
                .copied()
                .filter(|n| overlaps(n, bar.start, end_bar))
                .collect();
            let mut attacks = std::collections::BTreeMap::new();
            for a in &pattern[i % pattern.len()] {
                if a.at < 4 * bar.beats {
                    let length = if bar.beats > self.usual && a.at + a.length == 4 * self.usual {
                        4 * bar.beats
                    } else {
                        a.length
                    };
                    attacks.insert(bar.start + a.at * SIXTEENTH, (length, &a.tones));
                }
            }
            let Some((_, &first)) = attacks.first_key_value() else {
                continue;
            };
            // Striking every change breaks the rhythm, but a longer wait would leave a hole.
            for h in &m.harmony {
                if attacks.range(h.start..h.end.min(h.start + TICKS)).next().is_none() {
                    attacks.insert(h.start, first);
                }
            }
            let mut announced = None;
            let mut strikes = attacks.into_iter().peekable();
            while let Some((start, (length, tones))) = strikes.next() {
                let Some(h) = m
                    .harmony
                    .iter()
                    .find(|h| h.start <= start && start < h.end && !h.chord.is_empty())
                else {
                    continue;
                };
                let end = (start + length * SIXTEENTH)
                    .min(strikes.peek().map_or(end_bar, |a| a.0))
                    .min(h.end);
                let bass = bass_pitch(h.bass);
                let ceiling = over
                    .iter()
                    .filter(|n| overlaps(n, start, end))
                    .map(|n| n.pitch)
                    .fold(HIGH + 1, i32::min);
                let instead = colored(h, color, self.passage.signatures[i], &over);
                let mut reachable = vec![];
                if bass < ceiling {
                    reachable.push(bass);
                    reachable.extend((bass + 3..ceiling).filter(|p| {
                        h.chord.iter().any(|&t| {
                            p % 12
                                == if t == h.chord[0] && h.chord.len() > 2 {
                                    instead
                                } else {
                                    t
                                }
                        })
                    }));
                }
                // A new chord without its bass would be heard as part of the old one.
                let mut struck = tones.clone();
                if announced != Some(h.start) && !struck.contains(&0) {
                    if struck.len() == 1 {
                        struck.clear();
                    }
                    struck.insert(0, 0);
                }
                announced = Some(h.start);
                if reachable.is_empty() && struck.contains(&0) {
                    reachable.extend([bass - 12, bass - 24].into_iter().find(|&p| p >= 21 && p < ceiling));
                    struck = vec![0];
                }
                if reachable.is_empty() {
                    continue;
                }
                // Wide figures turn back at the top instead of leaving holes.
                let pitches: Times = struck
                    .into_iter()
                    .map(|t| {
                        reachable[if t < reachable.len() {
                            t
                        } else {
                            (2 * reachable.len() - 2).saturating_sub(t)
                        }]
                    })
                    .collect();
                if let Some(&lowest) = pitches.first() {
                    result.extend(pitches.into_iter().take_while(|p| p - lowest <= 12).map(|pitch| {
                        crate::note::Note {
                            start,
                            duration: end - start,
                            pitch,
                            velocity: m.loudness,
                            onset: 0.,
                        }
                    }));
                }
            }
        }
        (result, kept)
    }

    fn bass_line(&self, left: Vec<crate::note::Note>, kept: &Times, kind: Bass) -> Vec<crate::note::Note> {
        if kind == Bass::Plain {
            return left;
        }
        let mut groups: std::collections::BTreeMap<_, _> = crate::note::group_by_start(&left).into_iter().collect();
        // The rhythm may strike a chord a little after it begins.
        let struck: Vec<_> = self
            .measures
            .iter()
            .flat_map(|m| &m.harmony)
            .map(|h| (groups.range(h.start..h.end).next().map_or(h.start, |(&s, _)| s), h))
            .collect();
        let p = &self.passage;
        if kind == Bass::Walking {
            let begins: Times = struck.iter().map(|x| x.0).collect();
            for pair in struck.windows(2) {
                let (start, following) = pair[1];
                let bass = pair[0].1.bass;
                let Some((&before, group)) = groups
                    .range(start - TICKS..start)
                    .rev()
                    .find(|(s, _)| !begins.contains(s) && !kept.contains(s))
                else {
                    continue;
                };
                if following.bass == bass || group.len() > 1 {
                    continue;
                }
                let Some(target) = groups.get(&start).map(|g| g[0].pitch) else {
                    continue;
                };
                let direction = if bass_pitch(bass) < target { -1 } else { 1 };
                if let Some(step) = (1..=2)
                    .map(|i| target + direction * i)
                    .find(|&pitch| crate::key::in_key(pitch, p.signatures[p.index(before)]))
                {
                    groups.get_mut(&before).unwrap()[0].pitch = step;
                }
            }
        } else {
            // The bass distinguishes a major key from its relative minor.
            let major = (p.signatures[0] * 7).rem_euclid(12);
            let minor = (major + 9) % 12;
            let count = |root| struck.iter().filter(|(_, h)| h.bass == root).count();
            if count(major) + count(minor) == 0 {
                return left;
            }
            let tonic = bass_pitch(if count(major) >= count(minor) { major } else { minor });
            for (start, h) in struck {
                if kept.contains(&start) || h.chord.iter().any(|&t| neighboring(t, tonic)) {
                    continue;
                }
                let Some(group) = groups.get_mut(&start) else { continue };
                if group[0].pitch >= LOW + 12 {
                    continue;
                }
                // Alone, the held bass would hide that the chord changed.
                let upper = |n: &crate::note::Note| (tonic + 3..=tonic + 12).contains(&n.pitch);
                if group.len() == 1 || group[1..].iter().any(upper) {
                    let mut notes = vec![crate::note::Note {
                        pitch: tonic,
                        ..group[0]
                    }];
                    notes.extend(group[1..].iter().copied().filter(upper));
                    *group = notes;
                }
            }
        }
        groups.into_values().flatten().collect()
    }

    fn right_hand(&self, kind: Right) -> Vec<crate::note::Note> {
        let p = &self.passage;
        if kind == Right::AsWritten {
            return p.inside(&p.right);
        }
        let tune = crate::restyle::tune_line(&p.right, &p.bars, &p.melody, kind == Right::TuneWithHarmony, &p.sung);
        let steps: &[i32] = match kind {
            Right::Octaves => &[12],
            Right::ThirdsAndSixths => &[8, 9, 3, 4],
            _ => return tune,
        };
        let mut result = vec![];
        for (start, group) in crate::note::group_by_start(&tune) {
            result.extend_from_slice(&group);
            let top = group[0];
            if group.len() != 1 || start % TICKS != 0 || top.duration < TICKS {
                continue;
            }
            let chord = self
                .measures
                .iter()
                .flat_map(|m| &m.harmony)
                .find(|h| h.start <= start && start < h.end);
            for step in steps {
                let pitch = top.pitch - step;
                let mut duration = top.duration;
                if kind != Right::Octaves {
                    let Some(h) = chord.filter(|h| h.chord.contains(&pitch.rem_euclid(12))) else {
                        continue;
                    };
                    duration = duration.min(h.end - start);
                }
                result.push(crate::note::Note { pitch, duration, ..top });
                break;
            }
        }
        if kind == Right::ThirdsAndSixths {
            result = crate::note::group_by_start(&result)
                .into_iter()
                .flat_map(|(_, group)| {
                    let last = group.len() - 1;
                    group.into_iter().enumerate().filter_map(move |(i, n)| {
                        (i == last
                            || self
                                .original
                                .allowed(n.start, n.duration)
                                .contains(&n.pitch.rem_euclid(12)))
                        .then_some(n)
                    })
                })
                .collect();
        }
        result
    }

    fn hands(&self, spec: &Spec) -> crate::arrange::HandPair {
        let p = &self.passage;
        let turn;
        let pattern = if spec.ending == Some(Ending::Turn) {
            turn = with_turn(&spec.left[0], p.bars[0].beats);
            &turn
        } else {
            &spec.left
        };
        let mut right = self.right_hand(spec.right);
        let mut fills = spec.fills.clone();
        fills.sort_by_key(|f| (f.bar, f.at));
        for f in fills {
            let i = (f.bar - p.first_number) as usize;
            let Some(&bar) = p.bars.get(i) else { continue };
            let start = bar.start + f.at * SIXTEENTH;
            if !(60..=88).contains(&f.pitch)
                || !crate::key::in_key(f.pitch, p.signatures[i])
                || !(bar.start..crate::restyle::bar_end(bar)).contains(&start)
                || right.iter().any(|n| n.start <= start && start < n.start + n.duration)
            {
                continue;
            }
            let end = right.iter().map(|n| n.start).filter(|&s| s > start).fold(
                (start + f.length.max(1) * SIXTEENTH).min(crate::restyle::bar_end(*p.bars.last().unwrap())),
                i32::min,
            );
            right.push(crate::note::Note {
                start,
                duration: end - start,
                pitch: f.pitch,
                velocity: 74,
                onset: 0.,
            });
        }
        right.sort_by_key(|n| (n.start, n.pitch));
        let (left, kept) = self.accompaniment(pattern, spec.color, &right);
        let mut left = self.bass_line(left, &kept, spec.bass.unwrap_or(Bass::Plain));
        crate::note::rest(&mut left, &crate::note::silences(&p.right, &p.left));
        self.with_sung(crate::arrange::separate_hands(
            right,
            self.original.corrected(&left, &kept, LOW, HIGH),
        ))
    }

    /// Each sung note where it was written, in the hand that had it, whatever became of it in the proposal.
    fn with_sung(&self, (mut right, mut left): crate::arrange::HandPair) -> crate::arrange::HandPair {
        let p = &self.passage;
        if p.sung.is_empty() {
            return (right, left);
        }
        let sung: std::collections::BTreeSet<_> = p.sung.iter().map(|n| (n.start, n.pitch)).collect();
        let is_sung = |n: &crate::note::Note| sung.contains(&(n.start, n.pitch));
        let own = |hand: &[crate::note::Note]| -> Vec<_> { p.inside(hand).into_iter().filter(is_sung).collect() };
        let (above, mut below) = (own(&p.right), own(&p.left));
        below.retain(|n| above.iter().all(|m| (m.start, m.pitch) != (n.start, n.pitch)));
        // Below a sung note of the left hand, the right hand would push it into another octave.
        right.retain(|n| {
            let mut crossed = below.iter().filter(|m| m.start == n.start);
            !is_sung(n) && crossed.all(|m| m.pitch < n.pitch)
        });
        left.retain(|n| {
            let mut crossed = above.iter().filter(|m| m.start == n.start);
            !is_sung(n) && crossed.all(|m| m.pitch > n.pitch)
        });
        right.extend(above);
        left.extend(below);
        for hand in [&mut right, &mut left] {
            hand.sort_by_key(|n| (n.start, n.pitch));
        }
        (right, left)
    }

    fn connecting_notes(&self, tune: &[crate::note::Note]) -> Vec<Fill> {
        let mut fills = vec![];
        let p = &self.passage;
        for pair in crate::note::group_by_start(tune).windows(2) {
            let group = &pair[0].1;
            let following = pair[1].0;
            let silent = group.iter().map(|n| n.start + n.duration).max().unwrap();
            if following - silent < 2 * TICKS || following % (TICKS / 2) != 0 {
                continue;
            }
            let steps = 4.min((following - silent) / (TICKS / 2) - 1) as usize;
            let target = pair[1].1.last().unwrap().pitch;
            let up = group.last().unwrap().pitch <= target;
            let mut walk: Vec<_> = (60..=88)
                .filter(|&pitch| {
                    crate::key::in_key(pitch, p.signatures[p.index(following)])
                        && if up { pitch < target } else { pitch > target }
                })
                .collect();
            if up {
                walk.reverse();
            }
            walk.truncate(steps);
            walk.reverse();
            for (k, &pitch) in walk.iter().enumerate() {
                let at = following - (walk.len() - k) as i32 * TICKS / 2;
                let bar = p.index(at);
                // The first note is heard alone against the chord, so it has to belong to it.
                if k == 0
                    && !self.measures[bar]
                        .harmony
                        .iter()
                        .any(|h| h.start <= at && at < h.end && h.chord.contains(&(pitch % 12)))
                {
                    break;
                }
                fills.push(Fill {
                    bar: p.first_number + bar as i32,
                    at: (at - p.bars[bar].start) / SIXTEENTH,
                    length: 2,
                    pitch,
                });
            }
        }
        fills
    }
}

pub fn realize(spec: &Spec, passage: &Passage) -> crate::arrange::HandPair {
    Known::new(passage.clone()).hands(spec)
}

fn marks(notes: &[crate::note::Note]) -> Marks {
    notes
        .iter()
        .flat_map(|n| [(n.start, None), (n.start, Some(n.pitch))])
        .collect()
}
fn sound(hands: &crate::arrange::HandPair) -> [std::collections::BTreeSet<(i32, i32, i32)>; 2] {
    [&hands.0, &hands.1].map(|hand| hand.iter().map(|n| (n.start, n.duration, n.pitch)).collect())
}
fn alike<T: Ord>(a: &std::collections::BTreeSet<T>, b: &std::collections::BTreeSet<T>) -> f64 {
    2. * a.intersection(b).count() as f64 / (a.len() + b.len()).max(1) as f64
}
fn share(hits: usize, total: usize) -> f64 {
    if total == 0 { 1. } else { hits as f64 / total as f64 }
}
fn fit(hands: &crate::arrange::HandPair, known: &Known) -> f64 {
    let (tune, notes) = hands;
    let starts = |notes: &[crate::note::Note]| notes.iter().map(|n| n.start).collect::<Times>();
    let struck = starts(notes);
    let groove = alike(&struck, &starts(&known.passage.left));
    // Beats on which the tune does not move are where an accompaniment keeps a song going.
    let moves = starts(tune);
    let waiting: Vec<_> = known
        .passage
        .bars
        .iter()
        .flat_map(|&bar| (bar.start..crate::restyle::bar_end(bar)).step_by(TICKS as usize))
        .filter(|b| !moves.contains(b))
        .collect();
    let answers = share(
        waiting
            .iter()
            .filter(|&&b| struck.range(b..b + TICKS).next().is_some())
            .count(),
        waiting.len(),
    );
    let clashes = notes
        .iter()
        .filter(|n| {
            tune.iter()
                .any(|t| neighboring(t.pitch, n.pitch) && overlaps(t, n.start, n.start + n.duration))
        })
        .count();
    let clear = (1. - 3. * share(clashes, notes.len())).max(0.);
    let mut heard = 0;
    let mut whole = 0;
    for h in known.measures.iter().flat_map(|m| &m.harmony) {
        let sounding: Times = notes
            .iter()
            .chain(tune)
            .filter(|n| overlaps(n, h.start, h.end))
            .map(|n| n.pitch.rem_euclid(12))
            .collect();
        heard += sounding.iter().filter(|t| h.chord.contains(t)).count();
        whole += h.chord.len();
    }
    // Below 48 close intervals sound like a rumble.
    let groups = crate::note::group_by_start(notes);
    let mud = groups
        .iter()
        .filter(|(_, group)| group.windows(2).any(|p| p[0].pitch < 48 && p[1].pitch - p[0].pitch < 5))
        .count();
    0.2 * groove + 0.2 * answers + 0.3 * clear + 0.2 * share(heard, whole) + 0.1 * (1. - share(mud, groups.len()))
}

struct Effort {
    peak: f64,
    total: f64,
}
fn effort(notes: &[crate::note::Note], hand: crate::note::Hand, seconds: f64) -> Effort {
    let chords: Vec<_> = crate::note::group_by_start(notes)
        .into_iter()
        .map(|(start, g)| crate::difficulty::Chord {
            time: start as f64,
            pitches: g.iter().map(|n| n.pitch).collect(),
        })
        .collect();
    let costs = crate::difficulty::finger_hand(&chords, hand).costs;
    // An average would hide a short passage that cannot be managed.
    let mut most = 0_f64;
    let mut total = 0.;
    let mut first = 0;
    for (chord, cost) in chords.iter().zip(&costs) {
        total += cost;
        while chords[first].time <= chord.time - 2. / seconds {
            total -= costs[first];
            first += 1;
        }
        most = most.max(total);
    }
    Effort {
        peak: most / 2.,
        total: crate::sum::sum(costs),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Broken,
    Rhythms,
    Chords,
}
fn family(figure: &str) -> Family {
    if matches!(
        figure,
        "figure.narrow" | "figure.rising" | "figure.falling" | "figure.wave"
    ) {
        Family::Broken
    } else if matches!(
        figure.strip_suffix(" short").unwrap_or(figure),
        "figure.bass-octave"
            | "figure.chords"
            | "figure.chord-then-broken"
            | "figure.bass-then-chord"
            | "figure.bass-and-chord"
            | "figure.mixed"
    ) {
        Family::Chords
    } else {
        Family::Rhythms
    }
}
pub struct Candidate {
    pub spec: Spec,
    pub hands: crate::arrange::HandPair,
    pub effort: f64,
    pub score: f64,
    marks: Marks,
}
impl Candidate {
    fn figure(&self) -> &str {
        self.spec
            .figure
            .as_deref()
            .expect("generated candidate always has a figure")
    }
}

struct Around {
    before: Vec<crate::note::Note>,
    after: Vec<crate::note::Note>,
}
impl Around {
    fn including(&self, notes: &[crate::note::Note]) -> Vec<crate::note::Note> {
        self.before.iter().chain(notes).chain(&self.after).copied().collect()
    }
}
pub struct Pool {
    known: Known,
    around: [Around; 2],
    known_issues: Vec<crate::playability::Issue>,
    seconds: f64,
    tune: Vec<crate::note::Note>,
    limits: [f64; 2],
    most_notes: f64,
    following: Vec<Idea>,
    candidates: std::sync::OnceLock<Vec<Candidate>>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct ProposalError;
impl std::fmt::Display for ProposalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("everything that can be proposed here has been")
    }
}
impl std::error::Error for ProposalError {}

#[derive(Clone, Copy)]
enum Variation {
    Color(Color),
    Bass(Bass),
    Right(Right),
    Turn,
}

impl Pool {
    pub fn new(p: &Passage, seconds_per_beat: f64) -> Self {
        assert!(
            !p.bars.is_empty() && seconds_per_beat > 0.,
            "a pool needs bars and a positive tempo"
        );
        let begin = p.bars[0].start;
        let end = crate::restyle::bar_end(*p.bars.last().unwrap());
        // The hands have to get to and from neighbouring passages.
        let around = [&p.right, &p.left].map(|hand| Around {
            before: hand
                .iter()
                .copied()
                .filter(|n| (begin - 2 * TICKS..begin).contains(&n.start))
                .collect(),
            after: hand
                .iter()
                .copied()
                .filter(|n| (end..end + 2 * TICKS).contains(&n.start))
                .collect(),
        });
        let right = p.inside(&p.right);
        let left = p.inside(&p.left);
        let seconds = seconds_per_beat / TICKS as f64;
        let known_issues =
            crate::playability::find_issues(&around[0].including(&right), &around[1].including(&left), seconds);
        let mut local_right = p.held();
        local_right.extend_from_slice(&right);
        let known = Known::new(Passage {
            right: local_right,
            left,
            bars: p.bars.clone(),
            first_number: p.first_number,
            signatures: p.signatures.clone(),
            melody: p.melody.clone(),
            sung: p.sung.clone(),
        });
        let tune = known.right_hand(Right::Tune);
        let kept: Vec<_> = known
            .measures
            .iter()
            .filter(|m| m.keep)
            .flat_map(|m| m.own.iter().copied())
            .collect();
        let limit = |notes, own, side| {
            let hardest = effort(notes, side, seconds).peak;
            // What belongs to the tune stays, however hard it is.
            hardest
                .min(20_f64.max(0.6 * hardest))
                .max(effort(own, side, seconds).peak)
                + 0.01
        };
        let limits = [
            limit(&right, &tune, crate::note::Hand::Right),
            limit(&known.passage.left, &kept, crate::note::Hand::Left),
        ];
        // In a blind test everything busier than this next to the original was disliked.
        let most_notes = 1.5
            * known
                .passage
                .left
                .len()
                .max(p.bars.iter().map(|b| b.beats as usize).sum()) as f64;
        let following = following(&tune, &p.bars);
        Self {
            known,
            around,
            known_issues,
            seconds,
            tune,
            limits,
            most_notes,
            following,
            candidates: std::sync::OnceLock::new(),
        }
    }
    fn unplayable(&self, hands: &crate::arrange::HandPair) -> bool {
        crate::playability::find_issues(
            &self.around[0].including(&hands.0),
            &self.around[1].including(&hands.1),
            self.seconds,
        )
        .iter()
        .any(|issue| !self.known_issues.contains(issue))
    }
    fn manageable(&self, hands: &crate::arrange::HandPair) -> bool {
        hands.1.len() as f64 <= self.most_notes
            && !self.unplayable(hands)
            && effort(&hands.0, crate::note::Hand::Right, self.seconds).peak <= self.limits[0]
            && effort(&hands.1, crate::note::Hand::Left, self.seconds).peak <= self.limits[1]
    }

    pub fn candidates(&self) -> &[Candidate] {
        self.candidates.get_or_init(|| self.rank())
    }
    fn rank(&self) -> Vec<Candidate> {
        let mut sounds = std::collections::BTreeSet::new();
        let mut found = vec![];
        let ideas = patterns(self.known.usual);
        for idea in ideas.iter().chain(&self.following) {
            let (notes, kept) = self.known.accompaniment(&idea.pattern, Color::Plain, &self.tune);
            let hands = crate::arrange::separate_hands(
                self.tune.clone(),
                self.known.original.corrected(&notes, &kept, LOW, HIGH),
            );
            let marks = marks(&hands.1);
            if marks.is_empty() || hands.1.len() as f64 > self.most_notes || !sounds.insert(marks.clone()) {
                continue;
            }
            let spec = Spec {
                name: idea.name.clone(),
                figure: Some(idea.figure.clone()),
                left: idea.pattern.clone(),
                color: Color::Plain,
                bass: Some(Bass::Plain),
                right: Right::Tune,
                fills: vec![],
                ending: None,
                key: None,
            };
            let score = fit(&hands, &self.known) + 0.15 * idea.common;
            found.push(Candidate {
                spec,
                hands,
                effort: 0.,
                score,
                marks,
            });
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut chosen: Vec<Candidate> = vec![];
        for mut c in found {
            // Finding fingerings is slow, and nobody will reject proposals often enough to see them all.
            let kind = family(c.figure());
            if chosen.iter().filter(|x| family(x.figure()) == kind).count() >= 24
                || chosen.iter().filter(|x| x.figure() == c.figure()).count() >= 5
                || self.unplayable(&c.hands)
            {
                continue;
            }
            // All have the same right hand, already known to be manageable.
            let cost = effort(&c.hands.1, crate::note::Hand::Left, self.seconds);
            if cost.peak <= self.limits[1] {
                c.effort = cost.total;
                chosen.push(c);
            }
        }
        chosen
    }

    pub fn adapted(&self, spec: &Spec) -> Spec {
        let mut result = spec.clone();
        if let Some(idea) = self
            .following
            .iter()
            .find(|idea| Some(&idea.figure) == spec.figure.as_ref())
        {
            result.left = idea.pattern.clone();
        }
        if !result.fills.is_empty() {
            result.fills.clear();
            result.fills = self.known.connecting_notes(&self.known.hands(&result).0);
        }
        result
    }

    fn best(
        &self,
        level: usize,
        kind: Family,
        known: &[Marks],
        shown: &[Option<String>],
        already: usize,
    ) -> Vec<&Candidate> {
        let mut free: Vec<_> = self.candidates().iter().filter(|c| !known.contains(&c.marks)).collect();
        let now = &shown[shown.len() - already..];
        if free.iter().any(|c| !now.contains(&c.spec.figure)) {
            free.retain(|c| !now.contains(&c.spec.figure));
        }
        if free.is_empty() {
            return free;
        }
        let any_family = !free.iter().any(|c| family(c.figure()) == kind);
        let included = |c: &Candidate| any_family || family(c.figure()) == kind;
        let mut efforts: Vec<_> = free.iter().filter(|c| included(c)).map(|c| c.effort).collect();
        efforts.sort_by(f64::total_cmp);
        let cutoff = |k| efforts[(efforts.len() - 1).min(efforts.len() * k / 3)];
        let range = cutoff(level)..=cutoff(level + 1);
        // Keep the others in reserve when every varied option sounds like an earlier proposal.
        let mut ranked: Vec<_> = free
            .into_iter()
            .map(|c| {
                let score = c.score
                    - 0.4 * known.iter().map(|k| alike(&c.marks, k)).fold(0., f64::max)
                    - 0.12 * shown.iter().filter(|s| **s == c.spec.figure).count() as f64;
                (included(c) && range.contains(&c.effort), score, c)
            })
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.total_cmp(&a.1)));
        ranked.into_iter().map(|(_, _, c)| c).collect()
    }

    fn dressed(&self, spec: &Spec, level: usize, turn: usize) -> Spec {
        let turn = turn + level;
        let mut result = spec.clone();
        let mut hands = self.known.hands(spec);
        let mut try_ideas = |ideas: &[(&str, Variation)]| {
            // Rotate the first idea so the same variation doesn't come with every proposal.
            for &(label, change) in ideas.iter().cycle().skip(turn % ideas.len()).take(ideas.len()) {
                let mut option = result.clone();
                match change {
                    Variation::Color(color) => option.color = color,
                    Variation::Bass(bass) => option.bass = Some(bass),
                    Variation::Right(right) => option.right = right,
                    Variation::Turn => option.ending = Some(Ending::Turn),
                }
                let changed = self.known.hands(&option);
                let works = match change {
                    Variation::Right(_) => changed.0.len() > hands.0.len(),
                    _ => marks(&changed.1) != marks(&hands.1),
                };
                if works && self.manageable(&changed) {
                    option.name.push(label.to_string());
                    result = option;
                    hands = changed;
                    break;
                }
            }
        };
        try_ideas(&[
            ("variation.ninth", Variation::Color(Color::Ninth)),
            ("variation.walking", Variation::Bass(Bass::Walking)),
            ("variation.seventh", Variation::Color(Color::Seventh)),
            ("variation.pedal", Variation::Bass(Bass::Pedal)),
        ]);
        if level != 0 {
            try_ideas(&[
                ("variation.tune-harmony", Variation::Right(Right::TuneWithHarmony)),
                ("variation.thirds-sixths", Variation::Right(Right::ThirdsAndSixths)),
                ("variation.octaves", Variation::Right(Right::Octaves)),
            ]);
        }
        if spec.left.len() == 1 && turn % 2 == 1 && self.known.passage.bars.len() >= 4 {
            try_ideas(&[("variation.turn", Variation::Turn)]);
        }
        result
    }

    pub fn next(
        &self,
        seen: &[Vec<crate::note::Note>],
        rejected: &[Spec],
        others: &[&Pool],
        wanted: Option<usize>,
    ) -> Result<Vec<Spec>, ProposalError> {
        let mut heard = std::collections::BTreeSet::new();
        let mut known: Vec<_> = seen.iter().map(|notes| marks(notes)).collect();
        let mut shown = vec![];
        for spec in rejected {
            heard.insert(sound(&self.known.hands(spec)));
            let plain = Spec {
                color: Color::Plain,
                bass: Some(Bass::Plain),
                ending: Some(Ending::Plain),
                ..spec.clone()
            };
            known.push(marks(&self.known.hands(&plain).1));
            shown.push(spec.figure.clone());
        }
        let turn = rejected.len() / 3;
        let mut found = vec![];
        for i in 0..3 {
            let level = wanted.unwrap_or(i);
            let kind = [Family::Broken, Family::Rhythms, Family::Chords][(turn + i) % 3];
            'choose: for c in self.best(level, kind, &known, &shown, found.len()) {
                for varied in [true, false] {
                    let spec = if varied {
                        self.dressed(&c.spec, level, turn)
                    } else {
                        c.spec.clone()
                    };
                    let hands = self.known.hands(&spec);
                    let played = sound(&hands);
                    if heard.contains(&played)
                        || !others
                            .iter()
                            .all(|other| other.manageable(&other.known.hands(&other.adapted(&spec))))
                    {
                        continue;
                    }
                    heard.insert(played);
                    known.push(c.marks.clone());
                    shown.push(c.spec.figure.clone());
                    let cost = crate::lighten::effort(&hands.1, crate::note::Hand::Left)
                        + crate::lighten::effort(&hands.0, crate::note::Hand::Right);
                    found.push((cost, spec));
                    break 'choose;
                }
            }
        }
        if found.is_empty() {
            return Err(ProposalError);
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(found.into_iter().map(|(_, spec)| spec).collect())
    }
}
