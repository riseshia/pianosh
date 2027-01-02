//! The right hand of a composed piano version: the tune, tones under it, and what the band plays between its lines.
//!
//! It is laid over a left hand that is there already, because how full a passage sounds depends on both.

const TICKS: i32 = crate::note::TICKS;
/// Below, a tone under the tune belongs to the left hand.
const LOWEST: i32 = 55;
const UNDER: i32 = 74;
/// Strokes of the band that are no further apart are one figure.
const TOGETHER: i32 = 2 * TICKS;

/// A bar, or two in a fast song, which pass as quickly as one.
struct Block {
    start: i32,
    end: i32,
    /// The share of blocks that are quieter.
    energy: f64,
    section: usize,
}

type Section<'a> = (std::ops::Range<usize>, &'a str);

struct Octaves {
    start: i32,
    end: i32,
    above: bool,
}

/// A tone that may be added, with what it is worth.
struct Offer {
    worth: f64,
    note: crate::note::Note,
}

struct Layout<'a> {
    song: &'a crate::session::Song,
    left: &'a [crate::note::Note],
    /// The shortest note that is worth a tone of its own.
    slot: i32,
    tune: Vec<crate::note::Note>,
    /// Both hands of the original.
    original: crate::arrange::HandPair,
    blocks: Vec<Block>,
    octaves: Vec<Octaves>,
}

fn mean(values: &[f64]) -> f64 {
    crate::sum::sum(values.iter().copied()) / values.len().max(1) as f64
}

/// How loud it is between two positions.
pub(crate) fn level(loudness: &[f64], positions: std::ops::Range<i32>) -> f64 {
    let until = loudness.len().min((positions.end / TICKS) as usize);
    let from = until.min((positions.start / TICKS) as usize);
    mean(&loudness[from..until])
}

/// The bars of each section that was heard, with its name. Unlike in the song, two choruses in a row stay two, because
/// the second may be the louder one.
fn sections<'a, T>(song: &crate::session::Song, lead: &'a crate::lead::Lead<T>, beats: &[f64]) -> Vec<Section<'a>> {
    let named = lead.sections.iter();
    let first = |start: f64| crate::quantize::nearest_bar(start, beats, &song.bars);
    let mut starts: Vec<_> = named
        .filter_map(|(start, _, name)| Some((first(*start)?, name.as_str())))
        .collect();
    // They may be out of order.
    starts.dedup_by(|later, earlier| later.0 <= earlier.0);
    if let Some(opening) = starts.first_mut() {
        opening.0 = 0;
    }
    let stops = starts.iter().skip(1).map(|s| s.0).chain([song.bars.len()]);
    starts
        .iter()
        .zip(stops)
        .map(|(&(first, name), stop)| (first..stop, name))
        .collect()
}

