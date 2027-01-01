#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChordSpan {
    pub start: f64,
    pub end: f64,
    pub tones: Vec<i32>,
    pub bass: i32,
}

impl ChordSpan {
    /// The minor third of a major chord, and the major third of a minor one.
    fn other_third(&self) -> Option<i32> {
        let &[root, third, fifth, ..] = &self.tones[..] else {
            return None;
        };
        match ((third - root).rem_euclid(12), (fifth - root).rem_euclid(12)) {
            (from @ (3 | 4), 7) => Some((root + 7 - from).rem_euclid(12)),
            _ => None,
        }
    }

    /// Whether this is the other chord with its other third.
    pub(crate) fn is_turned(&self, other: &Self) -> bool {
        other.other_third() == self.tones.get(1).copied() && self.tones[0] == other.tones[0]
    }
}

/// What the instruments play, part by part.
#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct Band {
    /// One note at a time.
    pub bass: Vec<crate::quantize::PerformedNote>,
    /// In seconds.
    pub kicks: Vec<f64>,
    pub snares: Vec<f64>,
    /// All that is neither bass, drums nor singing.
    pub others: Vec<crate::quantize::PerformedNote>,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Lead<T = f64> {
    pub vocal: Vec<(f64, f64, i32)>,
    pub instrumental: Vec<(f64, f64, i32)>,
    pub chords: Vec<ChordSpan>,
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    pub sections: Vec<(f64, f64, String)>,
    pub bass_onsets: Vec<f64>,
    pub loudness: Vec<T>,
    /// How loud the singer alone is, by beat.
    #[serde(default = "Vec::new")]
    pub voice: Vec<T>,
    /// How loud the band is without its drums, by beat.
    #[serde(default = "Vec::new")]
    pub backing: Vec<T>,
    /// What the band plays in the `rests`. It is heard in another way than the rest, and later.
    #[serde(default)]
    pub fills: Vec<crate::quantize::PerformedNote>,
    /// Where the whole band falls silent for a moment, in seconds.
    #[serde(default)]
    pub stops: Vec<(f64, f64)>,
    /// Empty in songs that were heard by an earlier version.
    #[serde(default)]
    pub band: Band,
}

impl<T> Lead<T> {
    /// Where nobody has the tune for two beats or more, in seconds.
    pub fn rests(&self) -> Vec<(f64, f64)> {
        let [first, .., last] = self.beats[..] else {
            return vec![];
        };
        let beat = (last - first) / (self.beats.len() - 1) as f64;
        let mut tune: Vec<_> = self
            .vocal
            .iter()
            .chain(&self.instrumental)
            .map(|n| (n.0, n.1))
            .collect();
        tune.sort_by(|a, b| a.0.total_cmp(&b.0));
        tune.push((last, last));
        let mut end = first;
        let mut rests = vec![];
        for (from, to) in tune {
            // Ends of sung notes are not exact.
            if from - end >= 1.9 * beat {
                rests.push((end, from));
            }
            end = end.max(to);
        }
        rests
    }
}

