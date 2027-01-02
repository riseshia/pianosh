//! Which notes get a finger number: those where the hand does something else than a reader would take for granted.

pub type Numbers = std::collections::BTreeMap<(i32, i32), usize>;

/// An octave, in steps of the staff. A hand that opens to more than this has moved.
const OCTAVE: i32 = 7;

/// A key as a reader finds it, on a line or in a space. Both count from the thumb towards the little finger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    step: i32,
    pitch: i32,
}

#[derive(Clone, Copy)]
enum Place {
    Struck(Key),
    /// The step that the finger lies over if the hand is closed.
    Over(i32),
    Unclear,
}

impl Place {
    fn step(self) -> Option<i32> {
        match self {
            Self::Struck(key) => Some(key.step),
            Self::Over(step) => Some(step),
            Self::Unclear => None,
        }
    }
}

/// Where a reader takes the fingers to be.
struct Position([Place; 5]);

impl Position {
    /// `struck` from the thumb on, and not empty.
    fn around(struck: &[(Key, usize)]) -> Self {
        let mut places = [Place::Unclear; 5];
        let (low, high) = (struck[0], struck[struck.len() - 1]);
        for finger in 1..=5 {
            let from = |(key, other): (Key, usize)| Place::Over(key.step + finger as i32 - other as i32);
            if finger < low.1 {
                places[finger - 1] = from(low);
            } else if finger > high.1 {
                places[finger - 1] = from(high);
            }
        }
        for pair in struck.windows(2) {
            let ((a, from), (b, to)) = (pair[0], pair[1]);
            if b.step - a.step == to as i32 - from as i32 {
                for finger in from + 1..to {
                    places[finger - 1] = Place::Over(a.step + (finger - from) as i32);
                }
            }
        }
        for &(key, finger) in struck {
            places[finger - 1] = Place::Struck(key);
        }
        Self(places)
    }

    fn struck(&self) -> Vec<(Key, usize)> {
        let struck = (1..).zip(self.0).filter_map(|(finger, place)| match place {
            Place::Struck(key) => Some((key, finger)),
            _ => None,
        });
        struck.collect()
    }

    fn finger_for(&self, key: Key) -> Option<usize> {
        let find = |is_it: &dyn Fn(Place) -> bool| self.0.iter().position(|p| is_it(*p)).map(|i| i + 1);
        let there = find(&|p| matches!(p, Place::Struck(k) if k.pitch == key.pitch))
            .or_else(|| find(&|p| matches!(p, Place::Over(step) if step == key.step)))
            .or_else(|| find(&|p| p.step() == Some(key.step)));
        if there.is_some() {
            return there;
        }
        // The outer fingers reach out, unless they have just been somewhere else.
        let (low, high) = (self.0[0].step()?, self.0[4].step()?);
        match (self.0[0], self.0[4]) {
            (_, Place::Over(_)) if key.step > high && key.step - low <= OCTAVE => Some(5),
            (Place::Over(_), _) if key.step < low && high - key.step <= OCTAVE => Some(1),
            _ => None,
        }
    }

    /// After a grip that the hand opens for, or else moves to.
    fn then(&self, grip: &[(Key, usize)]) -> Self {
        let elsewhere = |&(key, finger): &(Key, usize)| matches!(self.0[finger - 1], Place::Struck(k) if k != key);
        if grip.iter().any(elsewhere) {
            return Self::around(grip);
        }
        let mut all = [self.struck(), grip.to_vec()].concat();
        all.sort_unstable_by_key(|(_, finger)| *finger);
        all.dedup();
        let in_order = all.windows(2).all(|pair| pair[0].0.pitch < pair[1].0.pitch);
        if in_order && all[all.len() - 1].0.step - all[0].0.step <= OCTAVE {
            Self::around(&all)
        } else {
            Self::around(grip)
        }
    }
}

/// Chords that fall into the hand: no wider than five fingers, or between the thumb and the little finger.
fn is_plain(grip: &[(Key, usize)]) -> bool {
    let (low, high) = (grip[0], grip[grip.len() - 1]);
    grip.len() > 1 && (high.0.step - low.0.step <= 4 || (low.1, high.1) == (1, 5))
}