fn blocks(song: &crate::session::Song, sections: &[Section<'_>], loudness: &[f64]) -> Vec<Block> {
    let is_fast = song.seconds_per_beat < crate::compose::FAST;
    let bars = if is_fast { 2 } else { 1 };
    let mut found = vec![];
    for (section, (bars_of, _)) in sections.iter().enumerate() {
        for own in song.bars[bars_of.clone()].chunks(bars) {
            let (start, end) = (own[0].start, crate::restyle::bar_end(own[own.len() - 1]));
            found.push(Block {
                start,
                end,
                energy: level(loudness, start..end),
                section,
            });
        }
    }
    let levels: Vec<f64> = found.iter().map(|b| b.energy).collect();
    for block in &mut found {
        let quieter = levels.iter().filter(|l| **l < block.energy).count();
        block.energy = quieter as f64 / (levels.len() - 1).max(1) as f64;
    }
    found
}

impl Layout<'_> {
    fn is_chord_tone(&self, pitch: i32, at: i32) -> bool {
        self.song.chord(at).is_some_and(|c| c.chord.contains(&(pitch % 12)))
    }

    /// Two hands cannot strike one key, nor one shortly after the other without taking it away.
    fn meets_left(&self, pitch: i32, at: i32) -> bool {
        self.left
            .iter()
            .any(|n| (n.start - at).abs() <= 3 * self.slot && n.pitch == pitch || n.start == at && n.pitch >= pitch - 1)
    }

    /// The choruses after the first ones, as far as they are about as loud as the loudest. The tune goes an octave up
    /// with them, or down where it is too high for that.
    fn octaves_of(&self, is_chorus: &[bool]) -> Vec<Octaves> {
        const HIGHEST: i32 = 91;
        const SOFTER: f64 = 0.12;
        let levels: Vec<f64> = self.blocks.iter().map(|b| b.energy).collect();
        let energy: Vec<f64> = (0..is_chorus.len())
            .map(|s| {
                let own = self.blocks.iter().filter(|b| b.section == s);
                let level = mean(&own.map(|b| b.energy).collect::<Vec<_>>());
                levels.iter().filter(|l| **l < level).count() as f64 / levels.len() as f64
            })
            .collect();
        let choruses = || (0..is_chorus.len()).filter(|s| is_chorus[*s]);
        let Some(first) = choruses().next() else {
            return vec![];
        };
        let loudest = choruses().map(|s| energy[s]).fold(0.0, f64::max);
        let comes_back = first + is_chorus[first..].iter().take_while(|c| **c).count();
        choruses()
            .filter(|s| *s >= comes_back && energy[*s] >= loudest - SOFTER)
            .filter_map(|s| {
                let own = || self.blocks.iter().filter(|b| b.section == s);
                let (start, end) = (own().next()?.start, own().next_back()?.end);
                let notes = self.tune.iter().filter(|n| (start..end).contains(&n.start));
                let mut pitches: Vec<i32> = notes.map(|n| n.pitch).collect();
                pitches.sort_unstable();
                let high = *pitches.get(pitches.len() * 9 / 10)?;
                Some(Octaves {
                    start,
                    end,
                    above: high + 12 <= HIGHEST,
                })
            })
            .collect()
    }

    /// A fill is one line in one register or a held chord. Strokes that hop, turn to and fro or beat one tone were
    /// strummed, and a piano only makes noise of that.
    fn between(&self, fills: &[crate::note::Note]) -> Vec<crate::note::Note> {
        /// A step within this time has to lie under the hand.
        const QUICK: i32 = 3 * TICKS / 2;
        const STEP: i32 = 5;
        let groups = crate::note::group_by_start(fills);
        let next_sung = |at: i32| self.tune.iter().map(|n| n.start).find(|s| *s > at).unwrap_or(i32::MAX);
        let mut notes = vec![];
        for figure in groups.chunk_by(|a, b| b.0 - a.0 <= TOGETHER && next_sung(a.0) > b.0) {
            let tops: Vec<crate::note::Note> = figure.iter().map(|(_, g)| g[g.len() - 1]).collect();
            if tops.len() < 2 {
                continue;
            }
            let steps: Vec<(i32, i32)> = tops
                .windows(2)
                .map(|w| (w[1].pitch - w[0].pitch, w[1].start - w[0].start))
                .collect();
            let moves: Vec<i32> = steps.iter().map(|s| s.0).filter(|s| *s != 0).collect();
            let turns = moves
                .windows(2)
                .filter(|w| w[0] * w[1] < 0 && w[0].abs() > 2 && w[1].abs() > 2);
            let leaps = steps.iter().filter(|(step, time)| step.abs() > STEP && *time <= QUICK);
            let leaps: Vec<i32> = leaps.map(|(step, _)| step.abs()).collect();
            let is_line = !moves.is_empty()
                && turns.count() <= 1
                && 2 * (steps.len() - moves.len()) <= steps.len()
                // One that leads into the tune often leaps once.
                && (leaps.is_empty() || leaps.len() == 1 && leaps[0] <= 12 && tops.len() > 3);
            if is_line {
                notes.extend(&figure[0].1[..figure[0].1.len() - 1]);
                notes.extend(tops);
                continue;
            }
            let chord_from = |at: i32| self.song.harmony.iter().map(|c| c.start).rfind(|s| *s <= at);
            for strokes in figure.chunk_by(|a, b| chord_from(a.0) == chord_from(b.0)) {
                notes.extend(self.held(strokes, next_sung(strokes[0].0)));
            }
        }
        notes.retain(|n| !self.meets_left(n.pitch, n.start));
        notes
    }

    /// The last notes before a line that an instrument takes over from the singer, as far as the original has them.
    fn upbeats(&self, lead: &crate::lead::Lead<impl crate::lead::Loudness>, beats: &[f64]) -> Vec<crate::note::Note> {
        const MOST: usize = 2;
        let line = lead.instrumental.iter();
        let line = line.map(|n| (crate::compose::rounded(n.0, beats, TICKS / 4), n.2));
        let line: std::collections::BTreeMap<i32, i32> = line.collect();
        let mut notes = vec![];
        for w in self.tune.windows(2) {
            let (mut next, Some(heard)) = (w[1].start, line.get(&w[1].start)) else {
                continue;
            };
            let from = (w[0].start + w[0].duration).max(next - TICKS).min(next);
            let before = line.range(from..next).rev().take(MOST);
            for (&start, pitch) in before.take_while(|(_, pitch)| (*pitch - heard).abs() <= 12) {
                notes.push(crate::note::Note {
                    start,
                    duration: next - start,
                    pitch: pitch + w[1].pitch - heard,
                    velocity: 84,
                    onset: 0.0,
                });
                next = start;
            }
        }
        let is_same = |o: &crate::note::Note, n: &crate::note::Note| {
            (o.start - n.start).abs() < TICKS / 4 && (o.pitch - n.pitch) % 12 == 0
        };
        notes.retain(|n| self.original.0.iter().any(|o| is_same(o, n)) && !self.meets_left(n.pitch, n.start));
        notes
    }

    /// Strokes over one chord as a single one, with the tone on top that most of them have there.
    fn held(&self, strokes: &[(i32, Vec<crate::note::Note>)], next_sung: i32) -> Vec<crate::note::Note> {
        const LONGEST: i32 = 4 * TICKS;
        let tops: Vec<i32> = strokes.iter().map(|(_, g)| g[g.len() - 1].pitch).collect();
        let fits = |p: i32| self.is_chord_tone(p, strokes[0].0);
        let count = |p: i32| tops.iter().filter(|top| **top == p).count();
        // A tone beside the chord that the band insists on is part of the song.
        let top = tops.iter().copied().filter(|p| fits(*p) || 2 * count(*p) > tops.len());
        let top = top.max_by_key(|p| (count(*p), -(p - tops[0]).abs())).unwrap_or(tops[0]);
        let has_top = |g: &[crate::note::Note]| g.iter().any(|n| (n.pitch - top) % 12 == 0);
        let start = strokes.iter().find(|(_, g)| has_top(g)).map_or(strokes[0].0, |s| s.0);
        let change = self.song.harmony.iter().map(|c| c.start).find(|s| *s > start);
        let end = next_sung
            .min(change.unwrap_or(i32::MAX))
            .min(start + LONGEST)
            .min(strokes[strokes.len() - 1].0 + TOGETHER);
        let all = strokes.iter().flat_map(|(_, g)| g).map(|n| n.pitch);
        let below = all.filter(|p| fits(*p) && (3..=9).contains(&(top - p))).max();
        let note = |pitch| crate::note::Note {
            start,
            duration: end - start,
            pitch,
            velocity: UNDER,
            onset: 0.0,
        };
        below.into_iter().chain([top]).map(note).collect()
    }

    /// Tones of the chord under each note of the tune that leaves time for them. Strong places come first, and each
    /// tone lies near those before it.
    fn offers(&self) -> Vec<Vec<Offer>> {
        let mut offers: Vec<Vec<Offer>> = self.blocks.iter().map(|_| vec![]).collect();
        let mut before: Vec<i32> = vec![];
        for n in &self.tune {
            let Some(b) = self.blocks.iter().rposition(|b| b.start <= n.start) else {
                continue;
            };
            let at = n.start - self.blocks[b].start;
            let place = [(16, 3.0), (8, 2.6), (4, 2.0), (1, 1.2)];
            let strength = place
                .iter()
                .find(|(slots, _)| at % (slots * self.slot) == 0)
                .map_or(1.2, |p| p.1);
            if n.duration < 2 * self.slot && at % (8 * self.slot) != 0 {
                continue;
            }
            // A note that comes early belongs to the next chord.
            let sounds = n.start + (n.duration / 2).min(TICKS / 2);
            let octave = self.octave(n.start);
            let top = n.pitch + if octave.is_some_and(|o| o.above) { 12 } else { 0 };
            let lefts = self.left.iter().filter(|l| (l.start - n.start).abs() <= self.slot);
            let lowest = lefts.map(|l| l.pitch + 2).max().unwrap_or(0).max(LOWEST);
            let reach = if octave.is_some() { 9 } else { 10 };
            let rubs = |p: i32| {
                let sounds =
                    |m: &&crate::note::Note| m.start < n.start + 4 * self.slot && m.start + m.duration > n.start;
                let semitones = |m: &crate::note::Note| [1, 13].contains(&(m.pitch - p).abs());
                self.tune.iter().filter(sounds).any(semitones)
            };
            let pool: Vec<i32> = (lowest.max(top - reach)..=top - 3)
                .filter(|p| self.is_chord_tone(*p, sounds) && (p - n.pitch).abs() >= 3 && (p - n.pitch) % 12 != 0)
                .filter(|p| !rubs(*p) && !self.meets_left(*p, n.start))
                .collect();
            let written: Vec<i32> = self
                .original
                .0
                .iter()
                .filter(|o| o.start == n.start && !crate::shorten::is_tune(o))
                .map(|o| o.pitch)
                .collect();
            let cost = |p: i32| {
                let way = before.iter().map(|q| (q - p).abs()).min().unwrap_or(0);
                let own = if written.contains(&p) { 1.0 } else { 0.0 };
                0.2 * f64::from(way) + 0.15 * f64::from((top - p - 5).abs()) - own
            };
            let worth = strength
                + if n.duration >= 4 * self.slot { 0.8 } else { 0.0 }
                + if written.is_empty() { 0.0 } else { 0.5 };
            let mut chosen: Vec<i32> = vec![];
            for i in 0..if octave.is_some() { 1 } else { 2 } {
                let free = pool.iter().filter(|p| chosen.iter().all(|c| (c - *p).abs() >= 3));
                let Some(&pitch) = free.min_by(|a, b| cost(**a).total_cmp(&cost(**b))) else {
                    break;
                };
                chosen.push(pitch);
                offers[b].push(Offer {
                    worth: worth - 1.1 * f64::from(i),
                    note: crate::note::Note {
                        pitch,
                        velocity: UNDER,
                        ..*n
                    },
                });
            }
            if !chosen.is_empty() {
                before = chosen;
            }
        }
        offers
    }

    /// How many notes both hands have in each block: partly as many as in the original, and partly as loud as it is.
    fn amounts(&self) -> Vec<usize> {
        const ORIGINAL: f64 = 0.45;
        const LOUDER: f64 = 1.3;
        let counts: Vec<f64> = self
            .blocks
            .iter()
            .map(|b| (count(&self.original.0, b) + count(&self.original.1, b)) as f64)
            .collect();
        let length = f64::from(self.blocks.iter().map(|b| b.end - b.start).sum::<i32>().max(1));
        let usual = crate::sum::sum(counts.iter().copied()) / length;
        let energy = mean(&self.blocks.iter().map(|b| b.energy).collect::<Vec<_>>());
        let wanted = self.blocks.iter().zip(counts).map(|(b, own)| {
            let even = usual * f64::from(b.end - b.start) * (1.0 + LOUDER * (b.energy - energy));
            (ORIGINAL * own + (1.0 - ORIGINAL) * even).round().max(0.0) as usize
        });
        wanted.collect()
    }
}

