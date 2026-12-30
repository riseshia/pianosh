//! Remove a whole layer at a time. One missing note in a repeated figure sounds like a mistake.

const SIXTEENTH: i32 = crate::note::TICKS / 4;
const EASIEST: f64 = 0.3;
const LAYERS: usize = 11;
type Layers = std::collections::BTreeMap<crate::arrange::Key, usize>;

pub fn in_bar(notes: &[crate::note::Note], bar: crate::note::Bar) -> Vec<crate::note::Note> {
    notes
        .iter()
        .copied()
        .filter(|n| bar.start <= n.start && n.start < crate::restyle::bar_end(bar))
        .collect()
}

pub fn effort(notes: &[crate::note::Note], hand: crate::note::Hand) -> f64 {
    let chords: Vec<_> = crate::note::group_by_start(notes)
        .into_iter()
        .map(|(s, g)| crate::difficulty::Chord {
            time: f64::from(s),
            pitches: g.iter().map(|n| n.pitch).collect(),
        })
        .collect();
    crate::sum::sum(crate::difficulty::finger_hand(&chords, hand).costs)
}

pub fn accents(notes: &[crate::note::Note], bars: &[crate::note::Bar]) -> std::collections::BTreeSet<i32> {
    let weight: std::collections::BTreeMap<_, _> = crate::note::group_by_start(notes)
        .into_iter()
        .map(|(s, g)| {
            (
                s,
                g.iter().map(|n| n.velocity).sum::<i32>() + 60 * i32::from(g[0].pitch < 52),
            )
        })
        .collect();
    let mut found = std::collections::BTreeSet::new();
    for &bar in bars {
        let times = weight.range(bar.start..crate::restyle::bar_end(bar));
        let count = times.clone().count();
        if count > 0 {
            let usual = f64::from(times.clone().map(|(_, w)| w).sum::<i32>()) / count as f64;
            found.extend(times.filter_map(|(&s, &w)| (f64::from(w) >= 1.15 * usual).then_some(s)));
        }
    }
    found
}

fn openings<V>(
    groups: &std::collections::BTreeMap<i32, V>,
    harmonies: &[crate::restyle::Harmony],
) -> std::collections::BTreeSet<i32> {
    harmonies
        .iter()
        .flatten()
        .map(|h| groups.range(h.start..h.end).next().map_or(h.start, |(&s, _)| s))
        .collect()
}

pub fn bass_hits(
    right: &[crate::note::Note],
    left: &[crate::note::Note],
    bars: &[crate::note::Bar],
    harmonies: &[crate::restyle::Harmony],
) -> std::collections::BTreeMap<i32, crate::note::Note> {
    let mut lowest: std::collections::BTreeMap<_, _> = crate::note::group_by_start(left)
        .into_iter()
        .map(|(s, g)| (s, g[0]))
        .collect();
    let mut hits = accents(&[right, left].concat(), bars);
    hits.extend(openings(&lowest, harmonies));
    lowest.retain(|s, _| hits.contains(s));
    lowest
}

/// Of the twelve, one bit for each.
#[derive(Clone, Copy, Default)]
pub struct Tones(u16);

impl Tones {
    pub fn contains(self, tone: &i32) -> bool {
        self.0 >> tone & 1 == 1
    }
}

pub struct Original {
    sounding: std::collections::BTreeMap<i32, Tones>,
    pub hits: std::collections::BTreeMap<i32, crate::note::Note>,
}

impl Original {
    pub fn new(
        right: &[crate::note::Note],
        left: &[crate::note::Note],
        bars: &[crate::note::Bar],
        harmonies: &[crate::restyle::Harmony],
    ) -> Self {
        let mut original = Self {
            sounding: std::collections::BTreeMap::new(),
            hits: bass_hits(right, left, bars, harmonies),
        };
        for n in right.iter().chain(left) {
            for cell in n.start.div_euclid(SIXTEENTH)..=(n.start + n.duration.max(SIXTEENTH) - 1).div_euclid(SIXTEENTH)
            {
                original.sounding.entry(cell).or_default().0 |= 1 << n.pitch.rem_euclid(12);
            }
        }
        original
    }

