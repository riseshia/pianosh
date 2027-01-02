//! The left hand of a pianist for what the bass and the drums of a band play.
//!
//! A bass line sounds full because others fill the space above it. A pianist strikes the bass where it says something new
//! and goes on with the chord above it.

const TICKS: i32 = crate::note::TICKS;
const HALF: i32 = TICKS / 2;
/// The chords of the left hand. Lower ones are muddy, and higher ones belong to the right hand.
const CHORDS: std::ops::Range<i32> = 46..crate::compose::MIDDLE;
/// Above, an octave on top of the bass would leave its register.
const HIGHEST_OCTAVE: i32 = 43;
const LOWEST: i32 = 28;
/// How much more time a leap gets than it needs at least.
const HURRY: f64 = 1.1;
/// Seconds that the hand needs to open for an octave.
const ROOM: f64 = 0.32;

/// How much of the accompaniment is left.
#[derive(Clone, Copy, PartialEq)]
pub enum Density {
    Full,
    Eased,
    Easy,
}

/// What one bar is made from.
pub struct Bar<'a> {
    pub bar: crate::note::Bar,
    pub part: &'a crate::heard::Part,
    pub section: usize,
    /// As in `compose`.
    pub energy: usize,
    pub chords: Vec<(i32, i32, &'a crate::lead::ChordSpan)>,
}

/// Where the left hand strikes in the bars of a section.
#[derive(Default)]
struct Figure {
    /// Positions and the share of bars that have them.
    rhythm: Vec<(i32, f64)>,
    /// Where the drums answer the bass.
    answers: Vec<i32>,
    /// Positions and intervals above the bass of the chord that the bass keeps coming back to.
    riff: Vec<(i32, i32)>,
}

type Rhythm = std::collections::BTreeSet<i32>;

fn eighth(at: i32) -> i32 {
    at / HALF * HALF
}

/// Which bars of a section have something, as a share.
fn share(bars: &[&Bar], has: impl Fn(&Bar) -> bool) -> f64 {
    bars.iter().filter(|b| has(b)).count() as f64 / bars.len().max(1) as f64
}

fn rhythm(bar: &Bar, has_bass: bool) -> Rhythm {
    let low = bar.part.others.iter().filter(|n| n.pitch < crate::compose::MIDDLE);
    if has_bass {
        bar.part.bass.iter().map(|n| eighth(n.start)).collect()
    } else {
        low.map(|n| eighth(n.start)).collect()
    }
}

fn likeness(a: &Rhythm, b: &Rhythm) -> f64 {
    2.0 * a.intersection(b).count() as f64 / (a.len() + b.len()).max(1) as f64
}

fn figure(bars: &[&Bar]) -> Figure {
    /// Fewer strokes in a bar are no rhythm.
    const FEWEST: usize = 2;
    const RARE: f64 = 0.4;
    const OFTEN: f64 = 0.5;
    let has_bass = 2 * bars.iter().filter(|b| b.part.bass.len() >= FEWEST).count() >= bars.len();
    let own: Vec<Rhythm> = bars.iter().map(|b| rhythm(b, has_bass)).collect();
    // One that somebody has played. A vote on each position would give the same rhythm to all songs.
    let agreement = |r: &Rhythm| own.iter().map(|other| likeness(r, other)).sum::<f64>();
    let mut best = (Rhythm::new(), 0.0);
    for r in own.iter().filter(|r| r.len() >= FEWEST) {
        let all = agreement(r);
        if all > best.1 {
            best = (r.clone(), all);
        }
    }
    let often = |at: i32| own.iter().filter(|r| r.contains(&at)).count() as f64 / own.len() as f64;
    let kept = best.0.into_iter().map(|at| (at, often(at)));
    let rhythm = kept.filter(|s| s.1 >= RARE).collect();
    let beats = bars[0].bar.beats;
    let answers = (1..beats).map(|b| b * TICKS);
    let mut answers: Vec<i32> = answers
        .filter(|at| share(bars, |b| b.part.snares.contains(at)) >= OFTEN)
        .collect();
    // Drums that strike all beats leave the strong one to the bass.
    if answers.len() > 1 {
        answers.retain(|at| at % (2 * TICKS) != 0 || beats != 4);
    }
    let mut intervals = std::collections::BTreeMap::<_, usize>::new();
    for bar in bars {
        for (at, pitch) in moves(bar) {
            if let Some((_, _, c)) = bar.chord(at) {
                *intervals.entry((at, (pitch - c.bass).rem_euclid(12))).or_default() += 1;
            }
        }
    }
    let riff = intervals
        .into_iter()
        .filter(|(k, n)| k.1 != 0 && *n as f64 >= OFTEN * bars.len() as f64);
    Figure {
        rhythm,
        answers,
        riff: riff.map(|(k, _)| k).collect(),
    }
}

