//! The left hand of a composed piano version, planned phrase by phrase before any upper tone is chosen.
//!
//! Each phrase says a rhythm of two bars that the band has, over a line of low notes. It has one high point, and
//! breathes at its end. Only then are the tones above the low notes found.

/// Everything here is counted in eighths.
const EIGHTH: i32 = crate::note::TICKS / 2;

struct Phrase {
    bars: std::ops::Range<usize>,
    /// The first section with the same tune.
    tune: usize,
    /// 0 is soft and 2 loud.
    energy: usize,
    /// The one bar with the fullest chords.
    peak: usize,
    /// Whether the next one is louder, so that there is no time to breathe.
    leads_on: bool,
    answer: std::ops::Range<i32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Low,
    Upper,
    Answer,
}

struct Stroke {
    at: i32,
    next: i32,
    role: Role,
    low: i32,
    /// How many tones it has if they fit.
    tones: usize,
    /// Where its tones should be.
    around: f64,
}

impl Stroke {
    fn length(&self) -> i32 {
        self.next - self.at
    }
}

struct Planner<'a> {
    song: &'a crate::session::Song,
    end: i32,
    /// Eighths in most bars.
    meter: usize,
    is_fast: bool,
    tune: Vec<crate::note::Note>,
    /// How loud the recording is in each bar.
    loudness: Vec<f64>,
    /// How strongly the band plays in each eighth.
    band: Vec<f64>,
    /// How high it plays there, where the left hand could be.
    heights: Vec<Option<f64>>,
    right: &'a [crate::note::Note],
}

/// The cheapest way through the choices, one of each, as far as ten ways at a time can tell. Of the ways that lead to
/// the same state, only the cheapest goes on.
fn cheapest<T: Clone, S: PartialEq>(
    choices: &[Vec<T>],
    cost: impl Fn(&[&T], &T) -> f64,
    state: impl Fn(&[&T], &T) -> S,
) -> Vec<T> {
    const WAYS: usize = 10;
    let mut ways: Vec<(f64, Vec<&T>)> = vec![(0.0, vec![])];
    for own in choices {
        let mut longer = vec![];
        for (so_far, way) in &ways {
            longer.extend(own.iter().map(|c| (so_far + cost(way, c), way, c)));
        }
        longer.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut states, mut kept) = (vec![], vec![]);
        for (cost, way, c) in longer {
            let state = state(way, c);
            if kept.len() < WAYS && !states.contains(&state) {
                kept.push((cost, [&way[..], &[c]].concat()));
                states.push(state);
            }
        }
        ways = kept;
    }
    ways.swap_remove(0).1.into_iter().cloned().collect()
}

fn mean(values: impl Iterator<Item = f64> + Clone) -> f64 {
    crate::sum::sum(values.clone()) / values.count().max(1) as f64
}

/// Where the tones over a low note lie best.
fn above(low: i32) -> f64 {
    f64::from(low + if low < 40 { 19 } else { 15 })
}

fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let around = |v: &[f64]| -> Vec<f64> { v.iter().map(|x| x - mean(v.iter().copied())).collect() };
    let product = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let (a, b) = (around(a), around(b));
    product(&a, &b) / (product(&a, &a) * product(&b, &b)).sqrt().max(1e-9)
}

impl<'a> Planner<'a> {
    fn new(
        song: &'a crate::session::Song,
        lead: &crate::lead::Lead<impl crate::lead::Loudness>,
        right: &'a [crate::note::Note],
    ) -> Option<Self> {
        /// The bass carries the rhythm more than the many notes of the others.
        const OTHERS: f64 = 0.42;
        const NEAR: std::ops::Range<i32> = 40..80;
        let beats = crate::lead::edges(&lead.beats)?;
        let end = crate::restyle::bar_end(*song.bars.last()?) / EIGHTH;
        let mut band = vec![0.0; end as usize];
        let mut heights = vec![vec![]; end as usize];
        let bass = lead.band.bass.iter().map(|n| (n, 1.0));
        for (n, share) in bass.chain(lead.band.others.iter().map(|n| (n, OTHERS))) {
            // A note that comes a little early belongs to the eighth after it.
            let at = (crate::quantize::ticks(n.onset, &beats) / f64::from(EIGHTH) + 0.25).floor();
            if (0.0..f64::from(end)).contains(&at) {
                band[at as usize] += share * f64::from(n.velocity) / 100.0;
                heights[at as usize].extend(NEAR.contains(&n.pitch).then_some(f64::from(n.pitch)));
            }
        }
        let loudness: Vec<f64> = lead.loudness.iter().map(|l| (*l).into()).collect();
        let in_bar = |b: &crate::note::Bar| crate::right::level(&loudness, b.start..crate::restyle::bar_end(*b));
        let height = |h: &Vec<f64>| (!h.is_empty()).then(|| mean(h.iter().copied()));
        Some(Self {
            song,
            end,
            meter: crate::quantize::median(song.bars.iter().map(|b| f64::from(b.beats)).collect()) as usize * 2,
            is_fast: song.seconds_per_beat < crate::compose::FAST,
            tune: song
                .notes
                .iter()
                .filter(|n| crate::shorten::is_tune(n))
                .copied()
                .collect(),
            loudness: song.bars.iter().map(in_bar).collect(),
            band,
            heights: heights.iter().map(height).collect(),
            right,
        })
    }

