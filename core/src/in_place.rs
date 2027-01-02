//! **A little easier**: the strokes of the original with smaller grips, and with the left hand in one place for each chord.
//!
//! Nothing here asks how hard a place is. What becomes of a bar follows from its chord, its figure and the next bass, so
//! bars that are equal stay equal.

const OCTAVE: i32 = 12;
/// The widest grip, a sixth.
const GRIP: i32 = 9;
/// The closest key beside another one of the left hand. Low seconds are only noise.
const APART: i32 = 3;
/// In seconds. With less time, a way over more than an octave is a leap.
const HURRY: f64 = 0.5;

struct Stroke {
    at: i32,
    /// As it was.
    notes: Vec<crate::note::Note>,
    keys: Vec<i32>,
}

impl Stroke {
    fn bass(&self) -> i32 {
        self.keys[0]
    }

    fn top(&self) -> i32 {
        self.keys[self.keys.len() - 1]
    }

    /// At most two keys within a sixth. One of them is `keep`, the other one of those that are there, the third first.
    fn lighten(&mut self, keep: i32, third: Option<i32>) {
        if self.keys.len() < 2 || self.keys.len() == 2 && self.top() - self.bass() <= GRIP {
            return;
        }
        let far = |p: &i32| (p - keep).abs();
        let others = self.keys.iter().copied().filter(|p| (APART..=GRIP).contains(&far(p)));
        let other = others.min_by_key(|p| (Some(p % OCTAVE) != third, -far(p)));
        self.keys = [Some(keep), other].into_iter().flatten().collect();
        self.keys.sort_unstable();
    }

    /// What is new is held as long as the longest note was.
    fn written(self) -> impl Iterator<Item = crate::note::Note> {
        let longest = self.notes.iter().map(|n| n.duration).max().unwrap_or(0);
        self.keys.into_iter().map(move |pitch| {
            let own = self.notes.iter().find(|n| n.pitch == pitch).copied();
            own.unwrap_or(crate::note::Note {
                pitch,
                duration: longest,
                ..self.notes[0]
            })
        })
    }
}

fn strokes(hand: &[crate::note::Note]) -> Vec<Stroke> {
    let strokes = crate::note::group_by_start(hand).into_iter();
    strokes
        .map(|(at, notes)| Stroke {
            at,
            keys: notes.iter().map(|n| n.pitch).collect(),
            notes,
        })
        .collect()
}

/// A chord within a bar, with the strokes of the left hand in it.
struct Place<'a> {
    from: i32,
    to: i32,
    chord: &'a crate::restyle::Change,
    strokes: std::ops::Range<usize>,
}

impl Place<'_> {
    fn third(&self) -> Option<i32> {
        third(self.chord)
    }

    fn has(&self, pitch: i32) -> bool {
        self.chord.chord.iter().any(|t| (t - pitch) % OCTAVE == 0)
    }

    /// The tones of the chord that the hand reaches from its bass.
    fn tones(&self, bass: i32) -> Vec<i32> {
        (bass + APART..=bass + OCTAVE).filter(|p| self.has(*p)).collect()
    }
}

fn third(chord: &crate::restyle::Change) -> Option<i32> {
    let is_third = |t: &&i32| matches!((**t - chord.chord[0]).rem_euclid(OCTAVE), 3 | 4);
    chord.chord.iter().find(is_third).map(|t| t.rem_euclid(OCTAVE))
}

fn places<'a>(song: &'a crate::session::Song, left: &[Stroke]) -> Vec<Place<'a>> {
    let chords = song.bars.iter().flat_map(|bar| {
        let within = move |c: &'a crate::restyle::Change| {
            let (from, to) = (c.start.max(bar.start), c.end.min(crate::restyle::bar_end(*bar)));
            (from < to).then_some((from, to, c))
        };
        song.harmony.iter().filter_map(within)
    });
    let places = chords.map(|(from, to, chord)| {
        let index = |at| left.partition_point(|s| s.at < at);
        let strokes = index(from)..index(to);
        Place {
            from,
            to,
            chord,
            strokes,
        }
    });
    places.filter(|p| !p.strokes.is_empty()).collect()
}