/// Where the bass goes on to another note.
fn moves(bar: &Bar) -> Vec<(i32, i32)> {
    let is_move =
        |w: &&[crate::note::Note]| (w[1].pitch - w[0].pitch) % 12 != 0 && eighth(w[0].start) != eighth(w[1].start);
    let notes = bar.part.bass.windows(2).filter(is_move);
    notes.map(|w| (eighth(w[1].start), w[1].pitch)).collect()
}

/// The end of a bar where the bass walks to the first note of the next.
fn run(bar: &Bar, next: Option<i32>) -> Vec<(i32, i32)> {
    let Some(goal) = next else { return vec![] };
    let half = (bar.bar.beats * TICKS / 2).max(TICKS);
    let mut line: Vec<(i32, i32)> = vec![];
    let mut before = (bar.bar.beats * TICKS, goal);
    let mut way = 0;
    for n in bar.part.bass.iter().rev().filter(|n| n.start >= half) {
        let step = before.1 - n.pitch;
        let is_step = (1..=2).contains(&step.abs()) && (way == 0 || step.signum() == way);
        if !is_step || before.0 - n.start > TICKS || n.start % HALF != 0 {
            break;
        }
        way = step.signum();
        before = (n.start, n.pitch);
        line.insert(0, before);
    }
    if line.len() < 2 { vec![] } else { line }
}

enum Stroke {
    Bass(i32),
    Chord,
    /// On to another tone of the chord, and to this one of the bass if there is one.
    Step(Option<i32>),
}

impl Bar<'_> {
    fn chord(&self, at: i32) -> Option<&(i32, i32, &crate::lead::ChordSpan)> {
        self.chords
            .iter()
            .find(|(a, b, _)| (*a..*b).contains(&(self.bar.start + at)))
    }

    /// What the bass plays at a position or just after it.
    fn bass(&self, at: i32) -> Option<i32> {
        let here = self.part.bass.iter().find(|n| (at..at + HALF).contains(&n.start));
        here.map(|n| n.pitch)
    }
}

/// Into the register where a pianist plays the bass of such a passage.
fn lowered(pitch: i32, lowest: i32) -> i32 {
    lowest + (pitch - lowest).rem_euclid(12)
}

/// How far apart the strokes of a bar are if they come evenly. Such a hand is learnt sooner than one with fewer strokes in
/// the rhythm of the song, which the next harder version keeps.
fn spacing(bar: &Bar, density: Density, seconds: f64) -> Option<i32> {
    let halves = bar.energy == 0 || seconds < crate::compose::FAST;
    // Halves do not fill a bar of three beats.
    (density == Density::Easy && bar.bar.beats % 2 == 0).then_some(if halves { 2 * TICKS } else { TICKS })
}

