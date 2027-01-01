//! Figures and rhythms that an accompaniment can have, without the chords.

pub(crate) const SIXTEENTH: i32 = crate::note::TICKS / 4;

/// What is struck in each bar. Repeats when the bars run out.
pub type Pattern = Vec<Vec<Attack>>;
type Times = std::collections::BTreeSet<i32>;

/// Times and lengths in sixteenths.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Attack {
    pub at: i32,
    pub length: i32,
    pub tones: Vec<usize>,
}
pub(crate) struct Idea {
    pub figure: String,
    pub name: Vec<String>,
    pub pattern: Pattern,
    /// How usual it is, from 0 to 1.
    pub common: f64,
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
/// What can be played under any tune in bars of this length.
pub(crate) fn patterns(beats: i32) -> Vec<Idea> {
    let mut ideas = collected(beats);
    ideas.extend(GENRES.iter().filter(|g| g.beats == beats).flat_map(in_genre));
    for times in rhythms(beats) {
        ideas.extend(
            FIGURES
                .iter()
                .flat_map(|figure| figure_in_rhythm(figure, &times, beats)),
        );
    }
    ideas
}

/// Those that several songs share.
fn collected(beats: i32) -> Vec<Idea> {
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
    let idea = |p: Shared| {
        let figure = describe_figure(&p.bars);
        Idea {
            figure: figure.into(),
            name: name(&[figure, describe_rhythm(&p.bars[0], beats)]),
            pattern: p.bars,
            common: (p.songs as f64).ln() / most,
        }
    };
    shared.into_iter().map(idea).collect()
}

/// With chords that ring until the next stroke, and with short ones.
fn in_genre(genre: &Genre) -> [Idea; 2] {
    [false, true].map(|short| {
        let attacks = |bar: &&[Strike]| {
            let attack = |(i, Strike(at, tones, length)): (usize, &Strike)| Attack {
                at: *at,
                tones: tones.to_vec(),
                length: length.unwrap_or_else(|| {
                    if short && tones.len() > 1 {
                        2
                    } else {
                        bar.get(i + 1).map_or(4 * genre.beats, |a| a.0) - at
                    }
                }),
            };
            bar.iter().enumerate().map(attack).collect()
        };
        Idea {
            figure: genre.name.into(),
            name: name(&[genre.name, if short { "rhythm.short" } else { "" }]),
            pattern: genre.bars.iter().map(attacks).collect(),
            common: 0.5,
        }
    })
}

/// The same with short chords too, where there are enough strokes for them.
fn figure_in_rhythm(shape: &Figure, times: &[i32], beats: i32) -> Vec<Idea> {
    let tones = shape.once.iter().chain(shape.again.iter().cycle());
    let attack = |(i, (&at, tones)): (usize, (&i32, &&[usize]))| Attack {
        at,
        tones: tones.to_vec(),
        length: times.get(i + 1).copied().unwrap_or(4 * beats) - at,
    };
    let mut attacks: Vec<_> = times.iter().zip(tones).enumerate().map(attack).collect();
    // A bar that strikes nothing but its bass has no chord.
    if attacks.iter().all(|a| a.tones == [0]) {
        return vec![];
    }
    let pattern = vec![attacks.clone()];
    let figure = describe_figure(&pattern);
    let rhythm = describe_rhythm(&attacks, beats);
    let mut ideas = vec![Idea {
        figure: figure.into(),
        name: name(&[figure, rhythm]),
        pattern,
        common: 0.3,
    }];
    if times.len() > 2 && attacks.iter().any(|a| a.tones.len() > 1) {
        // Short chords after a bass keep their place in the rhythm but let the sound stop.
        for a in attacks.iter_mut().filter(|a| a.tones.len() > 1) {
            a.length = 2;
        }
        ideas.push(Idea {
            figure: format!("{figure} short"),
            name: name(&[figure, rhythm, "rhythm.short"]),
            pattern: vec![attacks],
            common: 0.3,
        });
    }
    ideas
}

/// What goes by the tune: in its gaps, along with it or just after it.
pub(crate) fn following(tune: &[crate::note::Note], bars: &[crate::note::Bar]) -> Vec<Idea> {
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