impl<T: Loudness> Lead<T> {
    /// The model often counts twice as fast until the first bar is clear, and a pickup would be written at half its
    /// speed. This makes one beat of every two there.
    #[must_use]
    pub fn with_steady_start(mut self) -> Self {
        const LATEST: usize = 16;
        const NEAR: usize = 8;
        const HALF: std::ops::RangeInclusive<f64> = 0.38..=0.62;
        let lengths: Vec<_> = self.beats.windows(2).map(|w| w[1] - w[0]).collect();
        let pace = |i: usize| crate::quantize::median(lengths[i..].iter().take(NEAR).copied().collect());
        let clears = |i: &usize| lengths[*i] > 1.6 * lengths[i - 1] && lengths[*i] > 0.8 * pace(*i);
        let Some(clear) = (2..lengths.len().min(LATEST)).find(clears) else {
            return self;
        };
        let beat = pace(clear);
        // The very first beat is only where the recording begins. Before the band comes in, a beat may be found twice.
        let early: Vec<_> = lengths[1..clear].iter().map(|l| l / beat).collect();
        let halves = early.iter().filter(|l| HALF.contains(l)).count();
        if early.iter().any(|l| l > HALF.end()) || early.len() - halves > early.len() / 4 {
            return self;
        }
        let mut kept = vec![clear];
        while let Some(&next) = kept.last().filter(|k| **k > 1) {
            let distance = |i: &usize| (self.beats[next] - beat - self.beats[*i]).abs();
            kept.extend((0..next).min_by(|a, b| distance(a).total_cmp(&distance(b))));
        }
        kept.reverse();
        for levels in [&mut self.loudness, &mut self.voice, &mut self.backing] {
            if levels.len() > clear {
                let mut merged: Vec<T> = kept.windows(2).map(|k| T::mean(&levels[k[0]..k[1]])).collect();
                if kept[0] == 1 {
                    merged.insert(0, levels[0]);
                }
                merged.extend(&levels[clear..]);
                *levels = merged;
            }
        }
        self.downbeats.retain(|d| *d > self.beats[clear - 1]);
        let mut beats: Vec<f64> = kept[..kept.len() - 1].iter().map(|i| self.beats[*i]).collect();
        if kept[0] == 1 {
            beats.insert(0, self.beats[1] - beat);
        }
        beats.extend(&self.beats[clear..]);
        self.beats = beats;
        self
    }

    /// The singer may turn a major chord to minor on the way, or the other way round, and the chord follows without the
    /// model hearing it. From there on the third is the one that is sung, unless anybody still strikes the other.
    #[must_use]
    pub fn with_sung_thirds(mut self) -> Self {
        /// In ticks. A shorter note only passes.
        const LONG: i32 = crate::note::TICKS;
        /// Seconds. One this early is struck together with the note.
        const TOGETHER: f64 = 0.05;
        let Some(beats) = edges(&self.beats) else {
            return self;
        };
        let ticks = |time: f64| crate::compose::rounded(time, &beats, crate::note::TICKS / 4);
        let sung = self.vocal.iter().map(|n| (n.0, n.2));
        let played = self.instrumental.iter().map(|n| (n.0, n.2));
        let band = self.band.bass.iter().chain(&self.band.others).chain(&self.fills);
        let strokes: Vec<(f64, i32)> = sung.chain(played).chain(band.map(|n| (n.onset, n.pitch))).collect();
        let mut chords: Vec<ChordSpan> = vec![];
        for same in self.chords.chunk_by(|a, b| (&a.tones, a.bass) == (&b.tones, b.bass)) {
            let end = same[same.len() - 1].end;
            let turned = self.vocal.iter().find_map(|&(from, to, pitch)| {
                // What is held from before is a suspension.
                let begins = ticks(same[0].start) <= ticks(from) && ticks(from) < ticks(end);
                let third = same[0].other_third().filter(|t| *t == pitch.rem_euclid(12))?;
                let is_struck = strokes.iter().any(|&(time, pitch)| {
                    from - TOGETHER <= time && time < end - TOGETHER && pitch.rem_euclid(12) == same[0].tones[1]
                });
                (begins && ticks(to) - ticks(from) >= LONG && !is_struck).then_some((from, third))
            });
            let Some((from, third)) = turned else {
                chords.extend_from_slice(same);
                continue;
            };
            for chord in same {
                if ticks(chord.start) < ticks(from) {
                    chords.push(ChordSpan {
                        end: chord.end.min(from),
                        ..chord.clone()
                    });
                }
                if ticks(from) < ticks(chord.end) {
                    let mut after = ChordSpan {
                        start: if ticks(chord.start) < ticks(from) {
                            from
                        } else {
                            chord.start
                        },
                        ..chord.clone()
                    };
                    if after.bass == after.tones[1] {
                        after.bass = third;
                    }
                    after.tones[1] = third;
                    chords.push(after);
                }
            }
        }
        self.chords = chords;
        self
    }

