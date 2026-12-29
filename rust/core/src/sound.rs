//! When each note sounds, as a pianist with a pedal would play it.

/// Pressing just after the attack clears the old harmony, which is how pianists change pedal.
const PEDAL_DELAY: f64 = 0.08;
/// Seconds that the last notes ring on.
pub const RING: f64 = 3.0;
/// Below this, notes a step apart are bass and chord, not a tune.
const TUNE_LOW: i32 = 60;

/// Maps positions to seconds, following the tempo changes.
pub struct Clock {
    /// Position, seconds at it, and seconds a tick from there on.
    paces: Vec<(i32, f64, f64)>,
    swing: f64,
}

impl Clock {
    /// `slowing` has positions with the share of the normal tempo from there on.
    pub fn new(slowing: &[(i32, f64)], seconds_per_beat: f64, swing: f64) -> Self {
        let per_tick = seconds_per_beat / f64::from(crate::note::TICKS);
        let mut paces = vec![(0, 0.0, per_tick)];
        for (position, share) in slowing {
            let (before, at, pace) = paces[paces.len() - 1];
            paces.push((*position, at + f64::from(position - before) * pace, per_tick / share));
        }
        Self { paces, swing }
    }

    pub fn seconds_at(&self, position: i32) -> f64 {
        let i = self.paces.partition_point(|(start, _, _)| *start <= position).max(1) - 1;
        let (start, at, pace) = self.paces[i];
        at + (crate::swing::played(position, self.swing) - f64::from(start)) * pace
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sounding {
    pub note: crate::note::Note,
    pub start: f64,
    pub end: f64,
}

/// Each note with the seconds it starts and stops sounding.
///
/// Synthesizers may ignore the sustain pedal, so notes let go while it is down are held instead. A pianist pedals lightly
/// where the tune moves by a step, which here means that the old note does not outlast the new.
pub fn ringing(
    notes: &[crate::note::Note],
    pedal_changes: &[i32],
    clock: &crate::sound::Clock,
) -> Vec<crate::sound::Sounding> {
    let lifts: Vec<f64> = pedal_changes.iter().map(|c| clock.seconds_at(*c)).collect();
    let mut strikes = std::collections::BTreeMap::<i32, Vec<f64>>::new();
    for n in notes {
        strikes.entry(n.pitch).or_default().push(clock.seconds_at(n.start));
    }
    for times in strikes.values_mut() {
        times.sort_by(f64::total_cmp);
    }
    let next_strike = |pitch: i32, after: f64| {
        let times = strikes.get(&pitch)?;
        times.get(times.partition_point(|t| *t <= after)).copied()
    };
    let last = notes
        .iter()
        .map(|n| clock.seconds_at(n.start + n.duration))
        .fold(0.0, f64::max);
    let sounding = |n: &crate::note::Note| {
        let start = clock.seconds_at(n.start);
        // Letting go slightly early makes repeated keys sound again.
        let let_go = clock.seconds_at(n.start + n.duration) - 0.02;
        let mut end = let_go.max(start + 0.05);
        let pressed = lifts.partition_point(|t| *t <= end);
        if pressed > 0 && end >= lifts[pressed - 1] + PEDAL_DELAY {
            end = lifts.get(pressed).copied().unwrap_or(last + RING);
        }
        if n.pitch >= TUNE_LOW {
            // Notes struck together are a chord.
            let following = (n.pitch - 2..=n.pitch + 2).filter_map(|pitch| next_strike(pitch, start + 0.03));
            end = following.fold(end, |end, next| end.min(let_go.max(next)));
        }
        if let Some(again) = next_strike(n.pitch, start) {
            end = end.min(again - 0.005);
        }
        crate::sound::Sounding { note: *n, start, end }
    };
    notes.iter().map(sounding).collect()
}