    fn bar(&self, bar: usize) -> std::ops::Range<i32> {
        self.song.bars[bar].start / EIGHTH..crate::restyle::bar_end(self.song.bars[bar]) / EIGHTH
    }

    fn is_new(&self, at: i32) -> bool {
        self.song.harmony.iter().any(|c| c.start == at * EIGHTH)
    }

    /// The keys that the right hand strikes or holds between two places.
    fn over(&self, from: i32, to: i32) -> Vec<i32> {
        let sounds = |n: &&crate::note::Note| n.start < to * EIGHTH && n.start + n.duration > from * EIGHTH;
        self.right.iter().filter(sounds).map(|n| n.pitch).collect()
    }

    /// The highest key that is free below the right hand.
    fn roof(&self, at: i32) -> i32 {
        self.over(at, at + 1).into_iter().min().unwrap_or(72) - 1
    }

    /// Eight bars each, or what is left of a section.
    fn phrases(&self) -> Vec<Phrase> {
        /// Shares of the song that are loud and soft at most.
        const LOUD: f64 = 0.45;
        const SOFT: f64 = 0.3;
        let sections = &self.song.sections;
        let same = crate::phrases::same_phrases(sections, &self.song.bars, &self.tune);
        let level = |s: &crate::phrases::Section| mean(self.loudness[s.first..s.stop].iter().copied());
        let energy = |own: &crate::phrases::Section| {
            let share = |has: fn(&f64, &f64) -> bool| {
                let all = sections.iter().filter(|s| has(&level(s), &level(own)));
                all.map(|s| s.stop - s.first).sum::<usize>() as f64 / self.song.bars.len() as f64
            };
            let is_soft = share(f64::le) <= SOFT;
            if share(f64::ge) <= LOUD {
                2
            } else {
                usize::from(!is_soft)
            }
        };
        let energies: Vec<usize> = sections.iter().map(energy).collect();
        let mut phrases = vec![];
        for (i, section) in sections.iter().enumerate() {
            let mut first = section.first;
            while first < section.stop {
                let left = section.stop - first;
                let bars = first..first + if (9..12).contains(&left) { left / 2 } else { left.min(8) };
                first = bars.end;
                let is_last = first == section.stop;
                phrases.push(Phrase {
                    tune: same[i][0],
                    energy: energies[i],
                    peak: self.peak(&bars),
                    leads_on: is_last && energies.get(i + 1).is_some_and(|e| *e > energies[i]),
                    answer: self.rest(&bars),
                    bars,
                });
            }
        }
        phrases
    }

    /// The loudest bar, but a phrase grows towards it, and it cannot be where the phrase begins or breathes.
    fn peak(&self, bars: &std::ops::Range<usize>) -> usize {
        let inner = bars.start + usize::from(bars.len() > 1)..bars.end - usize::from(bars.len() > 3);
        let grown = |b: usize| self.loudness[b] * (1.0 + 0.1 * (b - bars.start) as f64 / bars.len() as f64);
        let peak = inner.rev().max_by(|a, b| grown(*a).total_cmp(&grown(*b)));
        peak.unwrap_or(bars.start)
    }

    /// The longest rest of the tune before the last bar, where the left hand can answer, or nothing.
    fn rest(&self, bars: &std::ops::Range<usize>) -> std::ops::Range<i32> {
        let (from, last) = (self.bar(bars.start).start, self.bar(bars.end - 1));
        let to = if bars.len() > 3 { last.start } else { last.end };
        let sung = self.tune.iter().map(|n| (n.start + EIGHTH / 2) / EIGHTH);
        let ends = [from]
            .into_iter()
            .chain(sung.filter(|t| from < *t && *t < to))
            .chain([to]);
        let ends: Vec<i32> = ends.collect();
        let rest = ends.windows(2).rev().max_by_key(|w| w[1] - w[0]);
        let rest = rest.map_or(from..from, |w| w[0] + 1..w[1]);
        let most = if self.is_fast { 6 } else { 4 };
        rest.start..if rest.len() < 3 {
            rest.start
        } else {
            rest.end.min(rest.start + most)
        }
    }

