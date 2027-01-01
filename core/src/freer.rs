//! Lets the left hand of an easier version keep more of the song.
//!
//! A version is as hard as its harder hand, which mostly is the right one with the tune. The left hand could do more
//! then, but more of its figure also means more leaps, and quick ones are what players feel as hardest.

const QUICK: f64 = 0.35;
/// Semitones to the nearer end of the next grip, from which the whole hand leaves its place.
const FAR: i32 = 9;

/// Bars that change together.
type Run = std::ops::Range<usize>;

fn quick_leaps(notes: &[crate::note::Note], seconds_per_beat: f64) -> usize {
    let grips: Vec<(i32, i32, i32)> = crate::note::group_by_start(notes)
        .into_iter()
        .filter_map(|(start, g)| {
            let pitches = || g.iter().map(|n| n.pitch);
            Some((start, pitches().min()?, pitches().max()?))
        })
        .collect();
    let is_leap = |w: &&[(i32, i32, i32)]| {
        let seconds = f64::from(w[1].0 - w[0].0) * seconds_per_beat / f64::from(crate::note::TICKS);
        seconds <= QUICK && (w[0].1 - w[1].1).abs().min((w[0].2 - w[1].2).abs()) >= FAR
    };
    grips.windows(2).filter(is_leap).count()
}

/// The same left hand three times.
pub struct Versions<'a> {
    pub original: &'a [crate::note::Note],
    /// As easy as both hands together had to become.
    pub eased: &'a [crate::note::Note],
    /// As easy as this hand alone has to be.
    pub freer: &'a [crate::note::Note],
}

/// Takes the runs of bars from `freer` that keep more of the rhythm of the `original` without more quick leaps. Runs
/// that are the same in the original change alike.
pub fn left(
    versions: &Versions<'_>,
    bars: &[crate::note::Bar],
    runs: &[Run],
    // Notes that have to stay.
    tune: &[crate::note::Note],
    seconds_per_beat: f64,
) -> Vec<crate::note::Note> {
    let by_bar = |notes: &[crate::note::Note]| -> Vec<Vec<crate::note::Note>> {
        bars.iter().map(|&bar| crate::restyle::in_bar(notes, bar)).collect()
    };
    let [original, eased, freer] = [versions.original, versions.eased, versions.freer].map(by_bar);
    let keeps = |own: &[Vec<crate::note::Note>], bar: usize| {
        let rhythm = |notes: &[crate::note::Note]| -> std::collections::BTreeSet<i32> {
            notes.iter().map(|n| n.start).collect()
        };
        !original[bar].is_empty() && rhythm(&own[bar]) == rhythm(&original[bar])
    };
    let mut same = std::collections::BTreeMap::<_, Vec<&Run>>::new();
    for run in runs {
        let content: Vec<(i32, i32)> = original[run.clone()]
            .iter()
            .flatten()
            .map(|n| (n.start - bars[run.start].start, n.pitch))
            .collect();
        same.entry(content).or_default().push(run);
    }
    let tune: std::collections::BTreeSet<_> = tune.iter().map(|n| (n.start, n.pitch)).collect();
    // The other hand may play a part of the tune beside one version and not beside the other.
    let has_tune = |bar: usize| {
        let is_there = |n: &crate::note::Note| freer[bar].iter().any(|m| (m.start, m.pitch) == (n.start, n.pitch));
        let own = eased[bar].iter().filter(|n| tune.contains(&(n.start, n.pitch)));
        own.into_iter().all(is_there)
    };
    let has_few_leaps = |run: &Run| {
        let sum = |own: &[Vec<crate::note::Note>]| quick_leaps(&own[run.clone()].concat(), seconds_per_beat);
        sum(&freer) <= sum(&eased)
    };
    let mut is_free = vec![false; bars.len()];
    let mut result = eased.clone();
    for runs in same.into_values() {
        let rhythms = |own| {
            runs.iter()
                .flat_map(|r| (*r).clone())
                .filter(|b| keeps(own, *b))
                .count()
        };
        let is_fit = |r: &&Run| has_few_leaps(r) && (*r).clone().all(has_tune);
        if rhythms(&freer) > rhythms(&eased) && runs.iter().all(is_fit) {
            for run in runs {
                result[run.clone()].clone_from_slice(&freer[run.clone()]);
                is_free[run.clone()].fill(true);
            }
        }
    }
    for b in 1..bars.len() {
        if is_free[b] != is_free[b - 1] {
            // What was held there is not held in the other version.
            for n in &mut result[b - 1] {
                n.duration = n.duration.min(bars[b].start - n.start);
            }
        }
    }
    result.concat()
}

#[cfg(test)]
mod tests {
    fn notes(bar: i32, strokes: &[(i32, i32)]) -> Vec<crate::note::Note> {
        let note = |&(at, pitch): &(i32, i32)| crate::note::Note {
            start: 96 * bar + at,
            duration: 24,
            pitch,
            velocity: 70,
            onset: 0.0,
        };
        strokes.iter().map(note).collect()
    }

    #[test]
    fn the_left_hand_keeps_its_rhythm_where_it_need_not_leap() {
        let bars = [0, 96, 192].map(|start| crate::note::Bar { start, beats: 4 });
        let calm = [(0, 48), (12, 52), (24, 55), (36, 52)];
        let wild = [(0, 36), (12, 60), (24, 36), (36, 60)];
        let original = [notes(0, &calm), notes(1, &wild), notes(2, &calm)].concat();
        let held = [0, 1, 2].map(|bar| notes(bar, &[(0, 48)])).concat();
        let runs = [0..1, 1..2, 2..3];
        let versions = super::Versions {
            original: &original,
            eased: &held,
            freer: &original,
        };
        let found = super::left(&versions, &bars, &runs, &[], 0.5);
        let expected = [notes(0, &calm), notes(1, &[(0, 48)]), notes(2, &calm)].concat();
        assert_eq!(found, expected);
    }
}