fn thinned(rhythm: &[(i32, f64)], bar: &Bar, density: Density, seconds: f64) -> Vec<i32> {
    /// In a second.
    const MOST: [f64; 3] = [4.0, 4.5, 4.7];
    /// A place in so many bars is usual.
    const USUAL: f64 = 0.6;
    /// What makes the rhythm what it is comes before a usual beat.
    const PUSH: f64 = 0.6;
    let beats = bar.bar.beats;
    let mut slots: std::collections::BTreeMap<i32, f64> =
        rhythm.iter().copied().filter(|s| s.0 < beats * TICKS).collect();
    if slots.len() < 3 {
        // A broken chord that comes to rest.
        let step = if seconds < crate::compose::FAST { TICKS } else { HALF };
        let places = (0..beats * TICKS).step_by(step as usize).enumerate();
        slots.extend(
            places
                .filter(|(i, _)| i % 4 != 3 || bar.energy > 0)
                .map(|(_, at)| (at, 0.0)),
        );
    }
    slots.insert(0, 1.0);
    // A band has drums to carry it on. A piano dies away.
    let gap = if bar.energy == 0 { 2 * TICKS } else { TICKS };
    for at in (TICKS..beats * TICKS).step_by(TICKS as usize) {
        if slots.range(at - gap + 1..=at).next().is_none() {
            slots.insert(at, 0.0);
        }
    }
    // The place off the beat that makes the rhythm what it is.
    let push = slots.iter().filter(|(at, often)| *at % TICKS != 0 && **often >= USUAL);
    let push = push.max_by(|a, b| a.1.total_cmp(b.1)).map(|(at, _)| *at);
    // Right before a beat that is usual too, it only leads to the beat.
    let is_upbeat = |at: i32| slots.get(&(at + HALF)).is_some_and(|often| *often >= USUAL);
    let upbeat = push.filter(|at| is_upbeat(*at));
    let worth = |at: i32, often: f64| {
        let place = if at == 0 {
            9.0
        } else if at == 2 * TICKS && beats == 4 {
            0.8
        } else if at % TICKS == 0 {
            0.5
        } else {
            0.0
        };
        place + often + if Some(at) == push { PUSH } else { 0.0 }
    };
    let mut order: Vec<(i32, f64)> = slots.into_iter().map(|(at, often)| (at, worth(at, often))).collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let share = f64::from(beats) / 4.0;
    let in_time = MOST[bar.energy] * f64::from(beats) * seconds;
    let most = [
        (Density::Full, in_time),
        (Density::Eased, in_time.min([3.0, 4.0, 4.0][bar.energy] * share)),
        (Density::Easy, in_time.min([2.0, 3.0, 3.0][bar.energy] * share)),
    ];
    let end = beats * TICKS;
    // Each has only what the fuller one has.
    for (own, most) in most {
        // With so few strokes, one just before a beat that is left out sounds like an ornament.
        if own == Density::Easy
            && let Some(upbeat) = upbeat
            && order.iter().any(|s| s.0 == upbeat + HALF)
        {
            order.iter_mut().filter(|s| s.0 == upbeat).for_each(|s| s.1 -= PUSH);
            order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        }
        let rest = order.split_off((most.round() as usize).max(1).min(order.len()));
        // For three beats, no note of a piano carries a song.
        for (at, worth) in rest {
            let before = order.iter().map(|s| s.0).filter(|s| *s < at).max().unwrap_or(0);
            let after = order.iter().map(|s| s.0).filter(|s| *s > at).min().unwrap_or(end);
            if after - before >= 3 * TICKS && at - before >= TICKS && after - at >= HALF {
                order.push((at, worth));
            }
        }
        order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        if own == density {
            break;
        }
    }
    order.into_iter().map(|s| s.0).collect()
}

/// The section that each section returns to, or itself. A phrase that returns is played alike.
fn origins(bars: &[Bar]) -> std::collections::BTreeMap<usize, usize> {
    let mut sections = std::collections::BTreeMap::<usize, Vec<&Bar>>::new();
    for bar in bars {
        sections.entry(bar.section).or_default().push(bar);
    }
    let line = |bar: &Bar| -> Vec<_> { bar.part.bass.iter().map(|n| (n.start, n.pitch)).collect() };
    let is_same = |a: &Bar, b: &Bar| !a.part.bass.is_empty() && line(a) == line(b);
    let mut origins = std::collections::BTreeMap::new();
    for (&section, own) in &sections {
        let returns = |earlier: &[&Bar]| {
            earlier[0].energy == own[0].energy && share(own, |b| earlier.iter().any(|e| is_same(b, e))) >= 0.5
        };
        let origin = sections.range(..section).find(|(_, earlier)| returns(earlier));
        let origin = origin.map_or(section, |(earlier, _)| origins[earlier]);
        origins.insert(section, origin);
    }
    origins
}

/// The left hand of each bar.
pub fn hands(bars: &[Bar], density: Density, seconds: f64) -> Vec<Vec<crate::note::Note>> {
    let mut sections = std::collections::BTreeMap::<(usize, i32), Vec<usize>>::new();
    let origins = origins(bars);
    for (i, b) in bars.iter().enumerate() {
        sections.entry((origins[&b.section], b.bar.beats)).or_default().push(i);
    }
    let mut result: Vec<Vec<crate::note::Note>> = vec![vec![]; bars.len()];
    for members in sections.values() {
        let own: Vec<&Bar> = members.iter().map(|i| &bars[*i]).collect();
        let figure = figure(&own);
        for &i in members {
            let next = bars.get(i + 1).and_then(|b| b.bass(0));
            result[i] = bar(&bars[i], &figure, next, density, seconds);
        }
    }
    result
}