    /// The strongest strokes in the two bars of the band that are most like the others over the same tune, and how high
    /// the band is at each place.
    fn idea(&self, phrases: &[Phrase], tune: usize, strokes: usize) -> (Vec<usize>, Vec<Option<f64>>) {
        let between = if self.is_fast { 0.72 } else { 0.9 };
        let own = phrases.iter().filter(|p| p.tune == tune);
        let pairs = own.flat_map(|p| p.bars.clone().step_by(2).filter(|b| b + 1 < p.bars.end));
        let pairs = pairs.map(|b| self.bar(b).start as usize..self.bar(b + 1).end as usize);
        let pairs: Vec<_> = pairs.filter(|p| p.len() == 2 * self.meter).collect();
        let scaled = |values: &[f64]| -> Vec<f64> {
            let most = values.iter().copied().fold(1e-9, f64::max);
            values.iter().map(|v| v / most).collect()
        };
        let heard: Vec<Vec<f64>> = pairs.iter().map(|p| scaled(&self.band[p.clone()])).collect();
        let all: Vec<f64> = (0..2 * self.meter).map(|i| heard.iter().map(|h| h[i]).sum()).collect();
        let all = scaled(&all);
        let likeness = |own: &Vec<f64>| correlation(own, &all);
        let typical = heard.iter().rev().max_by(|a, b| likeness(a).total_cmp(&likeness(b)));
        let strength = |i: usize| {
            let strength = all[i] + 0.6 * typical.map_or(0.0, |t| t[i]);
            if i % 2 == 0 { strength } else { strength * between }
        };
        let strongest = |first: usize| -> Vec<usize> {
            let mut places: Vec<usize> = (first + 1..first + self.meter).collect();
            places.sort_by(|a, b| strength(*b).total_cmp(&strength(*a)));
            places.truncate(strokes - 1);
            places.push(first);
            places
        };
        let (first, mut second) = (strongest(0), strongest(self.meter));
        let again: Vec<usize> = first.iter().map(|i| i + self.meter).collect();
        // Nearly the same is meant to be the same.
        if second.iter().filter(|i| !again.contains(i)).count() < 2 {
            second = again;
        }
        let heights = |i: usize| pairs.iter().filter_map(move |p| self.heights[p.start + i]);
        let height = |i: usize| heights(i).next().map(|_| mean(heights(i)));
        ([first, second].concat(), (0..2 * self.meter).map(height).collect())
    }

    /// The bass of each chord, in the octave in which the notes make a line. It is found phrase by phrase, so that the
    /// next one cannot draw a close upwards.
    fn lows(&self, phrases: &[Phrase]) -> std::collections::BTreeMap<i32, i32> {
        const REGISTER: std::ops::Range<i32> = 29..51;
        let mut lows = std::collections::BTreeMap::new();
        for phrase in phrases {
            let (from, to) = (self.bar(phrase.bars.start).start, self.bar(phrase.bars.end - 1).end);
            let mut on: Vec<i32> = (from..to).filter(|t| *t == from || self.is_new(*t)).collect();
            on.dedup_by(|later, earlier| *later - *earlier < 2);
            let choices = on.iter().map(|&at| {
                let bass = self.song.chord(at * EIGHTH).map_or(0, |c| c.bass);
                let all = REGISTER.filter(|p| p % 12 == bass);
                let (free, other): (Vec<i32>, _) = all.partition(|p| *p < self.roof(at) - 2);
                if free.is_empty() { other } else { free }
            });
            let before = lows.last_key_value().map(|l| *l.1);
            let cost = |way: &[&i32], own: &i32| {
                let off = f64::from((own - [43, 41, 38][phrase.energy]).abs());
                let Some(last) = way.last() else {
                    return 0.25 * off + 0.3 * before.map_or(0.0, |b: i32| f64::from((own - b).abs()));
                };
                let leap = match (own - *last).abs() {
                    ..=2 => 0.0,
                    3..=5 => 0.4,
                    6..=7 => 1.0,
                    far => 3.0 + 0.5 * f64::from(far),
                };
                // Down to a close, and up into a louder phrase.
                let is_wrong = if phrase.leads_on { own < *last } else { own > *last };
                0.15 * off
                    + leap
                    + if is_wrong && way.len() + 2 >= on.len() {
                        0.8
                    } else {
                        0.0
                    }
            };
            let line = cheapest(&choices.collect::<Vec<_>>(), cost, |_, own| *own);
            lows.extend(on.iter().copied().zip(line));
        }
        lows
    }

    /// Whether the tune strikes nothing new for half of the bar.
    fn is_open(&self, bar: usize) -> bool {
        let around = self.bar(bar);
        let sung = |t: &i32| self.tune.iter().any(|n| (n.start + EIGHTH / 2) / EIGHTH == *t);
        let ends = [around.start - 1]
            .into_iter()
            .chain(around.clone().filter(sung))
            .chain([around.end]);
        let ends: Vec<i32> = ends.collect();
        ends.windows(2).any(|w| 2 * (w[1] - w[0] - 1) >= around.len() as i32)
    }

