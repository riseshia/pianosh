//! The left hand of a composed piano version, planned phrase by phrase before any upper tone is chosen.
//!
//! Each section says one idea of two bars over and over, a rhythm and a motion that the band has, over a line of low
//! notes. Loudness only changes how many keys a stroke has. Only then are the tones above the low notes found.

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
}

/// A stroke of the two bars that a section repeats.
struct Place {
    at: usize,
    role: Role,
    /// How high the band is there.
    height: Option<f64>,
}

type Bar = std::collections::BTreeSet<usize>;

/// The rhythm of two bars.
struct Idea {
    bars: [Bar; 2],
    /// Places where the chord often changes. They are never given up.
    low: Bar,
    /// How strong each place is in the two bars.
    strengths: [Vec<f64>; 2],
    /// The bars of the song that begin two such bars.
    pairs: Vec<usize>,
    loudness: f64,
}

impl Idea {
    /// The same with one place more, one less or one moved in each bar. What is louder rather gets more.
    fn others(&self, is_louder: bool) -> impl Iterator<Item = [Bar; 2]> {
        // Which of the strongest free places comes in, and whether the weakest one goes.
        let [more, moved, far, less, even_more] = [
            (Some(0), false),
            (Some(0), true),
            (Some(1), true),
            (None, true),
            (Some(1), false),
        ];
        let changes = if is_louder {
            [more, moved, far, less, even_more]
        } else {
            [less, moved, far, more, even_more]
        };
        changes.into_iter().filter_map(|(new, goes)| {
            let change = |half: usize| self.changed(&self.bars[half], &strongest(&self.strengths[half]), new, goes);
            Some([change(0)?, change(1)?])
        })
    }

    fn changed(&self, bar: &Bar, strongest: &[usize], new: Option<usize>, goes: bool) -> Option<Bar> {
        const STROKES: std::ops::RangeInclusive<usize> = 3..=6;
        let mut wider = bar.clone();
        if let Some(i) = new {
            wider.insert(*strongest.iter().filter(|p| !bar.contains(p)).nth(i)?);
        }
        if !goes {
            return (wider.len() <= *STROKES.end()).then_some(wider);
        }
        let weakest = strongest
            .iter()
            .rev()
            .filter(|p| bar.contains(p) && !self.low.contains(p));
        let mut others = weakest.map(|p| wider.iter().copied().filter(|q| q != p).collect::<Bar>());
        others.find(|other| {
            let has_hole = self.low.iter().any(|i| is_alone(*i, other, strongest.len()));
            !has_hole && (new.is_some() || STROKES.contains(&other.len()))
        })
    }
}

fn strongest(strength: &[f64]) -> Vec<usize> {
    let mut places: Vec<usize> = (0..strength.len()).collect();
    places.sort_by(|a, b| strength[*b].total_cmp(&strength[*a]));
    places
}

/// Whether nothing follows for two beats, which leaves a hole after a low note.
fn is_alone(place: usize, bar: &Bar, length: usize) -> bool {
    bar.range(place + 1..).next().unwrap_or(&length) - place >= 4
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Low,
    /// Goes down without a new chord.
    Again,
    Upper {
        rises: bool,
    },
    /// Leads to this low note.
    Walk(i32),
}

struct Stroke {
    at: i32,
    next: i32,
    role: Role,
    low: i32,
    /// How many tones it has if they fit.
    tones: usize,
    /// Where its tones should be, if the band says so.
    around: Option<f64>,
    /// Whether the low note may not be taken an octave higher.
    stays_low: bool,
    /// Whether it only follows low notes in a half of a bar that has nothing above them.
    is_bare: bool,
}

#[derive(Clone, PartialEq)]
struct Grip {
    /// The low note that the chord has got, perhaps an octave higher than planned.
    low: i32,
    keys: Vec<i32>,
}

impl Grip {
    /// Twice the middle of the hand.
    fn middle(&self) -> i32 {
        self.keys[0] + self.top()
    }

    fn top(&self) -> i32 {
        self.keys[self.keys.len() - 1]
    }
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
    /// The seven tones that the chords have most.
    scale: Vec<i32>,
    /// The key signature of each bar.
    keys: Vec<i32>,
    right: &'a [crate::note::Note],
}