fn count(notes: &[crate::note::Note], block: &Block) -> usize {
    notes
        .iter()
        .filter(|n| (block.start..block.end).contains(&n.start))
        .count()
}

impl<'a> Layout<'a> {
    fn new(
        song: &'a crate::session::Song,
        lead: &crate::lead::Lead<impl crate::lead::Loudness>,
        beats: &[f64],
        left: &'a [crate::note::Note],
    ) -> Self {
        let loudness: Vec<f64> = lead.loudness.iter().map(|l| (*l).into()).collect();
        let sections = sections(song, lead, beats);
        let is_tune = |n: &&crate::note::Note| n.start < closing(left) && crate::shorten::is_tune(n);
        let is_fast = song.seconds_per_beat < crate::compose::FAST;
        let mut layout = Self {
            song,
            left,
            slot: if is_fast { TICKS / 2 } else { TICKS / 4 },
            tune: song.notes.iter().filter(is_tune).copied().collect(),
            original: crate::restyle::full_hands(&song.notes, song.tune.as_ref()),
            blocks: blocks(song, &sections, &loudness),
            octaves: vec![],
        };
        let is_chorus: Vec<bool> = sections.iter().map(|s| s.1 == "chorus").collect();
        layout.octaves = layout.octaves_of(&is_chorus);
        layout
    }