    /// Also how loud each bar is, but not for those that breathe, which may have little.
    fn strokes(&self, phrases: &[Phrase], usual: f64) -> (Vec<Stroke>, Vec<Option<usize>>) {
        let lows = self.lows(phrases);
        let mut strokes = std::collections::BTreeMap::<i32, (Role, usize, Option<f64>)>::new();
        let mut energies = vec![None; self.song.bars.len()];
        for phrase in phrases {
            let count = (usual + [-1.2, 0.0, 0.6][phrase.energy]).round().clamp(3.0, 6.0);
            let (idea, heights) = self.idea(phrases, phrase.tune, count as usize);
            for bar in phrase.bars.clone() {
                let around = self.bar(bar);
                let half = (bar - phrase.bars.start) % 2 * self.meter;
                let closes = bar + 1 == phrase.bars.end && phrase.bars.len() > 2 && !phrase.leads_on;
                let breathes = closes && phrase.energy < 2 && self.is_open(bar);
                if !breathes {
                    energies[bar] = Some(phrase.energy);
                }
                let mut places: Vec<i32> = (0..self.meter as i32)
                    .filter(|i| idea.contains(&(*i as usize + half)))
                    .collect();
                if breathes {
                    places.retain(|i| *i != 1);
                    places.truncate(2);
                } else if closes {
                    places.retain(|i| *i < around.len() as i32 - 2);
                }
                let fullest = match phrase.peak.abs_diff(bar) {
                    0 => 3,
                    1..=2 if phrase.energy > 0 => 2,
                    _ => 1,
                };
                let height = |at: i32| heights.get((at - around.start) as usize + half).copied().flatten();
                let begins: std::collections::BTreeSet<i32> =
                    lows.range(around.clone()).map(|l| *l.0).chain([around.start]).collect();
                let all = places
                    .into_iter()
                    .map(|i| around.start + i)
                    .filter(|t| around.contains(t));
                let all: std::collections::BTreeSet<i32> = all.chain(begins.iter().copied()).collect();
                for &at in &all {
                    if !begins.contains(&at) {
                        let most = if (at - around.start) % 2 == 0 { 3 } else { 2 };
                        let tones = fullest.min(most).max(1 + usize::from(breathes));
                        strokes.insert(at, (Role::Upper, tones, height(at)));
                        continue;
                    }
                    strokes.insert(at, (Role::Low, fullest.max(2) - 1, None));
                    let next = *all.range(at + 1..).next().unwrap_or(&around.end);
                    // A low note alone for two beats leaves a hole, and so does a quick chord without its tones.
                    let is_bare = next == around.end || begins.contains(&next);
                    if next - at >= 4 || next - at >= 2 && is_bare {
                        let after = at
                            + if next - at >= 4 || self.is_fast && next - at > 2 {
                                2
                            } else {
                                1
                            };
                        let is_full = phrase.energy > 0 || self.is_fast || breathes || begins.len() > 1;
                        let tones = if is_full { 2 } else { 1 };
                        strokes.insert(after, (Role::Upper, tones, height(after)));
                    }
                }
            }
            for at in phrase.answer.clone().step_by(if self.is_fast { 2 } else { 1 }) {
                if strokes.get(&at).is_none_or(|s| s.0 != Role::Low) {
                    strokes.insert(at, (Role::Answer, 1, None));
                }
            }
        }
        let heights = strokes.values().filter_map(|s| s.2);
        let middle = mean(heights.clone());
        let spread = mean(heights.map(|h| (h - middle).powi(2))).sqrt().max(1e-6);
        let ends: Vec<i32> = strokes.keys().skip(1).copied().chain([self.end]).collect();
        let mut found = vec![];
        for ((at, (role, tones, height)), next) in strokes.into_iter().zip(ends) {
            let Some((_, &low)) = lows.range(..=at).next_back() else {
                continue;
            };
            let around = match height {
                // The movement of the band, in the register of the left hand.
                Some(height) => 54.0 + 5.0 * ((height - middle) / spread).clamp(-1.5, 1.5),
                None => above(low),
            };
            found.push(Stroke {
                at,
                next,
                role,
                low,
                tones,
                around,
            });
        }
        (found, energies)
    }

    /// Gives more to bars that suddenly have far less than those around them that are as loud. Says whether there were
    /// any.
    fn level(&self, strokes: &mut Vec<Stroke>, keys: &[Vec<i32>], energies: &[Option<usize>]) -> bool {
        const LEAST: f64 = 2.0 / 3.0;
        let mut struck = vec![0; energies.len()];
        for (stroke, grip) in strokes.iter().zip(keys) {
            let bar = self.song.bars.partition_point(|b| b.start <= stroke.at * EIGHTH);
            struck[bar - 1] += grip.len();
        }
        let mut is_changed = false;
        for (bar, energy) in energies.iter().enumerate().filter(|e| e.1.is_some()) {
            let around = bar.saturating_sub(2)..(bar + 3).min(energies.len());
            let around = around.filter(|b| *b != bar && energies[*b] == *energy);
            let around: Vec<f64> = around.map(|b| struck[b] as f64).collect();
            if around.len() < 2 {
                continue;
            }
            let least = (LEAST * crate::quantize::median(around)).ceil() as usize;
            let missing = least.saturating_sub(struck[bar]);
            if missing == 0 {
                continue;
            }
            let (from, to) = (self.bar(bar).start, self.bar(bar).end);
            let own = |s: &Stroke| (from..to).contains(&s.at);
            let mut fuller: Vec<&mut Stroke> = strokes.iter_mut().filter(|s| own(s) && s.role == Role::Upper).collect();
            fuller.retain(|s| s.tones < 3);
            fuller.sort_by_key(|s| (s.tones, (s.at - from) % 2));
            is_changed |= !fuller.is_empty();
            if !fuller.is_empty() {
                fuller.into_iter().take(missing).for_each(|s| s.tones += 1);
            } else if let Some(i) = (0..strokes.len())
                .filter(|i| own(&strokes[*i]))
                .max_by_key(|i| strokes[*i].length())
                && strokes[i].length() > 1
            {
                let Stroke { at, next, low, .. } = strokes[i];
                strokes[i].next = at + (next - at) / 2;
                let role = Role::Upper;
                let around = above(low);
                strokes.insert(
                    i + 1,
                    Stroke {
                        at: strokes[i].next,
                        next,
                        role,
                        low,
                        tones: 2,
                        around,
                    },
                );
                is_changed = true;
            }
        }
        is_changed
    }

