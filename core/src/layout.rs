//! Make a score easier to read without changing what is played.
//!
//! White gaps between short groups of notes made musicians misread less (Stenberg & Cross 2019,
//! <https://doi.org/10.1038/s41598-019-41445-1>). The same study found no use in spacing notes by duration, and more
//! mistakes with one phrase to a line, so neither is done here.

const LONGEST_GROUP: i32 = 8;
const USUAL_GROUP: f64 = 4.0;
/// E6 needs a third ledger line. Notes down to C5 need at most one when written an octave lower.
const TOO_HIGH: i32 = 88;
const STILL_FINE: i32 = 72;
/// An "8va" that comes and goes is harder to follow than a few ledger lines.
const FEWEST_HIGH: usize = 4;
const SHORTEST_8VA: i32 = 4 * crate::note::TICKS;

struct Opening {
    at: i32,
    cost: f64,
    previous: Option<usize>,
}

/// Positions after the first note where a new group of the tune begins, after long notes and rests rather than in the
/// flow.
pub fn phrase_starts(right: &[crate::note::Note]) -> Vec<i32> {
    let ticks = f64::from(crate::note::TICKS);
    let starts: Vec<i32> = crate::note::group_by_start(right).iter().map(|(s, _)| *s).collect();
    let Some(&first) = starts.first() else {
        return vec![];
    };
    let mut openings = vec![crate::layout::Opening {
        at: first,
        cost: 0.0,
        previous: None,
    }];
    for pair in starts.windows(2) {
        let here = pair[1];
        let wait = f64::from(here - pair[0]) / ticks;
        if here % crate::note::TICKS != 0 && wait < 1.0 {
            continue;
        }
        let mut best: Option<(f64, usize)> = None;
        for (i, there) in openings.iter().enumerate() {
            if here - there.at > LONGEST_GROUP * crate::note::TICKS && i + 1 < openings.len() {
                continue;
            }
            let length = f64::from(here - there.at) / ticks;
            let cost = there.cost + 0.15 * (length - USUAL_GROUP).powi(2) - wait.min(3.0);
            if best.is_none_or(|(least, _)| cost < least) {
                best = Some((cost, i));
            }
        }
        if let Some((cost, previous)) = best {
            openings.push(crate::layout::Opening {
                at: here,
                cost,
                previous: Some(previous),
            });
        }
    }
    let mut found = vec![];
    let mut position = Some(openings.len() - 1);
    while let Some(i) = position {
        found.push(openings[i].at);
        position = openings[i].previous;
    }
    found.reverse();
    found.split_off(1)
}

/// First and last start of each passage to write an octave lower under an "8va".
pub fn high_runs(right: &[crate::note::Note]) -> Vec<(i32, i32)> {
    let groups = crate::note::group_by_start(right);
    groups
        .split(|(_, group)| group[0].pitch < STILL_FINE)
        .filter_map(|run| {
            let high: Vec<i32> = run
                .iter()
                .filter(|(_, group)| group[group.len() - 1].pitch >= TOO_HIGH)
                .map(|(start, _)| *start)
                .collect();
            let (first, last) = (*high.first()?, *high.last()?);
            (high.len() >= FEWEST_HIGH && last - first >= SHORTEST_8VA).then_some((first, last))
        })
        .collect()
}

/// Cut a note or rest where one symbol would hide the beat it runs across.
///
/// Positions count from the bar. A tie across the middle of the bar takes more ink but shows where the beat is. Notes of
/// whole beats need none there, as in quarter, half, quarter.
pub fn written_segments(start: i32, end: i32, beats: i32, rest: bool) -> Vec<(i32, i32)> {
    const TICKS: i32 = crate::note::TICKS;
    let middle = (beats % 2 == 0 && beats >= 4)
        .then_some(beats * TICKS / 2)
        .filter(|m| start < *m && *m < end);
    let next_beat = (start / TICKS + 1) * TICKS;
    let mut cuts = std::collections::BTreeSet::new();
    if start % TICKS != 0 {
        cuts.extend(middle);
        if (rest || start % (TICKS / 2) != 0) && next_beat < end {
            cuts.insert(next_beat);
        }
    } else if rest && start != 0 {
        cuts.extend(middle);
    }
    let last_beat = end / TICKS * TICKS;
    if start % TICKS == 0 && end % TICKS != 0 && (end - start > 2 * TICKS || middle == Some(last_beat)) {
        cuts.insert(last_beat);
    }
    let edges: Vec<i32> = std::iter::once(start).chain(cuts).chain([end]).collect();
    edges.windows(2).map(|pair| (pair[0], pair[1])).collect()
}