fn bar(bar: &Bar, figure: &Figure, next: Option<i32>, density: Density, seconds: f64) -> Vec<crate::note::Note> {
    let length = bar.bar.beats * TICKS;
    let part = bar.part;
    // The band leaves the place free.
    let low: Rhythm = self::rhythm(bar, false);
    let spacing = spacing(bar, density, seconds);
    let drums = part.kicks.len() + part.snares.len();
    let is_break = figure.rhythm.len() >= 3 && part.bass.len() <= 1 && drums <= 1 && low.len() <= 1;
    let mut strokes = std::collections::BTreeMap::new();
    if !is_break {
        let places = spacing.map_or_else(
            || thinned(&figure.rhythm, bar, density, seconds),
            |spacing| (0..length).step_by(spacing as usize).collect(),
        );
        for at in places {
            let stroke = if bar.energy > 0 && figure.answers.contains(&at) {
                Stroke::Chord
            } else {
                Stroke::Step(bar.bass(at))
            };
            strokes.insert(at, stroke);
        }
    }
    let is_tone = |c: &crate::lead::ChordSpan, pitch: i32| {
        c.tones.contains(&pitch.rem_euclid(12)) || pitch.rem_euclid(12) == c.bass
    };
    for &(a, _, c) in &bar.chords {
        let at = (a - bar.bar.start).max(0);
        let heard = bar.bass(at).filter(|p| is_tone(c, *p));
        strokes.insert(at, Stroke::Bass(heard.unwrap_or(c.bass)));
    }
    // The bass comes back in the middle of the bar if there is no answer to it. Of two strokes one has to be the chord.
    if bar.energy > 0
        && spacing != Some(2 * TICKS)
        && bar.bar.beats == 4
        && let Some(Stroke::Step(_)) = strokes.get(&(2 * TICKS))
        && let Some((_, _, c)) = bar.chord(2 * TICKS)
    {
        let heard = bar.bass(2 * TICKS).filter(|p| is_tone(c, *p));
        strokes.insert(2 * TICKS, Stroke::Bass(heard.unwrap_or(c.bass)));
    }
    if density != Density::Easy {
        for (at, pitch) in moves(bar) {
            let Some((_, _, c)) = bar.chord(at) else { continue };
            if figure.riff.contains(&(at, (pitch - c.bass).rem_euclid(12)))
                && is_tone(c, pitch)
                && strokes.contains_key(&at)
            {
                strokes.insert(at, Stroke::Bass(pitch));
            }
        }
    }
    if density == Density::Full {
        let run = run(bar, next);
        let is_heard = |at: i32, c: &crate::lead::ChordSpan| run.iter().any(|r| r.0 == at && is_tone(c, r.1));
        let mut changes = bar.chords.iter().map(|(a, _, c)| (a - bar.bar.start, c));
        if let Some(first) = run.first()
            && changes.all(|(at, c)| at < first.0 || is_heard(at, c))
        {
            strokes.retain(|at, _| *at < first.0);
            strokes.extend(run.into_iter().map(|(at, pitch)| (at, Stroke::Bass(pitch))));
        }
    }
    played(bar, strokes, length, density, seconds)
}