    pub fn allowed(&self, start: i32, duration: i32) -> Tones {
        // A beat is as long as the ear waits for the rest of a broken chord.
        let first = start.div_euclid(SIXTEENTH);
        let near = first - 1..first + (duration.min(crate::note::TICKS) / SIXTEENTH).max(2);
        Tones(self.sounding.range(near).fold(0, |all, (_, tones)| all | tones.0))
    }

    pub fn corrected(
        &self,
        notes: &[crate::note::Note],
        kept: &std::collections::BTreeSet<i32>,
        low: i32,
        high: i32,
    ) -> Vec<crate::note::Note> {
        let mut groups = std::collections::BTreeMap::<i32, Vec<crate::note::Note>>::new();
        for (s, g) in crate::note::group_by_start(notes) {
            if kept.contains(&s) {
                groups.insert(s, g);
                continue;
            }
            let allowed = self.allowed(s, g[0].duration);
            let mut group: Vec<crate::note::Note> = vec![];
            for n in g {
                if let Some(pitch) = (n.pitch - 2..=n.pitch + 2)
                    .filter(|p| allowed.contains(&p.rem_euclid(12)) && (low..=high).contains(p))
                    .min_by_key(|p| (p - n.pitch).abs())
                    .filter(|p| group.iter().all(|other| other.pitch != *p))
                {
                    group.push(crate::note::Note { pitch, ..n });
                }
            }
            if !group.is_empty() {
                groups.insert(s, group);
            }
        }
        for (&s, &bass) in &self.hits {
            if kept.contains(&s) {
                continue;
            }
            let pitch = low + (bass.pitch - low).rem_euclid(12);
            let g = groups.entry(s).or_default();
            let duration = g.iter().map(|n| n.duration).max().unwrap_or(bass.duration);
            g.retain(|n| n.pitch > pitch + 2 && (n.pitch - pitch) % 12 != 0);
            g.truncate(3);
            g.insert(
                0,
                crate::note::Note {
                    pitch,
                    duration,
                    ..bass
                },
            );
        }
        let mut result = vec![];
        let mut groups = groups.into_iter().peekable();
        while let Some((s, mut g)) = groups.next() {
            if !kept.contains(&s)
                && let Some((next, _)) = groups.peek()
            {
                for n in &mut g {
                    n.duration = n.duration.min(next - s);
                }
            }
            result.extend(g);
        }
        result
    }
}

fn grid(place: i32, beats: i32) -> usize {
    if place % crate::note::TICKS != 0 {
        if place % (crate::note::TICKS / 2) == 0 { 2 } else { 3 }
    } else if place == 0 || (beats % 2 == 0 && place % (2 * crate::note::TICKS) == 0) {
        0
    } else {
        1
    }
}

fn early(starts: impl Iterator<Item = i32>, last: i32) -> std::collections::BTreeSet<i32> {
    let mut starts = starts.peekable();
    let mut found = std::collections::BTreeSet::new();
    while let Some(s) = starts.next() {
        // Held over the next beat, it is the note of that beat struck early.
        let beat = (s.div_euclid(crate::note::TICKS) + 1) * crate::note::TICKS;
        if s % crate::note::TICKS != 0 && beat < last && starts.peek().is_none_or(|&t| t > beat) {
            found.insert(s);
        }
    }
    found
}

