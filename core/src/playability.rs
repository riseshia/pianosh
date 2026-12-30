//! Find passages that two hands cannot physically play as written, whatever the player's level.

/// A twelfth is out of reach for nearly everyone unless rolled.
const MAX_STRETCH: i32 = 16;
/// Semitones a hand can travel and still land, given this many seconds.
const LEAP_BASE: f64 = 12.0;
const LEAP_PER_SECOND: f64 = 120.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    SameKey,
    HandsOverlap,
    Stretch,
    TooManyNotes,
    Leap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Issue {
    pub start: i32,
    pub kind: crate::playability::Kind,
}

/// Semitones that a hand can go to land in time.
pub fn furthest(seconds: f64) -> f64 {
    LEAP_BASE + LEAP_PER_SECOND * seconds
}

pub fn find_issues(
    right: &[crate::note::Note],
    left: &[crate::note::Note],
    seconds_per_tick: f64,
) -> Vec<crate::playability::Issue> {
    let (rights, lefts) = (crate::note::group_by_start(right), crate::note::group_by_start(left));
    let mut issues = Vec::new();
    let mut found = |start, kind| issues.push(crate::playability::Issue { start, kind });
    for (start, struck) in &rights {
        let Ok(i) = lefts.binary_search_by_key(start, |(other, _)| *other) else {
            continue;
        };
        let below = &lefts[i].1;
        if struck.iter().any(|r| below.iter().any(|l| l.pitch == r.pitch)) {
            found(*start, crate::playability::Kind::SameKey);
        } else if below[below.len() - 1].pitch > struck[0].pitch {
            found(*start, crate::playability::Kind::HandsOverlap);
        }
    }
    for hand in [&rights, &lefts] {
        let mut previous: Option<(i32, i32, i32)> = None;
        for (start, group) in hand {
            let (low, high) = (group[0].pitch, group[group.len() - 1].pitch);
            if high - low > MAX_STRETCH {
                found(*start, crate::playability::Kind::Stretch);
            }
            if group.len() > 5 {
                found(*start, crate::playability::Kind::TooManyNotes);
            }
            if let Some((at, before_low, before_high)) = previous {
                let travel = (low - before_low).abs().min((high - before_high).abs());
                let reach = crate::playability::furthest(f64::from(start - at) * seconds_per_tick);
                if f64::from(travel) > reach {
                    found(*start, crate::playability::Kind::Leap);
                }
            }
            previous = Some((*start, low, high));
        }
    }
    issues
}