    fn octave(&self, at: i32) -> Option<&Octaves> {
        self.octaves.iter().find(|o| (o.start..o.end).contains(&at))
    }

    fn doubled(&self) -> Vec<crate::note::Note> {
        let long = self.tune.iter().filter(|n| n.duration >= 2 * self.slot);
        let doubled = long.filter_map(|n| {
            let octave = self.octave(n.start)?;
            Some(crate::note::Note {
                pitch: n.pitch + if octave.above { 12 } else { -12 },
                // The tune has a strength of its own, by which the easier versions keep it.
                velocity: n.velocity - 6,
                ..*n
            })
        });
        doubled.filter(|n| !self.meets_left(n.pitch, n.start)).collect()
    }
}

/// The last chord is broader than a rule would make it, and the original has it from the recording.
fn closing(left: &[crate::note::Note]) -> i32 {
    left.iter().map(|n| n.start).max().unwrap_or(i32::MAX)
}

/// Goes with this left hand, in place of the right hand that the song has. None if the song has no beats.
pub fn hand(
    song: &crate::session::Song,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    left: &[crate::note::Note],
) -> Option<Vec<crate::note::Note>> {
    let beats = crate::lead::edges(&lead.beats)?;
    let layout = Layout::new(song, lead, &beats, left);
    let fills = crate::compose::fills(lead, &beats, &layout.tune);
    let spans = crate::compose::spans(lead, &beats);
    let fills = crate::compose::as_heard_best(&fills, &song.bars, &layout.tune, &spans);
    let mut between = layout.between(&fills);
    let mut added = [between.clone(), layout.doubled()].concat();
    let struck = [left, &layout.tune, &added].concat();
    let upbeats = layout.upbeats(lead, &beats);
    added.extend(&upbeats);
    between.extend(upbeats);
    for ((block, mut offers), amount) in layout.blocks.iter().zip(layout.offers()).zip(layout.amounts()) {
        offers.sort_by(|a, b| b.worth.total_cmp(&a.worth));
        offers.truncate(amount.saturating_sub(count(&struck, block)));
        added.extend(offers.into_iter().map(|o| o.note));
    }
    crate::note::rest(&mut added, &song.stops);
    added.sort_by_key(|n| n.start);
    let line: Vec<_> = song
        .notes
        .iter()
        .filter(|n| crate::shorten::is_tune(n))
        .copied()
        .collect();
    crate::compose::balance(&mut added, lead, &song.bars, &line, &between, closing(left));
    let ending = layout.original.0.iter().filter(|n| n.start >= closing(left));
    let mut notes: Vec<_> = layout.tune.iter().chain(&added).chain(ending).copied().collect();
    notes.sort_by_key(|n| (n.start, n.pitch));
    Some(notes)
}