    /// The model sometimes calls a diminished chord minor, and the fifth of that would be played against the tune. Where
    /// nobody plays it, but the tune has the tone below it more than once, that one is the fifth.
    #[must_use]
    pub fn with_played_fifths(mut self) -> Self {
        /// A single one may only lead to another tone.
        const SUNG: usize = 2;
        /// Seconds. Notes this close together are one stroke, and one this early belongs to the chord.
        const TOGETHER: f64 = 0.05;
        let mut tune: Vec<(f64, i32)> = self
            .vocal
            .iter()
            .chain(&self.instrumental)
            .map(|n| (n.0, n.2))
            .collect();
        tune.sort_by(|a, b| a.0.total_cmp(&b.0));
        let band = self.band.bass.iter().chain(&self.band.others).chain(&self.fills);
        let band: Vec<(f64, i32)> = band.map(|n| (n.onset, n.pitch)).collect();
        let same = |a: &ChordSpan, b: &ChordSpan| (&a.tones, a.bass) == (&b.tones, b.bass);
        for chords in self.chords.chunk_by_mut(same) {
            let &[root, third, fifth, ..] = &chords[0].tones[..] else {
                continue;
            };
            let is_minor = (third - root).rem_euclid(12) == 3 && (fifth - root).rem_euclid(12) == 7;
            if !is_minor || chords[0].bass == fifth {
                continue;
            }
            let (start, end) = (chords[0].start - TOGETHER, chords[chords.len() - 1].end - TOGETHER);
            let strokes = |notes: &[(f64, i32)], tone: i32| {
                let times = notes.iter().filter(|n| start <= n.0 && n.0 < end);
                let times: Vec<_> = times.filter(|n| n.1.rem_euclid(12) == tone).map(|n| n.0).collect();
                times.chunk_by(|a, b| b - a < TOGETHER).count()
            };
            let lower = (fifth - 1).rem_euclid(12);
            let is_played = strokes(&tune, fifth) + strokes(&band, fifth) > 0;
            if !is_played && strokes(&tune, lower) >= SUNG {
                for chord in chords {
                    chord.tones[2] = lower;
                }
            }
        }
        self
    }
}

fn accidentals(name: &str) -> i32 {
    name.matches('#').count() as i32 - name.matches('b').count() as i32
}

pub fn parse_chord(label: &str) -> Option<(Vec<i32>, i32)> {
    let (label, inversion) = label.split_once('/').unwrap_or((label, ""));
    let (name, quality) = label.split_once(':').unwrap_or((label, ""));
    let root = (crate::key::MAJOR_SCALE["CDEFGAB".find(name.chars().next()?)?] + accidentals(name)).rem_euclid(12);
    let intervals: &[i32] = match quality {
        "7" => &[0, 4, 7, 10],
        "maj7" => &[0, 4, 7, 11],
        "min7" => &[0, 3, 7, 10],
        "dim" => &[0, 3, 6],
        "aug" => &[0, 4, 8],
        "sus4" => &[0, 5, 7],
        "sus2" => &[0, 2, 7],
        "hdim7" => &[0, 3, 6, 10],
        "dim7" => &[0, 3, 6, 9],
        "min6" => &[0, 3, 7, 9],
        "maj6" => &[0, 4, 7, 9],
        "minmaj7" => &[0, 3, 7, 11],
        "sus4(b7)" => &[0, 5, 7, 10],
        q if q.starts_with("min") => &[0, 3, 7],
        _ => &[0, 4, 7],
    };
    let bass = if inversion.is_empty() {
        root
    } else {
        let degree = inversion.trim_matches(['#', 'b']).parse::<usize>().ok()?;
        (root + crate::key::MAJOR_SCALE.get(degree.checked_sub(1)?)? + accidentals(inversion)).rem_euclid(12)
    };
    Some((intervals.iter().map(|i| (root + i) % 12).collect(), bass))
}