/// The keys for the strokes of a bar.
fn played(
    bar: &Bar,
    strokes: std::collections::BTreeMap<i32, Stroke>,
    length: i32,
    density: Density,
    seconds: f64,
) -> Vec<crate::note::Note> {
    let lowest = match density {
        Density::Full => [36, 33, 28][bar.energy],
        Density::Eased => 36,
        Density::Easy => 40,
    };
    let time = |ticks: i32| f64::from(ticks) * seconds / f64::from(TICKS);
    let mut groups: Vec<(i32, Vec<i32>, i32)> = vec![];
    // The bass that the hand comes from, the last key above it and the way it goes.
    let (mut bass, mut last, mut way) = (lowest, None::<i32>, 1);
    let starts: Vec<i32> = strokes.keys().copied().chain([length]).collect();
    // How many steps there are from each stroke on until the hand goes elsewhere.
    let mut steps = vec![0; strokes.len()];
    for (i, stroke) in strokes.values().enumerate().rev() {
        if matches!(stroke, Stroke::Step(_)) {
            steps[i] = 1 + steps.get(i + 1).copied().unwrap_or(0);
        }
    }
    let center = |pitches: &[i32]| f64::from(pitches.iter().sum::<i32>()) / pitches.len() as f64;
    for (i, (at, stroke)) in strokes.into_iter().enumerate() {
        let Some((_, _, c)) = bar.chord(at) else { continue };
        let room = time(starts[i + 1] - at).min(if i == 0 {
            f64::INFINITY
        } else {
            time(at - starts[i - 1])
        });
        let is_tone = |p: &i32| c.tones.contains(&(p % 12));
        // The easy hand has one key at a time. A step right after the bass finds the third.
        let stroke = match stroke {
            Stroke::Chord if density == Density::Easy => Stroke::Step(None),
            other => other,
        };
        let (pitches, velocity) = match stroke {
            Stroke::Bass(pitch) => {
                let before = groups.last().filter(|(start, ..)| at - start < TICKS);
                bass = lowered(pitch, lowest);
                if bass < LOWEST {
                    bass += 12;
                }
                if let Some((start, pitches, _)) = before {
                    let is_far = |p: i32| {
                        time(at - start) < HURRY * crate::heard::needed((center(pitches) - f64::from(p)).abs())
                    };
                    // Above the middle it would be taken for the right hand's.
                    while is_far(bass) && f64::from(bass) + 6.0 < center(pitches) && bass + 12 < CHORDS.end {
                        bass += 12;
                    }
                }
                (last, way) = (None, 1);
                let has_octave = match density {
                    Density::Full => bar.energy == 2 || bar.energy == 1 && at == 0,
                    Density::Eased => bar.energy == 2 && at == 0,
                    Density::Easy => false,
                };
                let is_open = has_octave && bass <= HIGHEST_OCTAVE && room >= ROOM;
                let top = is_open.then_some(bass + 12);
                (
                    std::iter::once(bass).chain(top).collect(),
                    if is_open { 84 } else { 78 },
                )
            }
            Stroke::Chord => {
                let count = if density == Density::Full { 3 } else { 2 };
                let mut pitches: Vec<i32> = CHORDS.filter(is_tone).filter(|p| p - bass >= 5).collect();
                // The bass has its own tone already.
                if pitches.len() > count {
                    pitches.retain(|p| (p - bass) % 12 != 0);
                }
                // Close to the bass, so that the hand does not leap.
                pitches.truncate(count);
                last = pitches.last().copied();
                (pitches, 72)
            }
            Stroke::Step(heard) => {
                // The hand stays where it is if it is to be easy, and with the third the harmony is clear.
                let (closest, highest) = match density {
                    Density::Easy => (bass + 3, bass + 12),
                    _ => (bass + 5, CHORDS.end - 1),
                };
                let mut keys: Vec<i32> = (closest..=highest.min(CHORDS.end - 1)).filter(is_tone).collect();
                // Only a longer figure has the time to climb.
                let is_short = last.is_none() && steps[i] < 3 && density == Density::Full;
                let (before, struck) = groups.last().map_or((0, vec![]), |g| (g.0, g.1.clone()));
                if struck.iter().any(|p| (p - struck[0]) % 12 != 0) {
                    // One of the tones that still sound is no answer to a chord. Hardly any pianist plays that.
                    let from = center(&struck);
                    let in_time = |p: &i32| room >= HURRY * crate::heard::needed((f64::from(*p) - from).abs());
                    keys.retain(|p| !struck.contains(p) && in_time(p));
                    if keys.is_empty() {
                        if at % TICKS == 0 || starts[i + 1] - before > 2 * TICKS {
                            groups.push((at, struck, 70));
                        }
                        continue;
                    }
                }
                let is_near = |p: &i32| room >= HURRY * crate::heard::needed(f64::from(p - bass));
                if is_short && keys.iter().any(|p| CHORDS.contains(p) && is_near(p)) {
                    keys.retain(|p| CHORDS.contains(p));
                }
                let new = heard.filter(|p| is_tone(p) && (p - bass) % 12 != 0);
                let from = last.unwrap_or(bass);
                let on = |way: i32| {
                    let mut on: Vec<i32> = keys.iter().copied().filter(|p| (p - from) * way > 0).collect();
                    on.sort_by_key(|p| (p - from).abs());
                    on.first().copied()
                };
                let wanted = new.and_then(|new| {
                    let same = keys.iter().copied().filter(|p| (p - new) % 12 == 0 && *p != from);
                    same.min_by_key(|p| (p - from).abs())
                });
                let pitch = wanted.or_else(|| on(way)).or_else(|| on(-way));
                let Some(pitch) = pitch.or(keys.first().copied()) else {
                    continue;
                };
                way = (pitch - from).signum();
                last = Some(pitch);
                // A note that is held deserves more than one voice.
                let is_long = starts[i + 1] - at >= TICKS || bar.energy > 0 && at % TICKS == 0;
                let is_long = is_long && density != Density::Easy && room >= ROOM / 2.0;
                let other = keys
                    .iter()
                    .copied()
                    .filter(|p| (3..=9).contains(&(p - pitch).abs()) && CHORDS.contains(p));
                let other = other
                    .min_by_key(|p| (p - pitch).abs())
                    .filter(|_| is_long && CHORDS.contains(&pitch));
                let mut pitches: Vec<i32> = std::iter::once(pitch).chain(other).collect();
                pitches.sort_unstable();
                (pitches, 70)
            }
        };
        if !pitches.is_empty() {
            groups.push((at, pitches, velocity));
        }
    }
    let ends: Vec<i32> = groups.iter().skip(1).map(|g| g.0).chain([length]).collect();
    let notes = groups.into_iter().zip(ends).flat_map(|((at, pitches, velocity), end)| {
        pitches.into_iter().map(move |pitch| crate::note::Note {
            start: bar.bar.start + at,
            duration: end - at,
            pitch,
            velocity,
            onset: 0.0,
        })
    });
    notes.collect()
}