/// The numbers to print, by position and pitch.
///
/// As in printed music, a number says where the hand goes: at its first note and after a rest, where the thumb passes
/// under or a finger over it, and where the hand moves or opens so that the next finger is not the one above the key.
/// What follows from the notes before has none, nor has a move that keeps coming back.
pub fn finger_numbers(
    notes: &[crate::note::Note],
    hand: crate::note::Hand,
    size: crate::hand::Size,
    seconds_per_beat: f64,
    bars: &[crate::note::Bar],
    names: &crate::spelling::Names,
) -> Numbers {
    /// Bars of the usual phrase, for which a reader remembers a move.
    const PHRASE: usize = 4;
    let side = if hand == crate::note::Hand::Left { -1 } else { 1 };
    // What comes after the last bar is not written.
    let is_written = |n: &&crate::note::Note| names.contains_key(&(n.start, n.pitch));
    let notes: Vec<_> = notes.iter().filter(is_written).copied().collect();
    let attacks = crate::hand::attacks(&notes, seconds_per_beat);
    let grips = crate::playing::play(&attacks, hand, size);
    let mut numbers = Numbers::new();
    let mut before: Option<(Position, Vec<(Key, usize)>)> = None;
    let mut moves = std::collections::BTreeMap::new();
    let mut released = 0;
    for ((start, group), grip) in crate::note::group_by_start(&notes).into_iter().zip(grips) {
        let key = |pitch: i32| Key {
            step: side * names[&(start, pitch)].line(),
            pitch: side * pitch,
        };
        let keys: Vec<_> = grip.keys.iter().map(|&(pitch, finger)| (key(pitch), finger)).collect();
        // Time enough to lift the hand and put it down anywhere.
        if start - released >= crate::note::TICKS {
            before = None;
        }
        released = group.iter().map(|n| n.start + n.duration).fold(released, i32::max);
        // Readers go on from where the hand lies, or only from the last key.
        let leads_here = |from: &Position| keys.iter().all(|&(key, finger)| from.finger_for(key) == Some(finger));
        let follows = before
            .as_ref()
            .is_some_and(|(position, last)| leads_here(position) || leads_here(&Position::around(last)));
        let bar = bars.partition_point(|b| b.start <= start);
        let from = before.as_ref().map(|(_, last)| last.clone());
        let last_time = moves.insert((from, keys.clone()), bar);
        let comes_back = last_time.is_some_and(|last| bar - last <= PHRASE);
        if !follows && !comes_back && !is_plain(&keys) {
            numbers.extend(grip.keys.iter().map(|&(pitch, finger)| ((start, pitch), finger)));
        }
        let position = before.map_or_else(|| Position::around(&keys), |(position, _)| position.then(&keys));
        before = Some((position, keys));
    }
    numbers
}

#[cfg(test)]
mod tests {
    use crate::note::Hand::{Left, Right};

    const BEAT: i32 = crate::note::TICKS;

    /// One after another, `apart` from start to start.
    fn line(chords: &[&[i32]], apart: i32) -> Vec<crate::note::Note> {
        let note = |i: usize, pitch: i32| crate::note::Note {
            start: i as i32 * apart,
            duration: apart,
            pitch,
            velocity: 80,
            onset: 0.0,
        };
        let chords = chords.iter().enumerate();
        chords
            .flat_map(|(i, chord)| chord.iter().map(move |p| note(i, *p)))
            .collect()
    }

    /// Position, pitch and finger, in C.
    fn numbers(notes: &[crate::note::Note], hand: crate::note::Hand) -> Vec<(i32, i32, usize)> {
        let bars: Vec<_> = (0..16)
            .map(|i| crate::note::Bar {
                start: 4 * BEAT * i,
                beats: 4,
            })
            .collect();
        let names = crate::spelling::spell(notes, &bars, &[0; 16], &[]);
        let size = crate::hand::Size { span: 20.0 };
        let found = crate::finger_numbers::finger_numbers(notes, hand, size, 0.5, &bars, &names);
        found.into_iter().map(|((start, pitch), f)| (start, pitch, f)).collect()
    }

    #[test]
    fn a_scale_shows_only_where_the_thumb_is_passed() {
        let up = [60, 62, 64, 65, 67, 69, 71, 72];
        let keys: Vec<[i32; 1]> = up.iter().chain(up[..7].iter().rev()).map(|p| [*p]).collect();
        let keys: Vec<&[i32]> = keys.iter().map(|k| &k[..]).collect();
        let eighth = BEAT / 2;
        assert_eq!(
            numbers(&line(&keys, eighth), Right),
            [(0, 60, 1), (3 * eighth, 65, 1), (12 * eighth, 64, 3)]
        );
        assert_eq!(
            numbers(&line(&keys, eighth), Left),
            [(0, 60, 5), (5 * eighth, 69, 3), (10 * eighth, 67, 1)]
        );
    }

    #[test]
    fn neighbours_in_place_have_none_after_the_first() {
        let keys: [&[i32]; 9] = [&[60], &[62], &[64], &[65], &[67], &[65], &[64], &[62], &[60]];
        assert_eq!(numbers(&line(&keys, BEAT), Right), [(0, 60, 1)]);
    }

    #[test]
    fn a_rest_of_a_beat_begins_anew() {
        let keys: [&[i32]; 3] = [&[60], &[62], &[64]];
        let after = |rest: i32| {
            let mut notes = line(&keys, BEAT);
            notes[2].start += rest;
            numbers(&notes, Right).len()
        };
        assert_eq!([after(0), after(BEAT / 2), after(BEAT)], [1, 1, 2]);
    }

    #[test]
    fn chords_that_fall_into_the_hand_have_none() {
        let chords: [&[i32]; 4] = [&[60, 64, 67], &[60, 72], &[62, 65, 69], &[60, 64, 67, 72]];
        assert_eq!(numbers(&line(&chords, 2 * BEAT), Right), []);
    }

    #[test]
    fn a_figure_is_shown_once() {
        let figure: [&[i32]; 8] = [
            &[36],
            &[52, 55, 57],
            &[43],
            &[52, 55, 57],
            &[36],
            &[52, 55, 57],
            &[43],
            &[52, 55, 57],
        ];
        let once = numbers(&line(&figure[..4], BEAT), Left);
        let often = numbers(&line(&[figure, figure, figure].concat(), BEAT), Left);
        // Only the way back to the start of the figure is new.
        let later: Vec<_> = often.iter().filter(|n| n.0 >= 5 * BEAT).collect();
        assert!(!once.is_empty() && later.is_empty(), "{once:?} {often:?}");
    }
}