fn left_layers(
    left: &[crate::note::Note],
    bars: &[crate::note::Bar],
    harmonies: &[crate::restyle::Harmony],
    heard: &std::collections::BTreeSet<i32>,
) -> Layers {
    let groups: std::collections::BTreeMap<_, _> = crate::note::group_by_start(left).into_iter().collect();
    let opening = openings(&groups, harmonies);
    // Where the tune strikes as well, the rhythm goes on without the left hand.
    let mut pushes = early(
        groups.keys().copied(),
        bars.last().copied().map_or(0, crate::restyle::bar_end),
    );
    pushes.retain(|s| !heard.contains(s));
    // Without the beat it leans on it would sound lost.
    let beats: Vec<_> = pushes
        .iter()
        .map(|s| s.div_euclid(crate::note::TICKS) * crate::note::TICKS)
        .collect();
    pushes.extend(beats);
    let mut layers = Layers::new();
    for &bar in bars {
        for (&s, g) in groups.range(bar.start..crate::restyle::bar_end(bar)) {
            let grid = grid(s - bar.start, bar.beats);
            if s != bar.start && !(opening.contains(&s) && grid == 0) {
                layers.insert(
                    crate::arrange::key(&g[0]),
                    if opening.contains(&s) {
                        10
                    } else if pushes.contains(&s) {
                        8
                    } else {
                        [9, 5, 4, 2][grid]
                    },
                );
            }
            let mut first = true;
            for n in &g[1..] {
                let layer = if grid > 1 {
                    0
                } else if (n.pitch - g[0].pitch) % 12 == 0 {
                    1
                } else if grid == 1 {
                    3
                } else if first {
                    first = false;
                    7
                } else {
                    6
                };
                layers.insert(crate::arrange::key(n), layer);
            }
        }
    }
    layers
}

pub(crate) fn highest<'a>(
    group: &'a [crate::note::Note],
    tune: &crate::arrange::NoteKeys,
) -> Option<&'a crate::note::Note> {
    group
        .iter()
        .filter(|n| tune.contains(&crate::arrange::key(n)))
        .min_by_key(|n| -n.pitch)
}

fn right_layers(right: &[crate::note::Note], bars: &[crate::note::Bar], tune: &crate::arrange::NoteKeys) -> Layers {
    let groups: std::collections::BTreeMap<_, _> = crate::note::group_by_start(right).into_iter().collect();
    let mut layers = Layers::new();
    for &bar in bars {
        for (&s, g) in groups.range(bar.start..crate::restyle::bar_end(bar)) {
            let grid = grid(s - bar.start, bar.beats);
            let top = highest(g, tune);
            for (i, n) in g.iter().enumerate() {
                if tune.contains(&crate::arrange::key(n)) {
                    continue;
                }
                let layer = if let Some(top) = top {
                    if grid > 1 {
                        0
                    } else if (n.pitch - top.pitch) % 12 == 0 {
                        1
                    } else if grid == 1 {
                        3
                    } else {
                        5
                    }
                } else {
                    // Between phrases the right hand answers the tune as a whole or not at all.
                    if i + 1 == g.len() { 6 } else { 1 }
                };
                layers.insert(crate::arrange::key(n), layer);
            }
        }
    }
    layers
}

fn without_holes(
    kept: &mut Vec<crate::note::Note>,
    left: &[crate::note::Note],
    bars: &[crate::note::Bar],
    heard: &std::collections::BTreeSet<i32>,
) {
    let starts: std::collections::BTreeSet<_> = kept.iter().map(|n| n.start).collect();
    let groups: std::collections::BTreeMap<_, _> = crate::note::group_by_start(left).into_iter().collect();
    for &bar in bars {
        let mut by_grid = [vec![], vec![], vec![], vec![]];
        for (&s, g) in groups.range(bar.start + 1..crate::restyle::bar_end(bar)) {
            by_grid[grid(s - bar.start, bar.beats).max(1)].push(g[0]);
        }
        for (grid, same) in by_grid.into_iter().enumerate() {
            let missing: Vec<_> = same.iter().filter(|n| !starts.contains(&n.start)).copied().collect();
            // A waltz has only two beats after the first, of which neither goes alone.
            if same.len() > 2 * missing.len() || (grid == 1 && same.len() == 2 * missing.len()) {
                // One alone is a hole even under the tune, several are a simpler figure.
                if missing.len() > 1 && missing.iter().all(|n| heard.contains(&n.start)) {
                    continue;
                }
                kept.extend(missing);
            }
        }
    }
}

fn lengthen(kept: &mut [crate::note::Note], notes: &[crate::note::Note], harmonies: &[crate::restyle::Harmony]) {
    let limits: std::collections::BTreeSet<_> = kept
        .iter()
        .map(|n| n.start)
        .chain(harmonies.iter().flatten().map(|h| h.end))
        .collect();
    for n in kept {
        let mut end = n.start + n.duration;
        for m in notes {
            if n.start <= m.start && m.start <= end {
                end = end.max(m.start + m.duration);
            }
        }
        let limit = limits.range(n.start + 1..).next().copied().unwrap_or(end);
        n.duration = n.duration.max(end.min(limit) - n.start);
    }
}