    /// What the hand can strike, as full as the stroke should be if there are keys for it.
    fn grips(&self, stroke: &Stroke) -> Vec<Vec<i32>> {
        const HIGHEST: i32 = 66;
        /// Closer tones are muddy further down.
        const CHORDS: i32 = 46;
        let &Stroke { at, next, low, .. } = stroke;
        let (taken, beside) = (self.over(at, next.min(at + 8)), self.over(at, next.min(at + 2)));
        let is_free = |grip: &Vec<i32>| grip.iter().all(|p| !taken.contains(p));
        let roof = self.roof(at).min(HIGHEST);
        let mut by_count = vec![vec![vec![if low < 40 { low } else { low - 12 }]], vec![vec![low]]];
        if stroke.role == Role::Low {
            if stroke.tones > 1 && low + 12 <= roof && low <= 43 {
                by_count.push(vec![vec![low, low + 12]]);
            }
        } else if let Some(chord) = self.song.chord(at * EIGHTH) {
            let rubs = |p: i32| beside.iter().any(|q| [1, 11].contains(&(p - q).rem_euclid(12)));
            let tones = (low + 5..=roof.min(low + 28)).filter(|p| chord.chord.contains(&(p % 12)));
            let (rubbing, clear): (Vec<i32>, Vec<i32>) = tones.partition(|p| rubs(*p));
            let tones = if clear.is_empty() { rubbing } else { clear };
            let wider = |grips: &[Vec<i32>], widest: i32| -> Vec<Vec<i32>> {
                let high = grips.iter().filter(|g| g[0] >= CHORDS);
                let wider = high.flat_map(|g| {
                    let above = tones.iter().filter(|p| (3..=widest).contains(&(*p - g[g.len() - 1])));
                    above.map(|p| [&g[..], &[*p]].concat())
                });
                wider.collect()
            };
            let single: Vec<Vec<i32>> = tones.iter().map(|p| vec![*p]).collect();
            let three = wider(&wider(&single, 7), 7);
            by_count.extend(
                [single.clone(), wider(&single, 9), three]
                    .into_iter()
                    .take(stroke.tones),
            );
        }
        let free = by_count
            .into_iter()
            .rev()
            .map(|g| g.into_iter().filter(is_free).collect::<Vec<_>>());
        free.into_iter()
            .find(|g| !g.is_empty())
            .unwrap_or_else(|| vec![vec![low]])
    }

    fn keys(&self, strokes: &[Stroke]) -> Vec<Vec<i32>> {
        let is_third = |stroke: &Stroke, pitch: &i32| {
            let chord = self.song.chord(stroke.at * EIGHTH);
            chord.is_none_or(|c| [3, 4].contains(&(pitch - c.chord[0]).rem_euclid(12)))
        };
        let over = |s: &Stroke| self.over(s.at, s.next.min(s.at + 4)).iter().any(|p| is_third(s, p));
        let over: Vec<bool> = strokes.iter().map(over).collect();
        let sounds = |i: usize, grip: &Vec<i32>| over[i] || grip.iter().any(|p| is_third(&strokes[i], p));
        // Whether either hand has the third since the chord began.
        let has_third = |way: &[&Vec<i32>], own: &Vec<i32>| {
            let since = self.song.chord(strokes[way.len()].at * EIGHTH).map_or(0, |c| c.start);
            let mut earlier = (0..way.len()).rev().take_while(|i| strokes[*i].at * EIGHTH >= since);
            sounds(way.len(), own) || earlier.any(|i| sounds(i, way[i]))
        };
        let upper = |way: &[&Vec<i32>], own: &Vec<i32>| {
            let stroke = &strokes[way.len()];
            let middle = mean(own.iter().map(|p| f64::from(*p)));
            let mut cost = 0.12 * (middle - stroke.around).abs() + if has_third(way, own) { 0.0 } else { 1.2 };
            // An octave of the low note adds no tone.
            if own.len() == 1 && (own[0] - stroke.low) % 12 == 0 {
                cost += 0.5;
            }
            let Some(before) = way.last() else { return cost };
            let step = own[own.len() - 1] - before[before.len() - 1];
            if *before == own {
                cost += if own.len() == 1 { 2.5 } else { 0.8 };
            }
            if strokes[way.len() - 1].role != Role::Low {
                cost += 0.05 * f64::from(step.abs());
            }
            if stroke.role == Role::Answer && strokes[way.len() - 1].role == Role::Answer && !(1..=5).contains(&step) {
                cost += 1.5;
            }
            cost
        };
        let cost = |way: &[&Vec<i32>], own: &Vec<i32>| {
            let stroke = &strokes[way.len()];
            let cost = if stroke.role == Role::Low { 0.0 } else { upper(way, own) };
            let Some(before) = way.last() else { return cost };
            let width = own[own.len() - 1].max(before[before.len() - 1]) - own[0].min(before[0]);
            let eighths = f64::from(stroke.at - strokes[way.len() - 1].at);
            let seconds = (eighths * self.song.seconds_per_beat / 2.0).max(0.12);
            cost + 0.04 * f64::from((width - 12).max(0)) / seconds
        };
        cheapest(
            &strokes.iter().map(|s| self.grips(s)).collect::<Vec<_>>(),
            cost,
            |way, own| (own.clone(), has_third(way, own)),
        )
    }
}