/// Presses a figure that is wider than an octave between its bass and the octave above. What was higher is not lower now.
fn press(place: &Place<'_>, own: &mut [Stroke]) {
    let lowest = own.iter().map(Stroke::bass).min();
    let highest = own.iter().map(Stroke::top).max();
    if highest.zip(lowest).is_none_or(|(high, low)| high - low <= OCTAVE) {
        return;
    }
    let low = crate::restyle::LOWEST_BASS;
    let bass = low + (own[0].bass() - low).rem_euclid(OCTAVE);
    own[0].keys = vec![bass];
    let tones = place.tones(bass);
    // A single key that is not in the chord leads to another one.
    let leads = |s: &Stroke| s.keys.len() == 1 && !place.has(s.bass());
    let above = || own[1..].iter().filter(|s| !leads(s)).map(Stroke::top);
    let ranks: std::collections::BTreeSet<i32> = above().collect();
    let Some(last) = tones.len().checked_sub(1) else { return };
    for stroke in &mut own[1..] {
        if leads(stroke) {
            stroke.keys = vec![bass + (stroke.bass() - bass).rem_euclid(OCTAVE)];
            continue;
        }
        let rank = ranks.range(..stroke.top()).count();
        let key = if ranks.len() > 1 {
            tones[(rank as f64 * last as f64 / (ranks.len() - 1) as f64).round_ties_even() as usize]
        } else {
            let third = tones.iter().find(|t| Some(*t % OCTAVE) == place.third());
            *third.unwrap_or(&tones[0])
        };
        let far = |t: &i32| (t - key).abs();
        let others = tones.iter().copied().filter(|t| (APART..=GRIP).contains(&far(t)));
        let other = others
            .min_by_key(|t| (*t > key, far(t)))
            .filter(|_| stroke.keys.len() > 1);
        stroke.keys = [Some(key), other].into_iter().flatten().collect();
        stroke.keys.sort_unstable();
    }
}