fn in_reach(
    left: &[crate::note::Note],
    right: &[crate::note::Note],
    sung: &[crate::note::Note],
) -> Vec<crate::note::Note> {
    let lowest: std::collections::BTreeMap<_, _> = crate::note::group_by_start(right)
        .into_iter()
        .map(|(s, g)| (s, g[0].pitch))
        .collect();
    // Their lengths may have changed.
    let fixed: std::collections::BTreeSet<_> = sung.iter().map(|n| (n.start, n.pitch)).collect();
    let mut last = None::<i32>;
    let mut result = vec![];
    for (s, g) in crate::note::group_by_start(left) {
        let mut step = 0;
        if let Some(prev) = last
            && !g.iter().any(|n| fixed.contains(&(s, n.pitch)))
        {
            let ceiling = 59.min(lowest.get(&s).copied().unwrap_or(128) - 1);
            // A hand moves seven semitones without looking.
            step = [0, 12, -12, 24, -24]
                .into_iter()
                .filter(|&d| d == 0 || (g[0].pitch + d >= 36 && g[g.len() - 1].pitch + d <= ceiling))
                .min_by_key(|d| ((g[0].pitch + d - prev).abs().max(7), d.abs()))
                .unwrap();
        }
        last = Some(g[0].pitch + step);
        result.extend(g.into_iter().map(|n| crate::note::Note {
            pitch: n.pitch + step,
            ..n
        }));
    }
    result
}

#[derive(Clone, Copy)]
pub struct Reduction {
    pub share: f64,
    pub least: usize,
    pub most: usize,
    pub beside_tune: Option<f64>,
}

impl Reduction {
    pub fn new(share: f64) -> Self {
        Self {
            share,
            least: 0,
            most: 8,
            beside_tune: None,
        }
    }
}

pub fn lighten(
    hands: (&[crate::note::Note], &[crate::note::Note]),
    bars: &[crate::note::Bar],
    harmonies: &[crate::restyle::Harmony],
    melody: &[crate::note::Note],
    sung: &[crate::note::Note],
    settings: Reduction,
    compared_with: Option<(&[crate::note::Note], &[crate::note::Note])>,
) -> crate::arrange::HandPair {
    let (right, left) = hands;
    let (other_right, other_left) = compared_with.unwrap_or(hands);
    let Reduction {
        share,
        least,
        most,
        beside_tune,
    } = settings;
    let beside = beside_tune.filter(|v| *v != 0.0);
    let sung_keys: crate::arrange::NoteKeys = sung.iter().map(crate::arrange::key).collect();
    let mut tune: crate::arrange::NoteKeys = melody
        .iter()
        .map(crate::arrange::key)
        .chain(sung_keys.iter().copied())
        .collect();
    if share < EASIEST {
        let starts: std::collections::BTreeSet<_> = tune.iter().map(|k| k.0).collect();
        let pushes = early(starts.into_iter(), i32::MAX);
        // A singer's rhythm is the song itself and stays.
        tune.retain(|k| {
            bars.iter()
                .any(|&bar| bar.start <= k.0 && k.0 < crate::restyle::bar_end(bar))
                && (sung_keys.contains(k) || k.0 % crate::note::TICKS == 0 || pushes.contains(&k.0))
        });
    }
    let heard = right
        .iter()
        .filter(|n| tune.contains(&crate::arrange::key(n)))
        .map(|n| n.start)
        .collect();
    let mut layers = left_layers(left, bars, harmonies, &heard);
    layers.retain(|k, _| !sung_keys.contains(k));
    let mut played = [vec![], vec![]];
    let mut over = 0.0;
    for (i, (hand, notes, other, layer)) in [
        (
            crate::note::Hand::Right,
            right,
            other_right,
            right_layers(right, bars, &tune),
        ),
        (crate::note::Hand::Left, left, other_left, layers),
    ]
    .into_iter()
    .enumerate()
    {
        let mut limit = share * effort(notes, hand).min(effort(other, hand)) - over;
        let shift = hand == crate::note::Hand::Left && beside.is_some();
        if hand == crate::note::Hand::Left
            && let Some(ratio) = beside
            && !played[0].is_empty()
        {
            limit = ratio * effort(&played[0], crate::note::Hand::Right);
        }
        // Thin chords alone may still leave a hand playing without a pause.
        for gone in least.min(most)..=most {
            let kept: Vec<_> = notes
                .iter()
                .filter(|n| layer.get(&crate::arrange::key(n)).copied().unwrap_or(LAYERS) >= gone)
                .copied()
                .collect();
            if gone == most
                || if shift {
                    effort(&in_reach(&kept, &played[0], sung), hand)
                } else {
                    effort(&kept, hand)
                } <= limit
            {
                played[i] = kept;
                break;
            }
        }
        // A tune that has to stay busy leaves the left hand less to do.
        over = (effort(&played[i], hand) - limit).max(0.0);
    }
    if share >= EASIEST {
        let notes = [right, left].concat();
        let hits = accents(&notes, bars);
        let struck: std::collections::BTreeSet<_> = played.iter().flatten().map(|n| n.start).collect();
        for (s, g) in crate::note::group_by_start(&notes) {
            if hits.contains(&s) && !struck.contains(&s) {
                let missed = g.iter().min_by_key(|n| -n.velocity).unwrap();
                played[usize::from(left.contains(missed))].push(*missed);
            }
        }
        without_holes(&mut played[1], left, bars, &heard);
    }
    let [mut right, mut kept] = played;
    right.sort_by_key(|n| (n.start, n.pitch));
    kept.sort_by_key(|n| (n.start, n.pitch));
    lengthen(&mut kept, left, harmonies);
    if beside.is_some() {
        kept = in_reach(&kept, &right, sung);
    }
    crate::arrange::separate_hands(right, kept)
}

