//! Decide where to change the sustain pedal.

/// Positions where the pedal is renewed: every bar and every chord, if anything is struck below the tune until the next.
pub fn pedal_changes(
    right: &[crate::note::Note],
    left: &[crate::note::Note],
    bars: &[crate::note::Bar],
    chords: &[crate::restyle::Change],
) -> Vec<i32> {
    let low = if left.is_empty() { right } else { left };
    let struck: std::collections::BTreeSet<i32> = low.iter().map(|n| n.start).collect();
    let begun: std::collections::BTreeSet<i32> = bars
        .iter()
        .map(|b| b.start)
        .chain(chords.iter().map(|c| c.start))
        .collect();
    let is_struck = |at: &i32| {
        let next = begun.range(at + 1..).next().copied().unwrap_or(i32::MAX);
        struck.range(at..&next).next().is_some()
    };
    let mut changes: Vec<i32> = begun.iter().copied().filter(is_struck).collect();
    changes.extend(crate::note::silences(right, left).iter().map(|(from, _)| from));
    changes.sort_unstable();
    changes.dedup();
    changes
}

#[cfg(test)]
mod tests {
    fn note(start: i32, duration: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration,
            pitch: 48,
            velocity: 80,
            onset: 0.0,
        }
    }

    #[test]
    fn the_pedal_follows_the_chords_to_any_beat() {
        let bars = [0, 96, 192].map(|start| crate::note::Bar { start, beats: 4 });
        let left = [0, 24, 48, 72, 96, 144].map(|start| note(start, 48));
        let chords = [0, 72, 144].map(|start| crate::restyle::Change {
            start,
            end: start + 72,
            bass: 0,
            chord: vec![0, 4, 7],
        });
        // Nothing is struck in the last bar, so what sounds there rings on.
        assert_eq!(super::pedal_changes(&[], &left, &bars, &chords), [0, 72, 96, 144]);
    }

    #[test]
    fn the_pedal_comes_up_where_both_hands_stop() {
        let bars = [crate::note::Bar { start: 0, beats: 4 }];
        let changes = |right: &[_], left: &[_]| super::pedal_changes(right, left, &bars, &[]);
        assert_eq!(changes(&[note(0, 24)], &[note(0, 36), note(72, 24)]), [0, 36]);
        assert_eq!(changes(&[note(36, 24)], &[note(0, 36), note(72, 24)]), [0]);
    }
}