#[cfg(test)]
mod tests {
    fn bars() -> [crate::note::Bar; 4] {
        [0, 96, 192, 288].map(|start| crate::note::Bar { start, beats: 4 })
    }

    fn note(start: i32, pitch: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration: super::HALF,
            pitch,
            velocity: 80,
            onset: 0.0,
        }
    }

    fn chord() -> crate::lead::ChordSpan {
        crate::lead::ChordSpan {
            start: 0.0,
            end: 16.0,
            tones: vec![0, 4, 7],
            bass: 0,
        }
    }

    fn part(bass: &[(i32, i32)], kicks: &[i32], snares: &[i32]) -> crate::heard::Part {
        crate::heard::Part {
            bass: bass.iter().map(|&(at, pitch)| note(at, pitch)).collect(),
            others: vec![],
            kicks: kicks.to_vec(),
            snares: snares.to_vec(),
        }
    }

    /// What is struck in each of four bars, at half a second for a beat.
    fn played(parts: [&crate::heard::Part; 4], energy: usize, density: super::Density) -> Vec<Vec<(i32, Vec<i32>)>> {
        let chord = chord();
        let own: Vec<super::Bar> = bars()
            .into_iter()
            .zip(parts)
            .map(|(bar, part)| super::Bar {
                bar,
                part,
                section: 0,
                energy,
                chords: vec![(0, 384, &chord)],
            })
            .collect();
        let rows = super::hands(&own, density, 0.5).into_iter().zip(bars());
        rows.map(|(notes, bar)| {
            let groups = crate::note::group_by_start(&notes).into_iter();
            groups
                .map(|(at, g)| (at - bar.start, g.iter().map(|n| n.pitch).collect()))
                .collect()
        })
        .collect()
    }

    const PULSE: [(i32, i32); 8] = [
        (0, 36),
        (12, 36),
        (24, 36),
        (36, 36),
        (48, 36),
        (60, 36),
        (72, 36),
        (84, 36),
    ];

    #[test]
    fn a_repeated_bass_becomes_a_chord_that_rises_above_it() {
        let pulse = part(&PULSE, &[0, 48], &[]);
        let bar = &played([&pulse; 4], 0, super::Density::Full)[0];
        assert_eq!(bar[0], (0, vec![36]));
        let low = bar.iter().filter(|(_, pitches)| pitches[0] == 36).count();
        assert_eq!(low, 1, "{bar:?}");
        assert!(bar[1].1[0] < bar[2].1[0] && bar[2].1[0] < bar[3].1[0], "{bar:?}");
    }

    #[test]
    fn a_quiet_passage_of_a_fast_song_is_not_the_busiest() {
        let chord = chord();
        let silent = part(&[], &[], &[]);
        let strokes = |seconds: f64| {
            let own = [super::Bar {
                bar: bars()[0],
                part: &silent,
                section: 0,
                energy: 0,
                chords: vec![(0, 384, &chord)],
            }];
            let notes = super::hands(&own, super::Density::Full, seconds).remove(0);
            crate::note::group_by_start(&notes).len()
        };
        assert_eq!((strokes(0.5), strokes(0.4)), (6, 3));
    }

    #[test]
    fn a_chord_is_not_followed_by_one_of_its_own_tones() {
        let pulse = part(&PULSE, &[0, 48], &[24, 72]);
        for density in [super::Density::Full, super::Density::Eased] {
            for bar in played([&pulse; 4], 1, density) {
                let repeats =
                    |w: &[(i32, Vec<i32>)]| w[0].1.len() > 1 && w[1].1.len() == 1 && w[0].1.contains(&w[1].1[0]);
                assert!(!bar.windows(2).any(repeats), "{bar:?}");
            }
        }
    }

    #[test]
    fn the_snare_becomes_a_chord_between_the_basses() {
        let drums = part(&[(0, 36), (48, 36), (84, 36)], &[0, 48], &[24, 72]);
        let bar = &played([&drums; 4], 2, super::Density::Full)[0];
        let at = |at: i32| bar.iter().find(|g| g.0 == at).map(|g| g.1.clone()).unwrap();
        assert_eq!(at(0), [36, 48]);
        assert_eq!((at(24).len(), at(72).len()), (3, 3));
        assert_eq!(at(48)[0], 36);
    }

    #[test]
    fn a_little_easier_has_less_of_the_same_figure_and_easy_lies_within_an_octave() {
        let drums = part(&PULSE, &[0, 48], &[24, 72]);
        let all = [super::Density::Full, super::Density::Eased, super::Density::Easy];
        let bars = all.map(|density| played([&drums; 4], 1, density)[0].clone());
        let starts = bars
            .each_ref()
            .map(|b| b.iter().map(|g| g.0).collect::<std::collections::BTreeSet<_>>());
        assert!(
            starts[1].is_subset(&starts[0]) && starts[1].len() < starts[0].len(),
            "{starts:?}"
        );
        let widest = bars[2].iter().map(|g| g.1[g.1.len() - 1]).max().unwrap() - bars[2][0].1[0];
        assert!(widest <= 12, "{:?}", bars[2]);
    }

    #[test]
    fn the_easy_version_answers_with_the_third_alone() {
        // The bass plays the fifth where the snare answers.
        let drums = part(&[(0, 36), (24, 43), (48, 36), (72, 43)], &[0, 48], &[24, 72]);
        let easy = played([&drums; 4], 2, super::Density::Easy);
        let bar = [(0, vec![48]), (24, vec![52]), (48, vec![48]), (72, vec![52])];
        assert!(easy.iter().all(|b| *b == bar), "{easy:?}");
    }

    /// Where the left hand strikes in a bar that is like all others of its section.
    fn starts(bass: &[i32], beats: i32, energy: usize, density: super::Density, seconds: f64) -> Vec<i32> {
        let bass: Vec<_> = bass.iter().map(|at| (*at, 36)).collect();
        let (part, chord) = (part(&bass, &[0, 48], &[]), chord());
        let own = [super::Bar {
            bar: crate::note::Bar { start: 0, beats },
            part: &part,
            section: 0,
            energy,
            chords: vec![(0, 384, &chord)],
        }];
        let notes = super::hands(&own, density, seconds).remove(0);
        crate::note::group_by_start(&notes).iter().map(|g| g.0).collect()
    }

    #[test]
    fn the_easy_version_strikes_at_even_distances() {
        let easy = |energy, seconds| starts(&[0, 24, 60, 72], 4, energy, super::Density::Easy, seconds);
        assert_eq!(easy(2, 0.5), [0, 24, 48, 72]);
        assert_eq!(easy(2, 0.3), [0, 48]);
        // A quiet section.
        assert_eq!(easy(0, 0.5), [0, 48]);
        // The next harder one keeps the rhythm.
        let eased = |seconds| starts(&[0, 24, 60, 72], 4, 2, super::Density::Eased, seconds);
        assert_eq!((eased(0.5), eased(0.3)), (vec![0, 24, 60, 72], vec![0, 24, 60, 72]));
    }

    #[test]
    fn of_two_strokes_in_a_bar_one_is_the_chord() {
        let bass = part(&[(0, 36), (48, 36)], &[0, 48], &[]);
        let chord = chord();
        let own = [super::Bar {
            bar: bars()[0],
            part: &bass,
            section: 0,
            energy: 2,
            chords: vec![(0, 384, &chord)],
        }];
        let notes = super::hands(&own, super::Density::Easy, 0.3).remove(0);
        assert!(
            notes.len() == 2 && (notes[1].pitch - notes[0].pitch) % 12 != 0,
            "{notes:?}"
        );
    }

    #[test]
    fn a_chord_between_even_strokes_still_sounds() {
        let (part, first) = (part(&[(0, 36), (72, 38)], &[0], &[]), chord());
        let second = crate::lead::ChordSpan {
            tones: vec![2, 6, 9],
            bass: 2,
            ..chord()
        };
        let own = [super::Bar {
            bar: bars()[0],
            part: &part,
            section: 0,
            energy: 2,
            chords: vec![(0, 72, &first), (72, 384, &second)],
        }];
        let notes = super::hands(&own, super::Density::Easy, 0.3).remove(0);
        let groups = crate::note::group_by_start(&notes);
        assert_eq!(groups.iter().map(|g| g.0).collect::<Vec<_>>(), [0, 48, 72]);
        assert_eq!(groups[2].1[0].pitch % 12, 2);
    }

    #[test]
    fn in_three_beats_the_easy_version_keeps_the_beat_and_not_the_stroke_that_leads_to_it() {
        let easy = |bass: &[i32]| starts(bass, 3, 2, super::Density::Easy, 0.5);
        assert_eq!(easy(&[0, 36, 48]), [0, 48]);
        // Without the beat after it, it is the rhythm itself.
        assert_eq!(easy(&[0, 24, 36]), [0, 36]);
    }

    #[test]
    fn a_bass_that_walks_to_the_next_bar_is_kept() {
        let usual = part(&[(0, 36), (36, 36), (48, 36)], &[0, 48], &[]);
        let walk = part(&[(0, 36), (36, 36), (48, 41), (60, 40), (72, 38)], &[0, 48], &[]);
        let own = played([&usual, &usual, &walk, &usual], 1, super::Density::Full);
        let end: Vec<_> = own[2].iter().filter(|g| g.0 >= 48).cloned().collect();
        assert_eq!(end, [(48, vec![41]), (60, vec![40]), (72, vec![38])]);
        // Easier versions keep to the figure.
        let easy = played([&usual, &usual, &walk, &usual], 1, super::Density::Easy);
        assert_eq!(easy[2], easy[1]);
    }

    #[test]
    fn a_note_right_after_the_first_does_not_take_its_place() {
        let quick = part(&[(0, 36), (6, 40), (24, 36), (48, 36)], &[0, 48], &[]);
        assert_eq!(played([&quick; 4], 1, super::Density::Full)[0][0].1[0], 36);
    }

    #[test]
    fn a_figure_without_bass_and_drums_is_no_break() {
        let figure = [(0, 48), (12, 52), (36, 55), (60, 52)].map(|(at, pitch)| note(at, pitch));
        let alone = crate::heard::Part {
            others: figure.to_vec(),
            ..Default::default()
        };
        assert!(played([&alone; 4], 1, super::Density::Full)[0].len() >= 4);
    }

    #[test]
    fn the_bass_stays_below_the_middle_however_fast_the_song_is() {
        let silent = part(&[], &[], &[]);
        let chord = crate::lead::ChordSpan {
            tones: vec![5, 9, 0],
            bass: 5,
            ..chord()
        };
        let bar = super::Bar {
            bar: bars()[0],
            part: &silent,
            section: 0,
            energy: 0,
            chords: vec![(0, 96, &chord)],
        };
        let strokes = [
            (0, super::Stroke::Bass(36)),
            (24, super::Stroke::Chord),
            (36, super::Stroke::Bass(46)),
        ];
        let notes = super::played(&bar, strokes.into(), 96, super::Density::Full, 0.2);
        assert!(notes.iter().all(|n| n.pitch < crate::compose::MIDDLE), "{notes:?}");
    }

    #[test]
    fn a_wrong_note_of_the_bass_is_not_played() {
        let wrong = part(&[(0, 37), (36, 42), (48, 36), (72, 36)], &[0, 48], &[]);
        let own = played([&wrong; 4], 1, super::Density::Full);
        let pitches: Vec<i32> = own[0].iter().flat_map(|g| g.1.clone()).collect();
        assert!(pitches.iter().all(|p| [0, 4, 7].contains(&(p % 12))), "{pitches:?}");
        assert_eq!(own[0][0].1[0], 36);
    }

    #[test]
    fn each_chord_gets_its_bass() {
        let (first, second) = (
            chord(),
            crate::lead::ChordSpan {
                tones: vec![2, 6, 9],
                bass: 2,
                ..chord()
            },
        );
        let part = part(&[(0, 36), (24, 40), (48, 43)], &[0], &[24]);
        let own = [super::Bar {
            bar: bars()[0],
            part: &part,
            section: 0,
            energy: 1,
            chords: vec![(0, 72, &first), (72, 384, &second)],
        }];
        for density in [super::Density::Full, super::Density::Eased, super::Density::Easy] {
            let notes = super::hands(&own, density, 0.5).remove(0);
            let bass = notes.iter().filter(|n| n.start == 72).map(|n| n.pitch).min();
            assert_eq!(bass.map(|p| p % 12), Some(2));
        }
    }
}
