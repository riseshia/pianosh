#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Figure {
    Lower,
    Upper,
    Together,
    Repeat,
}
pub const FIGURES: [(&str, Figure); 4] = [
    ("번갈아 치는 두 음, 아래만", Figure::Lower),
    ("번갈아 치는 두 음, 위만", Figure::Upper),
    ("번갈아 치는 두 음을 같이, 한 박에 한 번", Figure::Together),
    ("반복되는 화음을 한 박에 한 번", Figure::Repeat),
];

impl Figure {
    pub fn play(self, notes: &[crate::note::Note], bar: crate::note::Bar) -> Vec<crate::note::Note> {
        let groups = crate::note::group_by_start(notes);
        let mut result = vec![];
        let mut i = 0;
        while i < groups.len() {
            let mut j = i + 1;
            if j < groups.len() {
                let gap = groups[j].0 - groups[i].0;
                let pitches = |k: usize| {
                    groups[k]
                        .1
                        .iter()
                        .map(|n| n.pitch)
                        .collect::<std::collections::BTreeSet<_>>()
                };
                while j < groups.len() && gap < crate::note::TICKS && groups[j].0 - groups[j - 1].0 == gap {
                    let continues = if self == Self::Repeat {
                        pitches(i) == pitches(j)
                    } else {
                        [i, i + 1, j].iter().all(|&k| groups[k].1.len() == 1)
                            && groups[i].1[0].pitch != groups[i + 1].1[0].pitch
                            && groups[j].1[0].pitch == groups[i + (j - i) % 2].1[0].pitch
                    };
                    if !continues {
                        break;
                    }
                    j += 1;
                }
                if self != Self::Repeat {
                    j -= (j - i) % 2;
                }
            }
            if j < i + 4 {
                result.extend_from_slice(&groups[i].1);
                i += 1;
                continue;
            }
            let run = &groups[i..j];
            let mut chord = run[0].1.clone();
            let mut starts: Vec<_> = if matches!(self, Self::Lower | Self::Upper) {
                if (run[1].1[0].pitch < chord[0].pitch) == (self == Self::Lower) {
                    chord = run[1].1.clone();
                }
                run.iter().step_by(2).map(|g| g.0).collect()
            } else {
                if self == Self::Together {
                    chord.extend(&run[1].1);
                }
                run.iter()
                    .map(|g| g.0)
                    .filter(|s| (s - bar.start) % crate::note::TICKS == 0)
                    .collect()
            };
            if starts.is_empty() {
                starts.push(run[0].0);
            }
            starts.push(groups.get(j).map_or(crate::restyle::bar_end(bar), |g| g.0));
            for pair in starts.windows(2) {
                result.extend(chord.iter().map(|n| crate::note::Note {
                    start: pair[0],
                    duration: pair[1] - pair[0],
                    ..*n
                }));
            }
            i = j;
        }
        result.sort_by_key(|n| (n.start, n.pitch));
        result
    }
}