/// The cheapest way through the choices, one of each, as far as a few ways at a time can tell. Of the ways that lead to
/// the same state, only the cheapest goes on.
fn cheapest<T: Clone, S: PartialEq>(
    choices: &[Vec<T>],
    cost: impl Fn(&[&T], &T) -> f64,
    state: impl Fn(&[&T], &T) -> S,
) -> Vec<T> {
    const WAYS: usize = 40;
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
        let mut scale: Vec<i32> = (0..12).collect();
        let sounds = |tone: &i32| -> i32 {
            let ends = song.harmony.iter().skip(1).map(|c| c.start).chain([end * EIGHTH]);
            let spans = song.harmony.iter().zip(ends).filter(|(c, _)| c.chord.contains(tone));
            spans.map(|(c, end)| end - c.start).sum()
        };
        scale.sort_by_cached_key(|tone| -sounds(tone));
        scale.truncate(7);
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
            scale,
            keys: crate::key::key_signatures(&song.notes, &song.bars),
            right,
        })
    }

    fn bar(&self, bar: usize) -> std::ops::Range<i32> {
        self.song.bars[bar].start / EIGHTH..crate::restyle::bar_end(self.song.bars[bar]) / EIGHTH
    }

    fn seconds(&self, eighths: i32) -> f64 {
        f64::from(eighths) * self.song.seconds_per_beat / 2.0
    }

    /// Whether a tone belongs to the key or to the chord there.
    fn fits(&self, pitch: i32, at: i32) -> bool {
        let bar = self.song.bars.iter().rposition(|b| b.start <= at * EIGHTH).unwrap_or(0);
        let chord = self.song.chord(at * EIGHTH);
        crate::key::in_key(pitch, self.keys[bar]) || chord.is_some_and(|c| c.chord.contains(&pitch.rem_euclid(12)))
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

    /// How strongly the band plays at each place of two bars, on average over those that begin with these.
    fn strength(&self, bars: impl Iterator<Item = usize>) -> Vec<f64> {
        let scaled = |values: &[f64]| -> Vec<f64> {
            let most = values.iter().copied().fold(1e-9, f64::max);
            values.iter().map(|v| v / most).collect()
        };
        let mut all = vec![0.0; 2 * self.meter];
        for bar in bars {
            let first = self.bar(bar).start as usize;
            let own = scaled(&self.band[first..first + all.len()]);
            all.iter_mut().zip(own).for_each(|(a, b)| *a += b);
        }
        scaled(&all)
    }

    /// Whether this bar and the next one are as long as most.
    fn is_pair(&self, bar: usize) -> bool {
        bar + 1 < self.song.bars.len() && [bar, bar + 1].iter().all(|b| self.bar(*b).len() == self.meter)
    }

    /// The rhythm that the phrases over the same tune repeat at one energy. It leans to what the whole song has.
    fn idea(&self, phrases: &[Phrase], (tune, energy): (usize, usize), usual: f64) -> Idea {
        const LEAN: f64 = 0.35;
        let meter = self.meter;
        let count = (usual + [-1.2, 0.0, 0.6][energy]).round().clamp(3.0, 6.0) as usize;
        let between = if self.is_fast { 0.72 } else { 0.9 };
        let own = || phrases.iter().filter(|p| p.tune == tune);
        let pairs = own().flat_map(|p| p.bars.clone().step_by(2).filter(|b| b + 1 < p.bars.end));
        let pairs: Vec<usize> = pairs.filter(|b| self.is_pair(*b)).collect();
        let here = self.strength(pairs.iter().copied());
        let song = self.strength((0..self.song.bars.len()).filter(|b| self.is_pair(*b)));
        let strength = |i: usize| {
            let all = here[i] + LEAN * (song[i % meter] + song[i % meter + meter]) / 2.0;
            if i % 2 == 0 { all } else { all * between }
        };
        let bars = own().flat_map(|p| p.bars.clone()).map(|b| self.bar(b));
        let bars: Vec<_> = bars.filter(|b| b.len() == meter).collect();
        let changes = |i: usize| bars.iter().filter(|b| self.is_new(b.start + i as i32)).count();
        let is_low = |i: &usize| *i == 0 || !bars.is_empty() && 3 * changes(*i) >= bars.len();
        let low: Bar = (0..meter).filter(is_low).collect();
        let bar = |strength: &Vec<f64>| -> Bar {
            let others = strongest(strength).into_iter().filter(|i| !low.contains(i));
            let others = others.take(count.saturating_sub(low.len()).max(1));
            let places: Bar = low.iter().copied().chain(others).collect();
            let holes = low.iter().filter(|i| is_alone(**i, &places, meter)).map(|i| i + 2);
            places.iter().copied().chain(holes).collect()
        };
        let mut strengths = [0, meter].map(|half| (half..half + meter).map(strength).collect());
        // Nearly the same is meant to be the same.
        if bar(&strengths[0]).symmetric_difference(&bar(&strengths[1])).count() <= 2 {
            let both: Vec<f64> = (0..meter).map(|i| strength(i) + strength(i + meter)).collect();
            strengths = [both.clone(), both];
        }
        let loud = phrases.iter().filter(|p| (p.tune, p.energy) == (tune, energy));
        Idea {
            bars: strengths.each_ref().map(bar),
            loudness: mean(loud.flat_map(|p| p.bars.clone()).map(|b| self.loudness[b])),
            low,
            strengths,
            pairs,
        }
    }

    /// What each tune repeats at each energy. Sections side by side that have another tune get another rhythm.
    fn ideas(&self, phrases: &[Phrase], usual: f64) -> std::collections::BTreeMap<(usize, usize), Vec<Place>> {
        let order: Vec<(usize, usize)> = phrases.iter().map(|p| (p.tune, p.energy)).collect();
        let is_beside = |a, b| order.windows(2).any(|w| w == [a, b] || w == [b, a]);
        let mut ideas = std::collections::BTreeMap::<(usize, usize), Idea>::new();
        for &own in &order {
            if ideas.contains_key(&own) {
                continue;
            }
            let mut idea = self.idea(phrases, own, usual);
            let beside = ideas
                .iter()
                .filter(|(other, _)| other.0 != own.0 && is_beside(own, **other));
            let clashing = |bars: &[Bar; 2]| {
                let same = beside
                    .clone()
                    .filter(|(_, other)| bars.iter().any(|b| other.bars.contains(b)));
                let loudness = same.map(|(other, idea)| (other.1, idea.loudness));
                loudness.max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            };
            if let Some(loudest) = clashing(&idea.bars) {
                let mut others = idea.others((own.1, idea.loudness) >= loudest);
                let other = others.find(|bars| clashing(bars).is_none());
                drop(others);
                idea.bars = other.unwrap_or(idea.bars);
            }
            ideas.insert(own, idea);
        }
        ideas.into_iter().map(|(key, idea)| (key, self.places(&idea))).collect()
    }

    /// With the motion. It is the same in both bars if their rhythm is.
    fn places(&self, idea: &Idea) -> Vec<Place> {
        let is_one = idea.bars[0] == idea.bars[1];
        let mut found: Vec<Place> = vec![];
        for (half, places) in idea.bars.iter().enumerate() {
            for i in places {
                let halves = if is_one { 0..2 } else { half..half + 1 };
                let first = idea.pairs.iter().map(|b| self.bar(*b).start as usize + i);
                let heard = first.flat_map(|t| halves.clone().filter_map(move |h| self.heights[t + h * self.meter]));
                let height = heard.clone().next().map(|_| mean(heard));
                let role = if idea.low.contains(i) {
                    Role::Again
                } else {
                    Role::Upper {
                        rises: Self::rises(&found, height),
                    }
                };
                found.push(Place {
                    at: i + half * self.meter,
                    role,
                    height,
                });
            }
        }
        found
    }

    /// Whether the idea goes up after these places: after a low note, and then as the band does or back again.
    fn rises(before: &[Place], height: Option<f64>) -> bool {
        /// Less is not heard as a movement.
        const STEP: f64 = 1.5;
        let ways = before.iter().rev().map_while(|p| match p.role {
            Role::Upper { rises } => Some(rises),
            _ => None,
        });
        let ways: Vec<bool> = ways.collect();
        let Some(&last) = ways.first() else { return true };
        let step = height.zip(before[before.len() - 1].height).map_or(0.0, |(a, b)| a - b);
        let rises = if step.abs() > STEP { step > 0.0 } else { !last };
        // Three in a row lead too far away.
        if ways.len() > 1 && ways[..2] == [rises; 2] {
            !rises
        } else {
            rises
        }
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
        /// The middle of the hand where it is at home.
        const PLACE: f64 = 54.0;
        /// Semitones a second. Half of the ways of pianists down over more than an octave are slower.
        const DOWN: f64 = 57.0;
        let lows = self.lows(phrases);
        let mut strokes = std::collections::BTreeMap::<i32, (Role, usize, Option<f64>)>::new();
        let ideas = self.ideas(phrases, usual);
        let mut energies = vec![None; self.song.bars.len()];
        for phrase in phrases {
            let idea = &ideas[&(phrase.tune, phrase.energy)];
            for bar in phrase.bars.clone() {
                let around = self.bar(bar);
                let half = (bar - phrase.bars.start) % 2 * self.meter;
                let closes = bar + 1 == phrase.bars.end && phrase.bars.len() > 2;
                let breathes = closes && !phrase.leads_on && phrase.energy < 2 && self.is_open(bar);
                if !breathes {
                    energies[bar] = Some(phrase.energy);
                }
                let mut upper: std::collections::BTreeMap<i32, &Place> = idea
                    .iter()
                    .filter(|p| (half..half + around.len().min(self.meter)).contains(&p.at))
                    .map(|p| (around.start + (p.at - half) as i32, p))
                    .collect();
                if breathes {
                    let first = upper
                        .iter()
                        .find(|(at, p)| **at >= around.start + 2 && p.role != Role::Again);
                    let first = first.map(|(at, _)| *at);
                    upper.retain(|at, _| *at == around.start || Some(*at) == first);
                }
                let begins = self.begins(&lows, &around, &upper.keys().copied().collect::<Vec<_>>());
                let fullest = match phrase.peak.abs_diff(bar) {
                    0 => 3,
                    1..=2 if phrase.energy > 0 => 2,
                    _ => 1,
                };
                for (at, place) in &upper {
                    let most = if (at - around.start) % 2 == 0 { 3 } else { 2 };
                    let tones = fullest.min(most).max(1 + usize::from(breathes));
                    strokes.insert(
                        *at,
                        (place.role, tones, place.height.filter(|_| place.role != Role::Again)),
                    );
                }
                strokes.extend(
                    begins
                        .into_iter()
                        .map(|at| (at, (Role::Low, if fullest == 3 { 2 } else { 1 }, None))),
                );
                if breathes && upper.len() < 2 {
                    let after = around.start + if self.is_fast { 4 } else { 2 };
                    strokes.entry(after).or_insert((Role::Upper { rises: true }, 2, None));
                }
                let before = around.end - 2;
                if closes
                    && !breathes
                    && !lows.contains_key(&before)
                    && let Some(next) = lows.get(&around.end)
                {
                    strokes.insert(before, (Role::Walk(*next), 1, None));
                }
            }
        }
        let heights = strokes.values().filter_map(|s| s.2);
        let middle = mean(heights.clone());
        let spread = mean(heights.map(|h| (h - middle).powi(2))).sqrt().max(1e-6);
        let ends: Vec<i32> = strokes.keys().skip(1).copied().chain([self.end]).collect();
        let is_bare = |bar: &usize| {
            let (from, half) = (self.bar(*bar).start, self.bar(*bar).len() as i32 / 2);
            let is_upper = |s: &(Role, usize, Option<f64>)| matches!(s.0, Role::Upper { .. });
            !strokes.range(from..from + half).any(|s| is_upper(s.1))
        };
        let bare: std::collections::BTreeSet<usize> = (0..self.song.bars.len()).filter(is_bare).collect();
        let mut found = vec![];
        for ((at, (role, tones, height)), next) in strokes.into_iter().zip(ends) {
            let Some((_, &low)) = lows.range(..=at).next_back() else {
                continue;
            };
            // The movement of the band, in the register of the left hand.
            let around = height.map(|h| PLACE + 5.0 * ((h - middle) / spread).clamp(-1.5, 1.5));
            let bar = self.song.bars.partition_point(|b| b.start <= at * EIGHTH) - 1;
            let in_bar = at - self.bar(bar).start;
            let is_bare = bare.contains(&bar) && in_bar > 0 && 2 * in_bar < self.bar(bar).len() as i32;
            // The same chord again has what lies above its low note instead.
            let (role, tones) = if is_bare && role == Role::Again {
                (Role::Upper { rises: true }, 2)
            } else {
                (role, tones)
            };
            let is_strong = in_bar == 0 || in_bar == 4 && self.bar(bar).len() == 8 && self.is_new(at);
            let has_time = found.last().is_none_or(|before: &Stroke| {
                let speed = (PLACE - f64::from(low)) / self.seconds(at - before.at);
                speed <= DOWN
            });
            found.push(Stroke {
                at,
                next,
                role,
                low,
                tones,
                around,
                stays_low: role == Role::Low && energies[bar] == Some(2) && is_strong && has_time,
                is_bare,
            });
        }
        (found, energies)
    }

    /// Where the low notes of a bar are struck: with the next stroke of the idea if it is hardly later than the chord.
    fn begins(
        &self,
        lows: &std::collections::BTreeMap<i32, i32>,
        bar: &std::ops::Range<i32>,
        places: &[i32],
    ) -> Vec<i32> {
        let mut chords: Vec<i32> = lows.range(bar.clone()).map(|l| *l.0).collect();
        if chords.first() != Some(&bar.start) {
            chords.insert(0, bar.start);
        }
        let ends = chords.iter().skip(1).copied().chain([bar.end]);
        let struck = chords.iter().zip(ends).map(|(&at, end)| {
            let is_near = |t: &&i32| (at..=at + 1).contains(*t) && **t < end && (**t == at || **t < end - 1);
            places.iter().find(is_near).copied().unwrap_or(at)
        });
        struck.collect()
    }

    /// Gives more to bars that suddenly have far less than those around them that are as loud. Says whether there were
    /// any.
    fn level(&self, strokes: &mut [Stroke], keys: &[Vec<i32>], energies: &[Option<usize>]) -> bool {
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
            let is_upper = |s: &&mut Stroke| (from..to).contains(&s.at) && matches!(s.role, Role::Upper { .. });
            let mut fuller: Vec<&mut Stroke> = strokes.iter_mut().filter(is_upper).collect();
            fuller.retain(|s| s.tones < 3);
            fuller.sort_by_key(|s| (s.tones, (s.at - from) % 2));
            is_changed |= !fuller.is_empty();
            fuller.into_iter().take(missing).for_each(|s| s.tones += 1);
        }
        is_changed
    }

    /// What the hand can strike over the low note that it has taken, as full as the stroke should be if there are keys
    /// for it.
    fn grips(&self, stroke: &Stroke, low: i32, before: Option<&Stroke>) -> Vec<Vec<i32>> {
        const HIGHEST: i32 = 66;
        /// Closer tones are muddy further down.
        const CHORDS: i32 = 46;
        /// Two tones here are at least a fifth apart.
        const OPEN: i32 = 48;
        let &Stroke { at, next, .. } = stroke;
        let taken = self.over(at, next.min(at + 8));
        // What only brushes the stroke does not rub.
        let until = next.min(at + 2) * EIGHTH;
        let lasts = |n: &&crate::note::Note| (n.start + n.duration).min(until) - n.start.max(at * EIGHTH) >= EIGHTH;
        let beside: Vec<i32> = self.right.iter().filter(lasts).map(|n| n.pitch).collect();
        let is_free = |grip: &Vec<i32>| grip.iter().all(|p| !taken.contains(p));
        let roof = self.roof(at).min(HIGHEST);
        let rubs = |p: i32| beside.iter().any(|q| [1, 11].contains(&(p - q).rem_euclid(12)));
        let chord = self.song.chord(at * EIGHTH).map_or(&[][..], |c| &c.chord);
        let tones = (low + 3..=roof.min(low + 28)).filter(|p| chord.contains(&(p % 12)));
        let (rubbing, clear): (Vec<i32>, Vec<i32>) = tones.partition(|p| rubs(*p));
        let mut by_count = vec![vec![vec![if low < 40 { low } else { low - 12 }]], vec![vec![low]]];
        match stroke.role {
            Role::Low => {
                if stroke.tones > 1 && low + 12 <= roof && low <= 43 {
                    by_count.push(vec![vec![low, low + 12]]);
                }
                // A long one keeps a tone above it.
                if next - at >= 6 || next - at >= 4 && stroke.tones > 1 {
                    let over = clear
                        .iter()
                        .filter(|p| (7..=12).contains(&(*p - low)) && (**p >= OPEN || *p - low == 12));
                    by_count.push(over.map(|p| vec![low, *p]).collect());
                }
                if stroke.is_bare {
                    let over = clear.iter().filter(|p| (7..12).contains(&(*p - low)));
                    by_count.push(over.map(|p| vec![low, *p]).collect());
                }
            }
            Role::Upper { .. } if stroke.is_bare => {
                // As near as it goes without being muddy.
                let near = clear.iter().filter(|p| (7..=16).contains(&(*p - low)));
                let single: Vec<Vec<i32>> = near.map(|p| vec![*p]).collect();
                let pairs = single.iter().flat_map(|a| single.iter().map(move |b| vec![a[0], b[0]]));
                let is_clear = |g: &Vec<i32>| (if g[0] < OPEN { 7 } else { 3 }..=9).contains(&(g[1] - g[0]));
                let pairs = pairs.filter(is_clear).collect();
                by_count.extend([single, pairs]);
            }
            Role::Again => {
                let near = clear
                    .iter()
                    .filter(|p| **p <= (low + 12).min(50) && (**p >= 43 || *p - low >= 7));
                by_count[1].extend(near.map(|p| vec![*p]));
            }
            Role::Walk(to) => {
                let way = if to > stroke.low { 1 } else { -1 };
                let is_usual = |p: i32| self.scale.contains(&p.rem_euclid(12));
                // With a half-tone that does not belong there, the song has left its usual scale.
                let has_left = is_usual(to - way) && !self.fits(to - way, at);
                let steps = [to - way, to - 2 * way].into_iter().flat_map(|p| [p, p + 12]);
                let steps = steps.filter(|p| {
                    let is_in_scale = if has_left { self.fits(*p, at) } else { is_usual(*p) };
                    is_in_scale && *p < roof.min(53) && !rubs(*p)
                });
                by_count.push(
                    clear
                        .iter()
                        .filter(|p| **p >= low + 4)
                        .take(3)
                        .map(|p| vec![*p])
                        .collect(),
                );
                by_count.push(steps.map(|p| vec![p]).collect());
            }
            Role::Upper { .. } => {
                let is_clear = clear.iter().any(|p| *p >= low + 4);
                let tones = if is_clear { &clear } else { &rubbing };
                let tones: Vec<i32> = tones.iter().copied().filter(|p| *p >= low + 4).collect();
                // After a low note that stays there, the near end of its octave spares the hand the way back.
                let is_near = |p: i32| before.is_some_and(|b| b.stays_low) && [7, 12].contains(&(p - low));
                let far = tones.iter().filter(|p| **p >= low + 5).map(|p| vec![*p]);
                let (single, lower): (Vec<_>, Vec<_>) = far.partition(|g| g[0] >= CHORDS || is_near(g[0]));
                let wider = |grips: &[Vec<i32>], widest: i32| -> Vec<Vec<i32>> {
                    let wider = grips.iter().flat_map(|g| {
                        let above = tones.iter().filter(|p| (3..=widest).contains(&(**p - g[g.len() - 1])));
                        above.map(|p| [&g[..], &[*p]].concat())
                    });
                    wider.collect()
                };
                let from = |lowest: i32| -> Vec<Vec<i32>> {
                    let high = tones.iter().filter(|p| **p >= lowest);
                    high.map(|p| vec![*p]).collect()
                };
                let mut pairs = wider(&from(CHORDS.max(low + 5)), 9);
                let is_open = |g: &Vec<i32>| g[0] >= OPEN || g[1] - g[0] >= 7;
                if pairs.iter().any(is_open) {
                    pairs.retain(is_open);
                }
                let mut three = wider(&wider(&from(OPEN), 7), 7);
                three.retain(|g| g[2] - g[0] <= 12);
                by_count.push(lower);
                by_count.extend([single, pairs, three].into_iter().take(stroke.tones));
            }
        }
        let free = by_count
            .into_iter()
            .rev()
            .map(|g| g.into_iter().filter(is_free).collect::<Vec<_>>());
        free.into_iter()
            .find(|g| !g.is_empty())
            .unwrap_or_else(|| vec![vec![low]])
    }

    /// Over the low note as planned and over the one an octave higher.
    fn choices(&self, stroke: &Stroke, before: Option<&Stroke>) -> Vec<Grip> {
        let higher = stroke.low + 12;
        let is_offered = match stroke.role {
            Role::Low => !stroke.stays_low && higher <= (self.roof(stroke.at) - 3).min(52),
            _ => higher <= 52,
        };
        let lows = [Some(stroke.low), is_offered.then_some(higher)].into_iter().flatten();
        lows.flat_map(|low| {
            let grips = self.grips(stroke, low, before).into_iter();
            grips.map(move |keys| Grip { low, keys })
        })
        .collect()
    }

    fn keys(&self, strokes: &[Stroke]) -> Vec<Vec<i32>> {
        let is_third = |stroke: &Stroke, pitch: &i32| {
            let chord = self.song.chord(stroke.at * EIGHTH);
            chord.is_none_or(|c| [3, 4].contains(&(pitch - c.chord[0]).rem_euclid(12)))
        };
        let over = |s: &Stroke| self.over(s.at, s.next.min(s.at + 4)).iter().any(|p| is_third(s, p));
        let over: Vec<bool> = strokes.iter().map(over).collect();
        let sounds = |i: usize, grip: &Grip| over[i] || grip.keys.iter().any(|p| is_third(&strokes[i], p));
        // Whether either hand has the third since the chord began.
        let has_third = |way: &[&Grip], own: &Grip| {
            let since = self.song.chord(strokes[way.len()].at * EIGHTH).map_or(0, |c| c.start);
            let mut earlier = (0..way.len()).rev().take_while(|i| strokes[*i].at * EIGHTH >= since);
            sounds(way.len(), own) || earlier.any(|i| sounds(i, way[i]))
        };
        let since = |i: usize| self.seconds(strokes[i].at - strokes[i - 1].at);
        // The way of the whole hand to the `i`th stroke, if that is over an octave.
        let leap = |i: usize, before: &Grip, own: &Grip| {
            let way = own.middle() - before.middle();
            (way.abs() > 2 * 12).then(|| (way.signum(), since(i)))
        };
        // Which way it has just leapt in a hurry.
        let hurried = |i: usize, before: &Grip, own: &Grip| {
            /// In seconds.
            const HURRY: f64 = 0.5;
            leap(i, before, own).filter(|l| l.1 < HURRY).map(|l| l.0)
        };
        let cost = |way: &[&Grip], own: &Grip| {
            /// More than what a leap costs, so that the motion stays.
            const MOTION: f64 = 6.5;
            const LEAP: f64 = 3.5;
            /// What a leap back again costs besides.
            const BACK: f64 = 3.0;
            const HIGHER: f64 = 2.0;
            const NO_THIRD: f64 = 2.5;
            let stroke = &strokes[way.len()];
            let before = way.last();
            if stroke.role != Role::Low && before.is_some_and(|b| b.low != own.low) {
                return f64::INFINITY;
            }
            let keys = &own.keys;
            let mut cost = 0.0;
            match stroke.role {
                Role::Upper { .. } => {
                    let middle = mean(keys.iter().map(|p| f64::from(*p)));
                    let around = stroke.around.unwrap_or(f64::from(own.low + 15));
                    cost += 0.12 * (middle - around).abs() + if has_third(way, own) { 0.0 } else { NO_THIRD };
                    // An octave of the low note adds no tone.
                    if keys.len() == 1 && (keys[0] - own.low) % 12 == 0 {
                        cost += 0.5;
                    }
                }
                Role::Low => {
                    if keys.len() > 1 && ![3, 4, 7].contains(&((keys[1] - keys[0]) % 12)) {
                        cost += 0.4;
                    }
                    if own.low > stroke.low {
                        cost += HIGHER;
                    }
                }
                Role::Again | Role::Walk(_) => {}
            }
            let Some(before) = before else { return cost };
            let earlier = &strokes[way.len() - 1];
            let is_wrong = match stroke.role {
                Role::Upper { rises: true } => keys[0] <= before.keys[0],
                Role::Upper { rises: false } | Role::Again => keys[0] >= before.keys[0],
                Role::Low => own.low > stroke.low && keys[0] >= before.keys[0],
                Role::Walk(_) => false,
            };
            cost += if is_wrong { MOTION } else { 0.0 };
            if stroke.role == Role::Low {
                cost += 0.2 * f64::from(((own.low - before.low).abs() - 7).max(0));
            }
            if let (Role::Upper { .. }, Role::Upper { .. }) = (stroke.role, earlier.role) {
                cost += 0.05 * f64::from((own.top() - before.top()).abs());
            }
            /// Nothing is faster for the costs.
            const SHORTEST: f64 = 0.12;
            let seconds = since(way.len()).max(SHORTEST);
            if leap(way.len(), before, own).is_some_and(|l| l.1 < 1.0) {
                cost += LEAP * (0.5 / seconds).min(3.0);
            }
            if let (Some(now), [.., last, _]) = (hurried(way.len(), before, own), way)
                && hurried(way.len() - 1, last, before) == Some(-now)
            {
                cost += BACK;
            }
            let width = own.top().max(before.top()) - keys[0].min(before.keys[0]);
            // No pianist has time for it.
            let is_too_far = width > 19 && seconds < 0.3;
            cost + 0.04 * f64::from((width - 12).max(0)) / seconds + if is_too_far { 4.0 } else { 0.0 }
        };
        let befores = std::iter::once(None).chain(strokes.iter().map(Some));
        let choices: Vec<_> = strokes.iter().zip(befores).map(|(s, b)| self.choices(s, b)).collect();
        let found = cheapest(&choices, cost, |way, own| {
            let leapt = way.last().and_then(|before| hurried(way.len(), before, own));
            (own.clone(), has_third(way, own), leapt)
        });
        found.into_iter().map(|g| g.keys).collect()
    }
}

