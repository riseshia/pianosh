//! Decide where to change the sustain pedal.

/// How different two half bars must sound, as the share of pitch classes they do not have in common.
const HARMONY_CHANGE: f64 = 0.5;

/// Positions where the pedal is renewed: every bar, and mid-bar when the harmony moves.
pub fn pedal_changes(right: &[crate::note::Note], left: &[crate::note::Note], bars: &[crate::note::Bar]) -> Vec<i32> {
    const TICKS: i32 = crate::note::TICKS;
    let notes = if left.is_empty() { right } else { left };
    let mut changes = vec![];
    let mut previous = (None, std::collections::BTreeSet::new());
    for bar in bars {
        let half = if bar.beats > 2 { (bar.beats + 1) / 2 } else { bar.beats } * TICKS;
        let end = bar.start + bar.beats * TICKS;
        for (from, to) in [(bar.start, bar.start + half), (bar.start + half, end)] {
            let inside: Vec<i32> = notes
                .iter()
                .filter(|n| from <= n.start && n.start < to)
                .map(|n| n.pitch)
                .collect();
            let Some(lowest) = inside.iter().min() else { continue };
            let bass = Some(lowest % 12);
            let classes: std::collections::BTreeSet<i32> = inside.iter().map(|p| p % 12).collect();
            let apart = classes.symmetric_difference(&previous.1).count() as f64;
            let together = classes.union(&previous.1).count() as f64;
            if from == bar.start || (bass != previous.0 && apart >= HARMONY_CHANGE * together) {
                changes.push(from);
            }
            previous = (bass, classes);
        }
    }
    changes
}