#[cfg(test)]
mod tests {
    /// Bars of four beats of a second over a chord of C, with this loudness for each section of four bars.
    fn lead(vocal: &[(f64, f64, i32)], sections: &[(&str, f64)]) -> crate::lead::Lead {
        let end = 16 * sections.len();
        crate::lead::Lead {
            vocal: vocal.to_vec(),
            instrumental: vec![],
            chords: vec![crate::lead::ChordSpan {
                start: 0.0,
                end: end as f64,
                tones: vec![0, 4, 7],
                bass: 0,
            }],
            beats: (0..end).map(|b| b as f64).collect(),
            downbeats: (0..end).step_by(4).map(|b| b as f64).collect(),
            sections: sections
                .iter()
                .enumerate()
                .map(|(i, s)| (16.0 * i as f64, 16.0 * (i + 1) as f64, s.0.to_string()))
                .collect(),
            bass_onsets: vec![],
            loudness: sections.iter().flat_map(|s| [s.1; 16]).collect(),
            voice: vec![],
            backing: vec![],
            stops: vec![],
            band: crate::lead::Band::default(),
            fills: vec![],
        }
    }

    fn note(start: i32, duration: i32, pitch: i32) -> crate::note::Note {
        crate::note::Note {
            start,
            duration,
            pitch,
            velocity: 64,
            onset: 0.0,
        }
    }