/// The left hand that goes below this right hand. None if too little is known of the song to plan anything.
pub fn hand(
    song: &crate::session::Song,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    right: &[crate::note::Note],
) -> Option<Vec<crate::note::Note>> {
    /// A fuller chord changes what its neighbours find, and what they are compared with.
    const ROUNDS: usize = 14;
    if song.sections.is_empty() || song.harmony.is_empty() {
        return None;
    }
    let planner = Planner::new(song, lead, right)?;
    if planner.band.iter().all(|b| *b == 0.0) {
        return None;
    }
    let (_, original) = crate::restyle::full_hands(&song.notes, song.tune.as_ref());
    let usual = crate::note::group_by_start(&original).len() as f64 / song.bars.len() as f64;
    let (mut strokes, energies) = planner.strokes(&planner.phrases(), usual);
    let mut keys = planner.keys(&strokes);
    for _ in 0..ROUNDS {
        if !planner.level(&mut strokes, &keys, &energies) {
            break;
        }
        keys = planner.keys(&strokes);
    }
    // The bar with the last chord is that of the original, for what leads to the end is not an accompaniment any more.
    let closes = original.iter().map(|n| n.start).max().unwrap_or(i32::MAX);
    let closes = song
        .bars
        .iter()
        .map(|b| b.start)
        .rfind(|s| *s <= closes)
        .unwrap_or(closes);
    let notes = strokes.iter().zip(keys).flat_map(|(stroke, grip)| {
        let note = |pitch| crate::note::Note {
            start: stroke.at * EIGHTH,
            duration: stroke.length().min(8) * EIGHTH,
            pitch,
            velocity: 74,
            onset: 0.0,
        };
        grip.into_iter().map(note)
    });
    let mut notes: Vec<_> = notes.filter(|n| n.start < closes).collect();
    crate::note::rest(&mut notes, &song.stops);
    crate::compose::balance(&mut notes, lead, &song.bars, &planner.tune, &[], closes);
    notes.extend(original.iter().filter(|n| n.start >= closes));
    Some(notes)
}

#[cfg(test)]
mod tests {
    const C: [i32; 3] = [0, 4, 7];
    const A: [i32; 3] = [9, 0, 4];
    const F: [i32; 3] = [5, 9, 0];
    const G: [i32; 3] = [7, 11, 2];

    /// Sections of eight bars of four beats of a second, each with its loudness, over these chords of as many beats.
    /// The bass plays these eighths of each bar.
    fn lead(sections: &[f64], chords: &[(i32, [i32; 3])], rhythm: &[i32]) -> crate::lead::Lead {
        let end = 32 * sections.len() as i32;
        let mut spans: Vec<crate::lead::ChordSpan> = vec![];
        for (length, tones) in chords.iter().cycle() {
            let start = spans.last().map_or(0.0, |s| s.end);
            if start >= f64::from(end) {
                break;
            }
            spans.push(crate::lead::ChordSpan {
                start,
                end: start + f64::from(*length),
                tones: tones.to_vec(),
                bass: tones[0],
            });
        }
        let bass = (0..end / 4).flat_map(|bar| rhythm.iter().map(move |e| f64::from(8 * bar + e) / 2.0));
        let bass = bass.map(|onset| crate::quantize::PerformedNote {
            onset,
            offset: onset + 0.4,
            pitch: 36,
            velocity: 80,
        });
        let times = |step| (0..end).step_by(step).map(f64::from).collect();
        let section = |(i, _)| (32.0 * i as f64, 32.0 * (i + 1) as f64, format!("part {i}"));
        crate::lead::Lead {
            vocal: (0..end).map(|b| (f64::from(b), f64::from(b + 1), 76)).collect(),
            instrumental: vec![],
            chords: spans,
            beats: times(1),
            downbeats: times(4),
            sections: sections.iter().enumerate().map(section).collect(),
            bass_onsets: bass.clone().map(|n| n.onset).collect(),
            loudness: sections.iter().flat_map(|s| [*s; 32]).collect(),
            voice: vec![],
            backing: vec![],
            stops: vec![],
            band: crate::lead::Band {
                bass: bass.collect(),
                ..Default::default()
            },
            fills: vec![],
        }
    }