#[cfg(test)]
mod tests {
    fn note(start: i32, duration: i32, pitch: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration,
            pitch,
            velocity: 70,
            onset: 0.0,
        }
    }

    #[test]
    fn one_soft_beat_is_not_left_out() {
        for beats in [3, 4] {
            let left: Vec<_> = (0..beats)
                .map(|i| crate::note::Note {
                    velocity: if i == 1 { 30 } else { 100 },
                    ..note(i * crate::note::TICKS, crate::note::TICKS, 55)
                })
                .collect();
            let (_, played) = super::lighten(
                (&[], &left),
                &[crate::note::Bar { start: 0, beats }],
                &[vec![]],
                &[],
                &[],
                super::Reduction::new(0.45),
                None,
            );
            assert_eq!(played, left);
        }
    }

    #[test]
    fn left_gives_up_a_push_only_when_the_tune_plays_it() {
        let left = [note(0, 36, 40), note(36, 60, 47)];
        for (right, expected) in [
            (vec![note(0, 36, 76), note(36, 60, 79)], vec![0]),
            (vec![note(0, 96, 76)], vec![0, 36]),
        ] {
            let (_, played) = super::lighten(
                (&right, &left),
                &[crate::note::Bar { start: 0, beats: 4 }],
                &[vec![]],
                &right,
                &right,
                super::Reduction::new(0.1),
                None,
            );
            assert_eq!(played.iter().map(|n| n.start).collect::<Vec<_>>(), expected);
        }
    }

    #[test]
    fn corrected_accompaniment_uses_the_original_bass_and_tones() {
        let bars = [crate::note::Bar { start: 0, beats: 4 }];
        let right = [note(0, 96, 76)];
        let left = [note(0, 96, 36)];
        let harmony = crate::restyle::harmony(&right, &left, bars[0]);
        let original = super::Original::new(&right, &left, &bars, &[harmony]);
        let corrected = original.corrected(
            &[note(12, 24, 49), note(48, 24, 53)],
            &std::collections::BTreeSet::new(),
            40,
            64,
        );
        assert_eq!(corrected, [note(0, 12, 48), note(12, 24, 48), note(48, 24, 52)]);
    }
}