    fn every_bar(pitch: i32, bars: i32) -> Vec<crate::note::Note> {
        (0..bars).map(|bar| note(96 * bar, 96, pitch)).collect()
    }

    /// One long note in each beat.
    fn beats(pitch: i32, count: i32) -> Vec<(f64, f64, i32)> {
        (0..count).map(|b| (f64::from(b), f64::from(b + 1), pitch)).collect()
    }

    /// A song with the hands of the band.
    fn heard(lead: &crate::lead::Lead) -> crate::session::Song {
        let mut song = crate::build::from_lead("", lead, true).unwrap();
        song.notes = song.heard.take().unwrap_or(song.notes);
        song.left = None;
        song
    }

    fn with<R>(
        lead: &crate::lead::Lead,
        left: &[crate::note::Note],
        look: impl Fn(&crate::right::Layout<'_>) -> R,
    ) -> R {
        let song = heard(lead);
        let beats = crate::lead::edges(&lead.beats).unwrap();
        look(&crate::right::Layout::new(&song, lead, &beats, left))
    }

    fn played(lead: &crate::lead::Lead, left: &[crate::note::Note]) -> Vec<crate::note::Note> {
        let song = heard(lead);
        crate::right::hand(&song, lead, left).unwrap()
    }

    fn struck(notes: &[crate::note::Note], start: i32) -> Vec<i32> {
        notes.iter().filter(|n| n.start == start).map(|n| n.pitch).collect()
    }

    #[test]
    fn a_chorus_that_comes_back_loud_has_the_tune_in_octaves() {
        let sections = [
            ("verse", 0.1),
            ("chorus", 0.5),
            ("verse", 0.1),
            ("chorus", 0.6),
            ("outro", 0.1),
        ];
        for (pitch, octave) in [(72, 84), (84, 72)] {
            let notes = played(&lead(&beats(pitch, 80), &sections), &every_bar(36, 20));
            let has_octave = |bar: i32| struck(&notes, 96 * bar).contains(&octave);
            assert!(
                !has_octave(1) && !has_octave(5) && !has_octave(9) && has_octave(13),
                "{pitch}"
            );
        }
        let quiet = [("chorus", 0.6), ("verse", 0.5), ("chorus", 0.1), ("outro", 0.1)];
        let notes = played(&lead(&beats(72, 64), &quiet), &every_bar(36, 16));
        assert!(notes.iter().all(|n| n.pitch <= 72));
    }

    #[test]
    fn strong_places_get_tones_before_weak_ones() {
        let lead = lead(&beats(72, 16), &[("verse", 0.1)]);
        let worth: Vec<f64> = with(&lead, &every_bar(36, 4), |layout| {
            let offers = layout.offers();
            let first = |beat: i32| offers[0].iter().find(|o| o.note.start == 24 * beat).unwrap().worth;
            (0..4).map(first).collect()
        });
        assert!(
            worth[0] > worth[2] && worth[2] > worth[1] && worth[2] > worth[3],
            "{worth:?}"
        );
    }

    #[test]
    fn a_short_note_of_the_tune_has_tones_only_in_a_strong_place() {
        let run: Vec<_> = (0..64)
            .map(|i| (f64::from(i) / 4.0, f64::from(i + 1) / 4.0, 72))
            .collect();
        let starts: Vec<i32> = with(&lead(&run, &[("verse", 0.1)]), &every_bar(36, 4), |layout| {
            layout.offers()[0].iter().map(|o| o.note.start).collect()
        });
        assert!(
            starts.iter().all(|s| [0, 48].contains(s)) && !starts.is_empty(),
            "{starts:?}"
        );
    }

    #[test]
    fn a_tone_under_the_tune_lies_near_the_one_before() {
        let mut lead = lead(&beats(76, 16), &[("verse", 0.1)]);
        lead.chords[0].end = 2.0;
        lead.chords.push(crate::lead::ChordSpan {
            start: 2.0,
            end: 16.0,
            tones: vec![9, 0, 4],
            bass: 9,
        });
        with(&lead, &every_bar(36, 4), |layout| {
            let offers = layout.offers();
            let tones = |beat: i32| -> Vec<i32> {
                let own = offers[0].iter().filter(|o| o.note.start == 24 * beat);
                own.map(|o| o.note.pitch).collect()
            };
            let before = tones(1);
            let near = |p: &i32| before.iter().any(|q| (p - q).abs() <= 2);
            assert!(tones(2).iter().all(near), "{before:?} {:?}", tones(2));
        });
    }

    #[test]
    fn added_tones_are_as_far_below_the_tune_as_the_band_below_the_singer() {
        let softest = |backing: f64| {
            let mut lead = lead(&beats(72, 16), &[("verse", 0.1)]);
            (lead.voice, lead.backing) = (vec![0.1; 16], vec![backing; 16]);
            let notes = played(&lead, &every_bar(36, 4));
            let added = notes.iter().filter(|n| n.start < 288 && n.pitch != 72);
            added.map(|n| n.velocity).min().unwrap()
        };
        assert!(softest(0.03) < softest(0.1) && softest(0.1) < 74);
    }

    #[test]
    fn a_louder_bar_has_more_notes() {
        let lead = lead(&beats(72, 32), &[("verse", 0.1), ("chorus", 0.5)]);
        let amounts = with(&lead, &every_bar(36, 8), |layout| layout.amounts());
        assert!(amounts[5] > amounts[1], "{amounts:?}");
    }

    #[test]
    fn the_hands_do_not_meet() {
        let lead = lead(&beats(76, 16), &[("verse", 0.1)]);
        for low in [64, 67] {
            let left = every_bar(low, 4);
            let song = heard(&lead);
            let right = crate::right::hand(&song, &lead, &left).unwrap();
            assert!(struck(&right, 96).iter().all(|p| *p > low + 1));
            assert_eq!(
                format!("{:?}", crate::playability::find_issues(&right, &left, 1.0 / 24.0)),
                "[]"
            );
        }
    }

    #[test]
    fn the_octave_below_the_tune_leaves_the_keys_of_the_left_hand() {
        let sections = [("chorus", 0.5), ("verse", 0.1), ("chorus", 0.6), ("outro", 0.1)];
        let lead = lead(&beats(84, 64), &sections);
        let has_octave = |low: i32| struck(&played(&lead, &every_bar(low, 16)), 96 * 9).contains(&72);
        assert!(has_octave(36) && !has_octave(72));
    }

    #[test]
    fn a_fill_is_one_line_or_a_held_chord() {
        let lead = lead(&[(12.0, 13.0, 72)], &[("verse", 0.1)]);
        let fill = |tops: [i32; 4]| {
            let strokes = (0..4).zip(tops);
            let notes: Vec<_> = strokes
                .flat_map(|(i, top)| [note(12 * i, 12, top - 4), note(12 * i, 12, top)])
                .collect();
            with(&lead, &every_bar(36, 4), |layout| layout.between(&notes))
        };
        let line = fill([72, 74, 76, 79]);
        assert_eq!(
            line.iter().map(|n| (n.start, n.pitch)).collect::<Vec<_>>(),
            [(0, 68), (0, 72), (12, 74), (24, 76), (36, 79)]
        );
        let chord = fill([76, 84, 76, 84]);
        assert!(chord.iter().all(|n| n.start == 0 && n.duration > 48), "{chord:?}");
        assert_eq!(chord.iter().map(|n| n.pitch).collect::<Vec<_>>(), [72, 76]);
    }

    fn held(strokes: &[(i32, [i32; 2])], chords: &[(f64, f64, [i32; 3])]) -> Vec<(i32, i32)> {
        let mut lead = lead(&[(12.0, 13.0, 72)], &[("verse", 0.1)]);
        let spans = chords.iter().map(|&(start, end, tones)| crate::lead::ChordSpan {
            start,
            end,
            tones: tones.to_vec(),
            bass: tones[0],
        });
        lead.chords = spans.collect();
        let notes: Vec<_> = strokes.iter().flat_map(|(at, g)| g.map(|p| note(*at, 12, p))).collect();
        with(&lead, &every_bar(36, 4), |layout| {
            layout.between(&notes).iter().map(|n| (n.start, n.pitch)).collect()
        })
    }

    #[test]
    fn an_instrument_keeps_the_upbeat_to_its_line() {
        let upbeat = |pitch: i32| {
            let mut lead = lead(&[(0.0, 2.9, 72)], &[("verse", 0.1)]);
            lead.instrumental = vec![(3.0, 3.5, pitch), (3.5, 4.0, 76), (4.0, 6.0, 79)];
            let mut song = heard(&lead);
            song.notes.extend([note(72, 12, pitch), note(84, 12, 76)]);
            let beats = crate::lead::edges(&lead.beats).unwrap();
            let layout = crate::right::Layout::new(&song, &lead, &beats, &[]);
            let notes = layout.upbeats(&lead, &beats);
            notes.iter().map(|n| (n.start, n.duration, n.pitch)).collect::<Vec<_>>()
        };
        assert_eq!(upbeat(74), [(84, 12, 76), (72, 12, 74)]);
        assert_eq!(upbeat(60), [(84, 12, 76)]);
    }

    #[test]
    fn a_fill_may_leap_once_on_its_way_into_the_tune() {
        let run = [(0, [65, 69]), (12, [74, 78]), (24, [71, 74]), (36, [69, 73])];
        let found = held(&run, &[(0.0, 16.0, [0, 4, 7])]);
        assert_eq!(found, [(0, 65), (0, 69), (12, 78), (24, 74), (36, 73)]);
    }

    #[test]
    fn a_held_chord_is_struck_again_where_the_chord_changes() {
        let strokes = [0, 12, 24, 36].map(|at| (at, [72, 76])).to_vec();
        let later = [96, 108].map(|at| (at, [69, 77]));
        let strokes = [strokes, vec![(48, [72, 76]), (72, [72, 76])], later.to_vec()].concat();
        let found = held(&strokes, &[(0.0, 4.0, [0, 4, 7]), (4.0, 16.0, [5, 9, 0])]);
        assert_eq!(found, [(0, 72), (0, 76), (96, 69), (96, 77)]);
    }

    #[test]
    fn a_tone_beside_the_chord_that_the_band_insists_on_stays_on_top() {
        let strokes = [(0, [72, 76]), (12, [76, 81]), (24, [76, 81]), (36, [76, 81])];
        assert_eq!(held(&strokes, &[(0.0, 16.0, [0, 4, 7])]), [(12, 76), (12, 81)]);
    }

    #[test]
    fn nothing_is_struck_while_the_band_is_silent() {
        let mut lead = lead(&beats(72, 16), &[("verse", 0.1)]);
        lead.vocal.retain(|n| n.0 != 5.0 && n.0 != 6.0);
        lead.stops = vec![(5.0, 7.0)];
        let notes = played(&lead, &every_bar(36, 4));
        assert!(notes.iter().all(|n| !(120..168).contains(&n.start)));
    }

    #[test]
    fn the_last_chord_is_that_of_the_original() {
        let lead = lead(&beats(72, 16), &[("verse", 0.1)]);
        let song = heard(&lead);
        let (mut original, _) = crate::restyle::full_hands(&song.notes, song.tune.as_ref());
        original.sort_by_key(|n| n.pitch);
        let notes = played(&lead, &every_bar(36, 4));
        assert_eq!(struck(&notes, 288), struck(&original, 288));
    }
}