/// The left hand that goes below this right hand. None if too little is known of the song to plan anything.
pub fn hand(
    song: &crate::session::Song,
    lead: &crate::lead::Lead<impl crate::lead::Loudness>,
    right: &[crate::note::Note],
) -> Option<Vec<crate::note::Note>> {
    /// A fuller chord changes what its neighbours find, and what they are compared with.
    const ROUNDS: usize = 10;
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
    const D: [i32; 3] = [2, 6, 9];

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
    fn a_low_note_is_not_alone_for_two_beats() {
        let bars = played(&lead(&[0.5, 0.5], &[(4, C)], &[0, 7]));
        for bar in &bars[..15] {
            let places = places(bar);
            assert!(places.windows(2).all(|w| w[1] - w[0] < 4 || w[0] != 0), "{places:?}");
        }
    }

    #[test]
    fn sections_side_by_side_with_another_tune_have_another_rhythm() {
        let mut lead = lead(&[0.5, 0.5], &[(4, C)], &[0, 3, 5]);
        assert_eq!(places(&played(&lead)[1]), places(&played(&lead)[9]));
        for n in lead.vocal.iter_mut().filter(|n| n.0 >= 32.0) {
            n.2 = [72, 79, 74, 67][n.0 as usize % 4];
        }
        let bars = played(&lead);
        assert_ne!(places(&bars[1]), places(&bars[9]));
    }

    #[test]
    fn the_motion_of_a_section_is_the_same_each_time() {
        let bars = played(&lead(&[0.5, 0.5], &[(4, C), (4, F)], &[0, 2, 3, 5, 6]));
        let motion = |bar: &std::collections::BTreeMap<i32, Vec<i32>>| -> Vec<std::cmp::Ordering> {
            let lowest: Vec<i32> = bar.values().map(|grip| grip[0]).collect();
            lowest.windows(2).map(|w| w[1].cmp(&w[0])).collect()
        };
        for bar in &bars[..7] {
            assert_eq!(motion(bar), motion(&bars[0]), "{bars:?}");
        }
    }

    #[test]
    fn the_bass_of_a_chord_waits_for_the_next_stroke_if_it_is_near() {
        let mut lead = lead(&[0.5, 0.5], &[(4, C)], &[0, 3, 5]);
        let own = lead.chords.iter().position(|c| c.start == 8.0).unwrap();
        lead.chords[own].end = 9.0;
        lead.chords.insert(
            own + 1,
            crate::lead::ChordSpan {
                start: 9.0,
                end: 12.0,
                tones: F.to_vec(),
                bass: F[0],
            },
        );
        let bar = played(&lead).swap_remove(2);
        assert!(!bar.contains_key(&2) && bar[&3][0] % 12 == 5, "{bar:?}");
    }

    #[test]
    fn a_phrase_that_goes_on_leads_to_the_next_bass() {
        let bars = played(&lead(&[0.5, 0.5], &[(4, C), (4, G)], &[0, 3, 5]));
        let (step, next) = (bars[7][&6][0], bars[8][&0][0]);
        assert!([1, 2].contains(&(step - next).abs()), "{bars:?}");
    }

    #[test]
    fn the_step_to_the_next_bass_is_in_the_key_of_its_bar() {
        let lead = lead(&[0.5], &[(4, C), (4, G), (4, A), (4, F)], &[0, 2, 4, 6]);
        let song = crate::build::from_lead("", &lead, true).unwrap();
        let right = tune(&song);
        let mut planner = super::Planner::new(&song, &lead, &right).unwrap();
        let mut steps = |sharps| {
            planner.keys.fill(sharps);
            let stroke = super::Stroke {
                at: 30,
                next: 32,
                role: super::Role::Walk(48),
                low: 41,
                tones: 1,
                around: None,
                stays_low: false,
                is_bare: false,
            };
            planner.grips(&stroke, 41, None)
        };
        assert_eq!(steps(0), [[47]]);
        assert_eq!(steps(-1), [[46]]);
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
            [2, 6].map(|at| strokes.iter().find(|s| s.at == at).unwrap().around.unwrap())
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

    /// Each stroke with what the hand could take there, and what it takes.
    type Found = (super::Stroke, Vec<super::Grip>, Vec<i32>);

    fn found(lead: &crate::lead::Lead) -> Vec<Found> {
        with(lead, |p| {
            let (strokes, _) = p.strokes(&p.phrases(), 5.0);
            let keys = p.keys(&strokes);
            let before = |i: usize| i.checked_sub(1).map(|i| &strokes[i]);
            let choices: Vec<_> = (0..strokes.len()).map(|i| p.choices(&strokes[i], before(i))).collect();
            let all = strokes.into_iter().zip(choices).zip(keys);
            all.map(|((stroke, choices), keys)| (stroke, choices, keys)).collect()
        })
    }

    /// The same song faster.
    fn paced(mut lead: crate::lead::Lead, pace: f64) -> crate::lead::Lead {
        for n in &mut lead.vocal {
            (n.0, n.1) = (n.0 * pace, n.1 * pace);
        }
        for c in &mut lead.chords {
            (c.start, c.end) = (c.start * pace, c.end * pace);
        }
        for n in &mut lead.band.bass {
            (n.onset, n.offset) = (n.onset * pace, n.offset * pace);
        }
        for s in &mut lead.sections {
            (s.0, s.1) = (s.0 * pace, s.1 * pace);
        }
        let times = [&mut lead.beats, &mut lead.downbeats, &mut lead.bass_onsets];
        times.into_iter().flatten().for_each(|t| *t *= pace);
        lead
    }

    #[test]
    fn the_hand_hardly_leaps_in_a_hurry() {
        let leaps = |pace: f64| {
            let mut lead = lead(&[0.5, 0.5], &[(4, C), (4, F)], &[0, 1, 2, 3, 4, 5, 6, 7]);
            // The band does.
            for n in &mut lead.band.bass {
                n.pitch = if n.onset.fract() == 0.0 { 41 } else { 76 };
            }
            let found = found(&paced(lead, pace));
            let middles: Vec<i32> = found.iter().map(|f| f.2[0] + f.2[f.2.len() - 1]).collect();
            middles.windows(2).filter(|w| (w[1] - w[0]).abs() > 24).count()
        };
        let (slow, fast) = (leaps(1.0), leaps(0.5));
        assert!(4 * fast < 3 * slow, "{fast} {slow}");
    }

    #[test]
    fn a_loud_bar_begins_with_its_low_note_if_there_is_time() {
        let offers = |loudness: f64, pace: f64| {
            let lead = lead(&[loudness, 0.5, 0.5, 0.5], &[(4, D)], &[0, 3, 5, 7]);
            let found = found(&paced(lead, pace));
            let (stroke, choices, _) = found.iter().find(|f| f.0.at == 8).unwrap();
            choices.iter().any(|g| g.low > stroke.low)
        };
        assert!(!offers(0.9, 1.0));
        assert!(offers(0.1, 1.0));
        assert!(offers(0.9, 0.4));
    }

    #[test]
    fn what_follows_a_low_note_lies_over_the_octave_that_was_taken() {
        let lead = lead(&[0.1, 0.1], &[(2, D), (2, G)], &[0, 1, 2, 3, 4, 5, 6, 7]);
        let (mut low, mut is_higher) = (0, false);
        for (stroke, _, keys) in found(&paced(lead, 0.4)) {
            match stroke.role {
                super::Role::Low => low = keys[0],
                super::Role::Upper { .. } => assert!(keys[0] >= low + 5, "{keys:?} over {low}"),
                _ => {}
            }
            is_higher |= low > stroke.low;
        }
        assert!(is_higher, "no low note was taken higher");
    }

    #[test]
    fn a_second_low_stroke_has_something_above_it() {
        // Chords of two bars, and then of one beat each, so that the second beat is always a low one.
        let mut lead = lead(&[0.5; 4], &[(1, D), (1, A), (1, F), (1, G)], &[0, 2, 4, 5, 6]);
        for c in lead.chords.iter_mut().filter(|c| (8.0..16.0).contains(&c.start)) {
            (c.tones, c.bass) = (D.to_vec(), D[0]);
        }
        let found = found(&lead);
        let second = |bar: i32| &found.iter().find(|f| f.0.at == 8 * bar + 2).unwrap().2;
        // The same chord goes on above its low note.
        let low = found.iter().find(|f| f.0.at == 24).unwrap().2[0];
        assert!(second(3).iter().all(|p| p - low >= 7), "{:?} over {low}", second(3));
        assert_eq!(second(3).len(), 2);
        // A new one has its own.
        let keys = second(5);
        assert_eq!((keys.len(), keys[0] % 12), (2, A[0]));
        assert!((7..12).contains(&(keys[1] - keys[0])), "{keys:?}");
    }

    #[test]
    fn two_upper_tones_far_down_are_a_fifth_apart() {
        const B_FLAT: [i32; 3] = [10, 2, 5];
        let found = found(&lead(&[0.9, 0.5, 0.5], &[(4, B_FLAT)], &[0, 2, 3, 5]));
        let is_upper = |s: &super::Stroke| matches!(s.role, super::Role::Upper { .. });
        let pairs = found.iter().filter(|f| is_upper(&f.0)).flat_map(|f| &f.1);
        let pairs: Vec<&Vec<i32>> = pairs.map(|g| &g.keys).filter(|k| k.len() == 2).collect();
        assert!(!pairs.is_empty());
        assert!(pairs.iter().all(|k| k[0] >= 48 || k[1] - k[0] >= 7), "{pairs:?}");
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