    fn with<R>(lead: &crate::lead::Lead, look: impl Fn(&super::Planner<'_>) -> R) -> R {
        let song = crate::build::from_lead("", lead, true).unwrap();
        look(&super::Planner::new(&song, lead, &tune(&song)).unwrap())
    }

    fn tune(song: &crate::session::Song) -> Vec<crate::note::Note> {
        song.notes
            .iter()
            .filter(|n| crate::shorten::is_tune(n))
            .copied()
            .collect()
    }

    /// The pitches at each eighth, by bar.
    fn played(lead: &crate::lead::Lead) -> Vec<std::collections::BTreeMap<i32, Vec<i32>>> {
        let song = crate::build::from_lead("", lead, true).unwrap();
        let mut bars = vec![std::collections::BTreeMap::<i32, Vec<i32>>::new(); song.bars.len()];
        for n in super::hand(&song, lead, &tune(&song)).unwrap() {
            let own = bars[(n.start / 96) as usize].entry(n.start % 96 / super::EIGHTH);
            own.or_default().push(n.pitch);
        }
        bars
    }

    fn places(bar: &std::collections::BTreeMap<i32, Vec<i32>>) -> Vec<i32> {
        bar.keys().copied().collect()
    }

    fn keys(bar: &std::collections::BTreeMap<i32, Vec<i32>>) -> usize {
        bar.values().map(Vec::len).sum()
    }

    #[test]
    fn the_rhythm_of_the_band_is_repeated() {
        let bars = played(&lead(&[0.5, 0.5], &[(4, C), (4, A)], &[0, 3, 5]));
        for bar in &bars[..7] {
            assert!([0, 3, 5].iter().all(|e| bar.contains_key(e)), "{bar:?}");
            assert_eq!(places(bar), places(&bars[0]));
        }
    }

    #[test]
    fn the_rhythm_of_three_beats_is_repeated() {
        let mut lead = lead(&[0.5, 0.5], &[(3, C), (3, A)], &[]);
        lead.downbeats = (0..64).step_by(3).map(f64::from).collect();
        for bar in 0..21 {
            for eighth in [0, 3, 5] {
                let onset = f64::from(6 * bar + eighth) / 2.0;
                lead.band.bass.push(crate::quantize::PerformedNote {
                    onset,
                    offset: onset + 0.4,
                    pitch: 36,
                    velocity: 80,
                });
            }
        }
        let song = crate::build::from_lead("", &lead, true).unwrap();
        assert!(song.bars[..21].iter().all(|b| b.beats == 3), "{:?}", song.bars);
        let hand = super::hand(&song, &lead, &tune(&song)).unwrap();
        for bar in &song.bars[..4] {
            let is_struck = |t: &i32| hand.iter().any(|n| n.start == bar.start + t);
            assert!([0, 36, 60].iter().all(is_struck), "{bar:?}");
        }
    }

    #[test]
    fn each_chord_begins_with_its_bass() {
        let bars = played(&lead(&[0.5, 0.5], &[(2, C), (2, G)], &[0, 3, 5]));
        for bar in &bars[..15] {
            assert_eq!((bar[&0][0] % 12, bar[&4][0] % 12), (0, 7), "{bar:?}");
        }
    }

    #[test]
    fn the_bass_moves_to_the_nearest_octave() {
        let lead = lead(&[0.5, 0.5], &[(4, C), (4, G), (4, A), (4, F)], &[0, 4]);
        let lows = with(&lead, |p| p.lows(&p.phrases()));
        let lows: Vec<i32> = lows.into_values().collect();
        assert!(lows.windows(2).all(|w| (w[1] - w[0]).abs() <= 7), "{lows:?}");
    }

    #[test]
    fn a_loud_section_begins_lower_and_has_more_strokes_than_a_soft_one() {
        let begin = |loudness: f64| {
            let lead = lead(&[loudness, 0.5, 0.5, 0.5], &[(4, C)], &[0, 1, 2, 3, 4, 5, 6, 7]);
            let bar = played(&lead).swap_remove(1);
            (bar[&0][0], bar.len())
        };
        let (soft, loud) = (begin(0.1), begin(0.9));
        assert!(loud.0 < soft.0 && loud.1 > soft.1, "{soft:?} {loud:?}");
    }

    #[test]
    fn the_loudest_bar_inside_a_phrase_is_the_fullest() {
        let mut lead = lead(&[0.5, 0.5], &[(4, C), (4, F)], &[0, 3, 5]);
        for (beat, loudness) in lead.loudness.iter_mut().enumerate() {
            // The first and the last bar are as loud, but there a phrase begins and ends.
            if [0, 4, 7].contains(&(beat / 4)) {
                *loudness = 0.6;
            }
        }
        assert_eq!(with(&lead, |p| p.phrases()[0].peak), 4);
        let bars = played(&lead);
        assert!((0..8).all(|b| b == 4 || keys(&bars[b]) < keys(&bars[4])), "{bars:?}");
    }

    /// The last bar of a section and the one before it, if the singer holds the last note or goes on.
    fn close(loudness: &[f64], is_held: bool) -> [usize; 2] {
        let mut lead = lead(loudness, &[(4, C)], &[0, 2, 3, 4, 5, 6]);
        if is_held {
            lead.vocal.retain(|n| !(29.0..32.0).contains(&n.0));
            lead.vocal.iter_mut().filter(|n| n.0 == 28.0).for_each(|n| n.1 = 32.0);
        }
        let bars = played(&lead);
        [bars[6].len(), bars[7].len()]
    }

    #[test]
    fn a_soft_phrase_breathes_at_its_end_where_the_tune_rests() {
        let soft = [0.1, 0.1, 0.9];
        let [before, last] = close(&soft, true);
        assert!(last <= 3 && last < before);
        let [_, sung] = close(&soft, false);
        assert!(sung > last);
    }

    #[test]
    fn a_phrase_before_a_louder_one_goes_on_to_its_end() {
        let [before, last] = close(&[0.1, 0.9, 0.5, 0.5], true);
        assert!(last >= before);
    }

    #[test]
    fn the_left_hand_answers_in_the_longest_rest_of_the_tune() {
        let mut lead = lead(&[0.5, 0.5], &[(4, C)], &[0]);
        lead.vocal.retain(|n| !(9.0..12.0).contains(&n.0));
        assert_eq!(with(&lead, |p| p.phrases()[0].answer.clone()), 17..21);
        let bars = played(&lead);
        assert!([1, 2, 3, 4].iter().all(|e| bars[2].contains_key(e)), "{bars:?}");
        assert!(!bars[3].contains_key(&3));
    }

    #[test]
    fn a_low_note_is_not_alone_for_two_beats() {
        let bars = played(&lead(&[0.5, 0.5], &[(4, C)], &[0, 7]));
        for bar in &bars[..15] {
            let places = places(bar);
            assert!(places.windows(2).all(|w| w[1] - w[0] < 4 || w[0] != 0), "{places:?}");
        }
    }

    #[test]
    fn a_quick_chord_has_tones_above_its_bass() {
        let bars = played(&lead(&[0.5, 0.5], &[(1, C), (1, G), (1, A), (1, F)], &[0, 2, 4, 6]));
        for bar in &bars[..15] {
            assert!([1, 3, 5, 7].iter().all(|e| bar.contains_key(e)), "{bar:?}");
        }
    }

    #[test]
    fn a_chord_gets_the_third_that_the_tune_does_not_have() {
        let mut lead = lead(&[0.5, 0.5], &[(4, C), (4, F)], &[0, 3, 5]);
        lead.vocal.iter_mut().for_each(|n| n.2 = 72);
        let bars = played(&lead);
        for (i, bar) in bars[..15].iter().enumerate() {
            let third = [4, 9][i % 2];
            assert!(bar.values().flatten().any(|p| p % 12 == third), "{bar:?}");
        }
    }

    #[test]
    fn no_tone_is_beside_or_on_a_key_of_the_right_hand() {
        let lead = lead(&[0.5, 0.5], &[(4, C), (4, F)], &[0, 2, 3, 5]);
        let song = crate::build::from_lead("", &lead, true).unwrap();
        for pitch in [59, 60, 64] {
            let right: Vec<_> = tune(&song).iter().map(|n| crate::note::Note { pitch, ..*n }).collect();
            let left = super::hand(&song, &lead, &right).unwrap();
            // The bass stays, and so does the last bar, which is that of the band.
            let upper = left
                .iter()
                .filter(|n| n.start < 15 * 96 && n.pitch % 12 != [0, 5][(n.start / 96 % 2) as usize]);
            assert!(upper.clone().count() > 15);
            assert!(
                upper.clone().all(|n| n.pitch < pitch && (pitch - n.pitch) % 12 != 1),
                "{pitch}"
            );
        }
    }

    #[test]
    fn the_upper_tones_rise_and_fall_with_the_band() {
        let mut lead = lead(&[0.5, 0.5], &[(4, C)], &[0, 2, 4, 6]);
        for n in &mut lead.band.bass {
            n.pitch = if n.onset % 4.0 == 1.0 { 46 } else { 70 };
        }
        let around = with(&lead, |p| {
            let (strokes, _) = p.strokes(&p.phrases(), 4.0);
            [2, 6].map(|at| strokes.iter().find(|s| s.at == at).unwrap().around)
        });
        assert!(around[0] + 5.0 < around[1], "{around:?}");
    }

    #[test]
    fn no_bar_has_far_less_than_those_around_it() {
        let mut lead = lead(&[0.5, 0.5], &[(4, C), (4, F)], &[0, 1, 2, 3, 4, 5, 6, 7]);
        // There is hardly room under the tune.
        lead.vocal
            .iter_mut()
            .filter(|n| (8.0..12.0).contains(&n.0))
            .for_each(|n| n.2 = 55);
        let bars = played(&lead);
        let counts: Vec<usize> = bars[..7].iter().map(keys).collect();
        let around = [counts[0], counts[1], counts[3], counts[4]].map(|c| c as f64).to_vec();
        assert!(
            counts[2] as f64 >= 2.0 / 3.0 * crate::quantize::median(around),
            "{counts:?}"
        );
    }

    #[test]
    fn nothing_is_planned_without_a_rhythm_or_chords() {
        let whole = lead(&[0.5, 0.5], &[(4, C)], &[0, 3]);
        let is_planned = |lead: &crate::lead::Lead| crate::build::from_lead("", lead, true).unwrap().heard.is_some();
        assert!(is_planned(&whole));
        let without_band = crate::lead::Lead {
            band: Default::default(),
            ..whole.clone()
        };
        let without_sections = crate::lead::Lead {
            sections: vec![],
            ..whole
        };
        assert!(!is_planned(&without_band) && !is_planned(&without_sections));
    }
}