pub(crate) fn edges(beats: &[f64]) -> Option<Vec<f64>> {
    let [.., a, b] = beats else { return None };
    let mut edges = beats.to_vec();
    edges.push(2.0 * b - a);
    Some(edges)
}

/// NumPy keeps the input precision through both bar and section averages.
pub trait Loudness: Copy + Default + std::ops::Add<Output = Self> + std::ops::Sub<Output = Self> + Into<f64> {
    fn mean(values: &[Self]) -> Self;
}

impl Loudness for f32 {
    fn mean(values: &[Self]) -> Self {
        crate::quantize::pairwise(values) / values.len() as f32
    }
}

impl Loudness for f64 {
    fn mean(values: &[Self]) -> Self {
        crate::quantize::pairwise(values) / values.len() as f64
    }
}

pub fn loudness<T: Loudness>(beats: &[f64], times: &[f64], rms: &[T]) -> Vec<T> {
    let frames = &times[..times.len().min(rms.len())];
    edges(beats)
        .unwrap_or_default()
        .windows(2)
        .map(|w| {
            let a = frames.partition_point(|&t| t < w[0]);
            let b = frames.partition_point(|&t| t < w[1]);
            if a >= b { T::default() } else { T::mean(&rms[a..b]) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_minor_chord_whose_fifth_only_the_model_knows_is_diminished() {
        let chord = |start: f64| crate::lead::ChordSpan {
            start,
            end: start + 1.0,
            tones: vec![11, 2, 6],
            bass: 11,
        };
        let fifths = |tune: &[(f64, i32)], band: &[(f64, i32)]| {
            let strike = |&(onset, pitch): &(f64, i32)| crate::quantize::PerformedNote {
                onset,
                offset: onset + 0.2,
                pitch,
                velocity: 80,
            };
            let lead = crate::lead::Lead::<f64> {
                vocal: vec![],
                instrumental: tune.iter().map(|&(start, pitch)| (start, start + 0.2, pitch)).collect(),
                chords: vec![chord(0.0), chord(1.0)],
                beats: vec![],
                downbeats: vec![],
                sections: vec![],
                bass_onsets: vec![],
                loudness: vec![],
                voice: vec![],
                backing: vec![],
                fills: vec![],
                stops: vec![],
                band: crate::lead::Band {
                    others: band.iter().map(strike).collect(),
                    ..Default::default()
                },
            };
            let chords = lead.with_played_fifths().chords;
            chords.iter().map(|c| c.tones[2]).collect::<Vec<_>>()
        };
        // Both chords are one, whichever of them the tone is in.
        assert_eq!(fifths(&[(0.0, 71), (1.2, 53), (1.6, 65)], &[]), [5, 5]);
        // Two notes together are one stroke, and one stroke may only lead on.
        assert_eq!(fifths(&[(1.2, 53), (1.22, 65)], &[]), [6, 6]);
        // The band alone may be on its way to the next chord.
        assert_eq!(fifths(&[(0.0, 71)], &[(1.2, 53), (1.6, 53), (1.8, 53)]), [6, 6]);
        // Somebody plays the fifth of the chord.
        assert_eq!(fifths(&[(1.2, 53), (1.6, 65)], &[(0.0, 42)]), [6, 6]);
        // What the next chord brings does not count.
        assert_eq!(fifths(&[(1.2, 53), (1.97, 65)], &[]), [6, 6]);
    }

    #[test]
    fn the_chord_takes_the_third_that_is_sung() {
        type Tune = [(f64, f64, i32)];
        let found = |chord: [i32; 4], vocal: &Tune, band: &[(f64, i32)]| {
            let strike = |&(onset, pitch): &(f64, i32)| crate::quantize::PerformedNote {
                onset,
                offset: onset + 0.2,
                pitch,
                velocity: 80,
            };
            let lead = crate::lead::Lead::<f64> {
                vocal: vocal.to_vec(),
                instrumental: vec![],
                chords: vec![crate::lead::ChordSpan {
                    start: 2.0,
                    end: 6.0,
                    tones: chord[..3].to_vec(),
                    bass: chord[3],
                }],
                beats: (0..10).map(f64::from).collect(),
                downbeats: vec![],
                sections: vec![],
                bass_onsets: vec![],
                loudness: vec![],
                voice: vec![],
                backing: vec![],
                fills: vec![],
                stops: vec![],
                band: crate::lead::Band {
                    others: band.iter().map(strike).collect(),
                    ..Default::default()
                },
            };
            let chords = lead.with_sung_thirds().chords;
            chords
                .iter()
                .map(|c| (c.start, c.end, c.tones[1], c.bass))
                .collect::<Vec<_>>()
        };
        let (major, minor) = ([0, 4, 7, 0], [0, 3, 7, 0]);
        // What was struck before the note does not speak against it.
        let band = [(2.0, 52), (3.0, 64)];
        let turned = vec![(2.0, 4.0, 4, 0), (4.0, 6.0, 3, 0)];
        assert_eq!(found(major, &[(4.0, 5.0, 75)], &band), turned);
        assert_eq!(found(minor, &[(2.0, 3.0, 76)], &[]), [(2.0, 6.0, 4, 0)]);
        // The bass does not stay on the other third.
        assert_eq!(found([0, 4, 7, 4], &[(2.0, 3.0, 75)], &[]), [(2.0, 6.0, 3, 3)]);
        // Somebody strikes the other third together with the note or later.
        let kept = [(2.0, 6.0, 4, 0)];
        assert_eq!(found(major, &[(4.0, 5.0, 75)], &[(3.98, 64)]), kept);
        assert_eq!(found(major, &[(4.0, 5.0, 75)], &[(5.5, 40)]), kept);
        assert_eq!(found(major, &[(3.0, 4.0, 75), (5.0, 5.5, 76)], &[]), kept);
        // A short note passes, and one from before the chord is a suspension.
        assert_eq!(found(major, &[(4.0, 4.5, 75)], &[]), kept);
        assert_eq!(found(major, &[(1.0, 5.0, 75)], &[]), kept);
        // Without a third or a fifth there is nothing to turn.
        assert_eq!(found([0, 5, 7, 0], &[(4.0, 5.0, 75)], &[]), [(2.0, 6.0, 5, 0)]);
        assert_eq!(found([0, 3, 6, 0], &[(4.0, 5.0, 76)], &[]), [(2.0, 6.0, 3, 0)]);
    }

    #[test]
    fn a_pickup_counted_twice_as_fast_gets_the_speed_of_the_song() {
        let doubled = [0.0, 0.2, 0.45, 0.7, 0.95, 1.2];
        let song = (0..20).map(|i| 1.45 + 0.5 * f64::from(i));
        let lead = |beats: Vec<f64>| crate::lead::Lead::<f64> {
            vocal: vec![],
            instrumental: vec![],
            chords: vec![],
            loudness: (0..beats.len()).map(|i| i as f64).collect(),
            beats,
            downbeats: vec![0.0, 0.95, 1.45, 3.45],
            sections: vec![],
            bass_onsets: vec![],
            voice: vec![],
            backing: vec![],
            fills: vec![],
            stops: vec![],
            band: crate::lead::Band::default(),
        };
        let found = lead(doubled.into_iter().chain(song.clone()).collect()).with_steady_start();
        assert_eq!(found.beats[..5], [0.0, 0.45, 0.95, 1.45, 1.95]);
        assert_eq!(found.loudness[..4], [0.5, 2.5, 4.5, 6.0]);
        assert_eq!(found.downbeats, [1.45, 3.45]);
        let twice = [0.0, 0.07, 0.31, 0.43, 0.67, 0.95, 1.19, 1.45].into_iter();
        let found = lead(twice.chain(song.clone().skip(1)).collect()).with_steady_start();
        assert_eq!(found.beats[..5], [0.0, 0.43, 0.95, 1.45, 1.95]);
        let steady: Vec<_> = song.collect();
        assert_eq!(lead(steady.clone()).with_steady_start().beats, steady);
    }
}