/// The last stroke before a far bass is the nearest key of its chord, if there is hardly time for the way. That may be
/// the bass.
fn come_near(places: &[Place<'_>], left: &mut [Stroke], seconds_per_tick: f64, is_free: impl Fn(&Stroke) -> bool) {
    for pair in places.windows(2) {
        let (place, next) = (&pair[0], pair[1].strokes.start);
        let last = place.strokes.end - 1;
        let time = f64::from(left[next].at - left[last].at) * seconds_per_tick;
        // Twice the way between the middles of the grips.
        let way = left[next].bass() + left[next].top() - left[last].bass() - left[last].top();
        if last == place.strokes.start || time >= HURRY || way.abs() <= 2 * OCTAVE || !is_free(&left[last]) {
            continue;
        }
        let bass = left[place.strokes.start].bass();
        let keys = [bass].into_iter().chain(place.tones(bass));
        if let Some(near) = keys.min_by_key(|t| (t - left[next].bass()).abs()) {
            left[last].keys = vec![near];
        }
    }
}

/// Takes the left hand off a key that it came to and that the right one still holds, to the next free one below.
fn make_way(places: &[Place<'_>], left: &mut [Stroke], right: &[Stroke]) {
    let sounding = right
        .iter()
        .flat_map(|s| s.notes.iter().filter(|n| s.keys.contains(&n.pitch)));
    let sounding: Vec<_> = sounding.map(|n| (n.pitch, n.start + 1..n.start + n.duration)).collect();
    let is_held = |key: i32, at: i32| sounding.iter().any(|(pitch, time)| *pitch == key && time.contains(&at));
    for place in places {
        let bass = left[place.strokes.start].bass();
        for stroke in &mut left[place.strokes.clone()] {
            let was = |key| stroke.notes.iter().any(|n| n.pitch == key);
            let Some(held) = stroke.keys.iter().position(|k| !was(*k) && is_held(*k, stroke.at)) else {
                continue;
            };
            let key = stroke.keys.remove(held);
            let fits = |k: &i32| {
                stroke
                    .keys
                    .iter()
                    .all(|other| (APART..=GRIP).contains(&(k - other).abs()))
            };
            let below = [bass].into_iter().chain(place.tones(bass)).filter(|k| *k < key);
            let free = below.filter(|k| fits(k) && !is_held(*k, stroke.at)).max();
            // Without one, a stroke that has no other key stays as it is.
            stroke.keys.extend(free.or(stroke.keys.is_empty().then_some(key)));
            stroke.keys.sort_unstable();
        }
    }
}

/// Needs the chords that were heard.
pub fn hands(song: &crate::session::Song, full: &crate::arrange::HandPair) -> crate::arrange::HandPair {
    let sung: crate::note::Places = song
        .tune
        .iter()
        .flat_map(|t| &t.notes)
        .map(crate::note::place)
        .collect();
    let is_tune = |n: &crate::note::Note| crate::shorten::is_tune(n) || sung.contains(&crate::note::place(n));
    let is_free = |s: &Stroke| !s.notes.iter().any(is_tune);
    let (mut right, mut left) = (strokes(&full.0), strokes(&full.1));
    for stroke in &mut right {
        let tune: Vec<i32> = stroke.notes.iter().filter(|n| is_tune(n)).map(|n| n.pitch).collect();
        let chord = song.harmony.iter().find(|c| (c.start..c.end).contains(&stroke.at));
        stroke.lighten(*tune.last().unwrap_or(&stroke.top()), chord.and_then(third));
        stroke.keys.extend(tune);
        stroke.keys.sort_unstable();
        stroke.keys.dedup();
    }
    let places = places(song, &left);
    for place in &places {
        let own = &mut left[place.strokes.clone()];
        if own.iter().all(is_free) {
            press(place, own);
        }
        for (i, stroke) in own.iter_mut().enumerate().filter(|(_, s)| is_free(s)) {
            let keep = if i == 0 { stroke.bass() } else { stroke.top() };
            stroke.lighten(keep, place.third());
        }
    }
    come_near(
        &places,
        &mut left,
        song.seconds_per_beat / f64::from(crate::note::TICKS),
        is_free,
    );
    for place in &places {
        let Some(third) = place.third() else { continue };
        let inside = |s: &&Stroke| (place.from..place.to).contains(&s.at);
        let strokes = || right.iter().chain(&left).filter(inside);
        let had = strokes().any(|s| s.notes.iter().any(|n| n.pitch % OCTAVE == third));
        let has = strokes().any(|s| s.keys.iter().any(|p| p % OCTAVE == third));
        let bass = left[place.strokes.start].bass();
        let back = place.tones(bass).into_iter().find(|t| t % OCTAVE == third);
        let second = left[place.strokes.clone()].get_mut(1).filter(|s| is_free(s));
        if let (true, false, Some(back), Some(second)) = (had, has, back, second) {
            second.keys = vec![back];
        }
    }
    make_way(&places, &mut left, &right);
    let written = |hand: Vec<Stroke>| -> Vec<_> { hand.into_iter().flat_map(Stroke::written).collect() };
    let (right, mut left) = (written(right), written(left));
    for n in &mut left {
        // The key is free again when the right hand strikes it.
        let struck = right.iter().find(|r| r.pitch == n.pitch && r.start > n.start);
        n.duration = n.duration.min(struck.map_or(i32::MAX, |r| r.start - n.start));
    }
    (right, left)
}

#[cfg(test)]
mod tests {
    const TUNE: i32 = 96;
    const C: i32 = 0;
    const F: i32 = 5;

    /// Strokes that are held for a quarter, from their places in eighths, in bars of four beats with a major chord each.
    /// No key is held by one hand while the other one strikes it.
    fn eased(
        roots: &[i32],
        right: &[(i32, &[i32])],
        left: &[(i32, &[i32])],
        sung: &[(i32, i32)],
    ) -> [Vec<(i32, Vec<i32>)>; 2] {
        let tune: Vec<_> = sung.iter().map(|&(at, pitch)| note(at, pitch, TUNE)).collect();
        let hand = |strokes: &[(i32, &[i32])]| -> Vec<crate::note::Note> {
            let notes = strokes.iter().flat_map(|(at, keys)| keys.iter().map(|k| (*at, *k)));
            let loud = |n: &(i32, i32)| if sung.contains(n) { TUNE } else { 50 };
            notes.map(|n| note(n.0, n.1, loud(&n))).collect()
        };
        let bars = (0..).zip(roots);
        let harmony = bars.clone().map(|(i, &root)| crate::restyle::Change {
            start: i * 96,
            end: (i + 1) * 96,
            bass: root,
            chord: vec![root, (root + 4) % 12, (root + 7) % 12],
        });
        let song = crate::session::Song {
            harmony: harmony.collect(),
            bars: bars
                .map(|(i, _)| crate::note::Bar {
                    start: i * 96,
                    beats: 4,
                })
                .collect(),
            tune: Some(crate::arrange::Tune {
                notes: tune,
                spans: vec![],
            }),
            ..serde_json::from_value(serde_json::json!({
                "name": "", "notes": [], "bars": [], "seconds_per_beat": 0.5, "duration": 2.0, "tune": null,
                "sections": [], "slowing": [],
            }))
            .unwrap()
        };
        let (right, left) = super::hands(&song, &(hand(right), hand(left)));
        for (a, b) in right.iter().flat_map(|a| left.iter().map(move |b| (a, b))) {
            let is_apart = a.start + a.duration <= b.start || b.start + b.duration <= a.start;
            assert!(a.pitch != b.pitch || is_apart, "{a:?} {b:?}");
        }
        [right, left].map(|hand| {
            let strokes = crate::note::group_by_start(&hand).into_iter();
            strokes
                .map(|(at, g)| (at / 12, g.iter().map(|n| n.pitch).collect()))
                .collect()
        })
    }

    fn note(at: i32, pitch: i32, velocity: i32) -> crate::note::Note {
        crate::note::Note {
            start: at * 12,
            duration: 24,
            pitch,
            velocity,
            onset: 0.0,
        }
    }

    fn keys(hand: &[(i32, Vec<i32>)]) -> Vec<Vec<i32>> {
        hand.iter().map(|s| s.1.clone()).collect()
    }

    #[test]
    fn a_grip_becomes_two_keys_with_the_tune_and_the_third() {
        let right: [(i32, &[i32]); 3] = [(0, &[64, 67, 72]), (2, &[60, 72]), (4, &[67, 72])];
        let [right, _] = eased(&[C], &right, &[(0, &[48])], &[(0, 72), (2, 72), (4, 72)]);
        assert_eq!(keys(&right), [vec![64, 72], vec![72], vec![67, 72]]);
    }

    #[test]
    fn what_is_sung_stays_in_both_hands() {
        let sung = [(0, 60), (0, 76), (4, 60)];
        let left: [(i32, &[i32]); 3] = [(0, &[36]), (2, &[43, 52, 60]), (4, &[40, 55, 60])];
        let [right, left] = eased(&[C], &[(0, &[60, 67, 76])], &left, &sung);
        assert!([60, 76].iter().all(|p| right[0].1.contains(p)), "{right:?}");
        assert_eq!(left[2].1, [40, 55, 60]);
        assert_eq!(left[0].1, [36]);
    }

    #[test]
    fn a_wide_figure_keeps_its_strokes_and_its_ups_and_downs_within_an_octave() {
        let left: [(i32, &[i32]); 6] = [
            (0, &[36]),
            (1, &[43]),
            (2, &[52]),
            (3, &[55, 60]),
            (4, &[52]),
            (5, &[43]),
        ];
        let [_, left] = eased(&[C, C], &[], &left, &[]);
        assert_eq!(left.iter().map(|s| s.0).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
        assert_eq!(
            keys(&left),
            [vec![48], vec![52], vec![55], vec![55, 60], vec![55], vec![52]]
        );
        // The right hand still holds the key that the last stroke would come to.
        let [_, left] = eased(&[C], &[(1, &[60])], &[(0, &[36]), (1, &[43]), (2, &[55])], &[]);
        assert_eq!(keys(&left), [[48], [52], [55]]);
    }

    #[test]
    fn a_key_outside_the_chord_still_leads_on() {
        let left: [(i32, &[i32]); 4] = [(0, &[36]), (2, &[55, 64]), (6, &[38]), (8, &[41])];
        let [_, left] = eased(&[C, F], &[], &left, &[]);
        assert_eq!(left[2].1, [50]);
    }

    #[test]
    fn the_stroke_before_a_far_bass_is_near_if_there_is_hardly_time() {
        const E_FLAT: i32 = 3;
        let before = |root: i32, [bass, second, last]: [i32; 3], at: i32, next: i32| -> Vec<i32> {
            let left: [(i32, &[i32]); 4] = [(0, &[bass]), (2, &[second]), (at, &[last]), (8, &[next])];
            eased(&[root, F], &[], &left, &[])[1][2].1.clone()
        };
        assert_eq!(before(C, [36, 40, 48], 7, 29), [36]);
        assert_eq!(before(C, [36, 40, 48], 5, 29), [48]);
        // A bass that goes up an octave because it is too low.
        assert_eq!(before(E_FLAT, [39, 43, 58], 7, 41), [51]);
    }

    #[test]
    fn a_third_that_was_lost_comes_back() {
        let left: [(i32, &[i32]); 3] = [(0, &[48, 52, 60]), (4, &[55]), (6, &[60])];
        let [_, left] = eased(&[C], &[], &left, &[]);
        assert!(left.iter().any(|s| s.1.contains(&52)), "{left:?}");
        let left: [(i32, &[i32]); 3] = [(0, &[48]), (4, &[55]), (6, &[60])];
        let [_, now] = eased(&[C], &[], &left, &[]);
        assert_eq!(keys(&now), [[48], [55], [60]]);
        // Nothing to do, and no chord to do it in.
        assert!(eased(&[C], &[], &[], &[])[1].is_empty());
        assert_eq!(keys(&eased(&[], &[(1, &[48])], &left, &[])[1]), [[48], [55], [60]]);
    }
}
