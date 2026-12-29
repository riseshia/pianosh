//! Make a song more comfortable to play without thinning it: wide grips and hurried leaps are what makes it hard, not
//! the number of notes under a resting hand.
//!
//! Hard places are only where to look. What is changed is a figure, everywhere it is played, because one odd place in a
//! repeated figure sounds like a mistake.

const OCTAVE: i32 = 12;
/// The part of a hand's attacks that is worth changing.
const HARDEST: f64 = 0.1;
/// How much easier the surroundings have to become. Less is not felt.
const WORTH: f64 = 0.85;
const LOWEST: i32 = 33;
/// Above this a bass does not carry a song any more.
const HIGHEST_BASS: i32 = 55;
/// Bars of a figure that are tried. The others are played alike.
const TRIED: usize = 12;
const PASSES: usize = 2;

/// For whom a song is made easier.
#[derive(Clone, Copy)]
pub struct Player {
    pub reach: crate::hand::Reach,
    pub seconds_per_beat: f64,
}

type Group = (i32, Vec<crate::note::Note>);

impl Player {
    fn strains(&self, groups: &[Group], hand: crate::note::Hand) -> Vec<f64> {
        let attacks: Vec<_> = groups
            .iter()
            // Left out a moment ago.
            .filter(|(_, g)| !g.is_empty())
            .map(|(s, g)| crate::hand::Attack {
                time: f64::from(*s) * self.seconds_per_beat / f64::from(crate::note::TICKS),
                end: 0.0,
                pitches: g.iter().map(|n| n.pitch).collect(),
            })
            .collect();
        crate::hand::play(&attacks, hand, self.reach)
            .iter()
            .map(crate::hand::Strain::total)
            .collect()
    }

    /// The strain of all attacks, and of the worst.
    fn effort(&self, groups: &[Group], hand: crate::note::Hand) -> (f64, f64) {
        let strains = self.strains(groups, hand);
        (
            crate::sum::sum(strains.iter().copied()),
            strains.into_iter().fold(0.0, f64::max),
        )
    }

    /// What is left of a grip that is too wide, without tones from its lower or its upper end.
    fn narrowed(
        &self,
        group: &[crate::note::Note],
        keep_low: bool,
        sung: &crate::arrange::NoteKeys,
    ) -> Vec<crate::note::Note> {
        let mut left = group.to_vec();
        while f64::from(left[left.len() - 1].pitch - left[0].pitch) > self.reach.0.min(f64::from(OCTAVE + 4)) {
            let free = |n: &crate::note::Note| !sung.contains(&crate::arrange::key(n));
            let last = left.len() - 1;
            let gone = match (free(&left[0]), free(&left[last])) {
                (true, true) if keep_low => last,
                (true, _) => 0,
                (false, true) => last,
                (false, false) => break,
            };
            left.remove(gone);
        }
        left
    }
}

/// One bar of a hand, or what it plays under one chord.
struct Unit {
    /// Its attacks, as places in the list of all.
    first: usize,
    stop: usize,
    start: i32,
}

fn units(groups: &[Group], starts: &[i32]) -> Vec<Unit> {
    starts
        .iter()
        .enumerate()
        .map(|(i, &start)| {
            let end = starts.get(i + 1).copied().unwrap_or(i32::MAX);
            Unit {
                first: groups.partition_point(|(s, _)| *s < start),
                stop: groups.partition_point(|(s, _)| *s < end),
                start,
            }
        })
        .filter(|u| u.first < u.stop)
        .collect()
}

/// Attacks that belong to the hardest of a hand, hardest first.
fn hardest(strains: &[f64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..strains.len()).filter(|i| strains[*i] > 1.0).collect();
    order.sort_by(|a, b| strains[*b].total_cmp(&strains[*a]));
    order.truncate((strains.len() as f64 * HARDEST).ceil() as usize);
    order
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    /// The upper tones of a chord go under its lowest.
    Fold,
    Lower,
    Drop,
}

/// An attack of the left hand after the edit, or None where the edit is not possible. An empty one is left out.
fn edited(group: &[crate::note::Note], edit: Edit, bass: i32, bar: i32) -> Option<Vec<crate::note::Note>> {
    let mut group = group.to_vec();
    match edit {
        Edit::Fold => {
            let mut top = group.pop().filter(|_| !group.is_empty())?;
            top.pitch -= OCTAVE;
            if top.pitch <= bass + 2 || group.iter().any(|n| n.pitch == top.pitch) {
                return None;
            }
            group.insert(0, top);
        }
        Edit::Lower => {
            group.iter_mut().for_each(|n| n.pitch -= OCTAVE);
            if group[0].pitch <= bass + 2 {
                return None;
            }
        }
        Edit::Drop => {
            // On the beat it would be missed.
            if (group[0].start - bar) % crate::note::TICKS == 0 {
                return None;
            }
            group.clear();
        }
    }
    Some(group)
}

/// Change figures of the left hand around its hardest places, in all bars of the same rhythm alike.
fn change_figures(
    player: &Player,
    groups: &mut Vec<Group>,
    bars: &[crate::note::Bar],
    sung: &crate::arrange::NoteKeys,
) {
    let hand = crate::note::Hand::Left;
    let starts: Vec<i32> = bars.iter().map(|b| b.start).collect();
    // Rhythms that have already lost a note.
    let mut thinned = std::collections::BTreeSet::<Vec<i32>>::new();
    for _ in 0..PASSES {
        let all = units(groups, &starts);
        let rhythm = |u: &Unit| -> Vec<i32> { groups[u.first..u.stop].iter().map(|(s, _)| s - u.start).collect() };
        let rhythms: Vec<Vec<i32>> = all.iter().map(rhythm).collect();
        let mut targets: Vec<(usize, usize)> = vec![];
        for i in hardest(&player.strains(groups, hand)) {
            // A leap has two ends.
            for i in [Some(i), i.checked_sub(1)].into_iter().flatten() {
                let Some(u) = all.iter().position(|u| (u.first..u.stop).contains(&i)) else {
                    continue;
                };
                let first = rhythms.iter().position(|r| *r == rhythms[u]).unwrap_or(u);
                let target = (first, i - all[u].first);
                if target.1 > 0 && !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }
        let mut changed_rhythms = std::collections::BTreeSet::new();
        for (figure, at) in targets {
            if changed_rhythms.contains(&figure) {
                continue;
            }
            let same: Vec<&Unit> = all
                .iter()
                .zip(&rhythms)
                .filter(|(_, r)| **r == rhythms[figure])
                .map(|(u, _)| u)
                .collect();
            let result = |u: &Unit, edit: Edit| -> Option<Vec<crate::note::Note>> {
                let group = &groups[u.first + at].1;
                if group.iter().any(|n| sung.contains(&crate::arrange::key(n))) {
                    return None;
                }
                let bass = groups[u.first..u.first + at].iter().map(|(_, g)| g[0].pitch).min()?;
                edited(group, edit, bass, u.start)
            };
            let mut best: Option<(f64, Edit)> = None;
            for edit in [Edit::Fold, Edit::Lower, Edit::Drop] {
                if edit == Edit::Drop && (rhythms[figure].len() < 6 || thinned.contains(&rhythms[figure])) {
                    continue;
                }
                if 4 * same.iter().filter(|u| result(u, edit).is_some()).count() < 3 * same.len() {
                    continue;
                }
                let (mut before, mut after, mut worse) = (0.0, 0.0, false);
                for u in same.iter().step_by(same.len().div_ceil(TRIED)) {
                    let (from, to) = (u.first.saturating_sub(2), (u.stop + 2).min(groups.len()));
                    let mut around = groups[from..to].to_vec();
                    let was = player.effort(&around, hand);
                    if let Some(group) = result(u, edit) {
                        around[u.first + at - from].1 = group;
                    }
                    let is = player.effort(&around, hand);
                    before += was.0;
                    // Fewer attacks are not the point.
                    after += is.0 + if edit == Edit::Drop { 1.0 } else { 0.0 };
                    worse |= is.1 > was.1 + 0.5;
                }
                if !worse && after < WORTH * before && best.is_none_or(|(least, _)| after < least) {
                    best = Some((after, edit));
                }
            }
            let Some((_, edit)) = best else { continue };
            let results: Vec<(usize, Vec<crate::note::Note>)> = same
                .iter()
                .filter_map(|u| Some((u.first + at, result(u, edit)?)))
                .collect();
            if edit == Edit::Drop {
                thinned.insert(
                    rhythms[figure]
                        .iter()
                        .copied()
                        .enumerate()
                        .filter(|(i, _)| *i != at)
                        .map(|(_, s)| s)
                        .collect(),
                );
            }
            for (i, mut group) in results {
                if group.is_empty() {
                    // The note before rings on instead.
                    let end = groups[i]
                        .1
                        .iter()
                        .map(|n| n.start + n.duration)
                        .max()
                        .unwrap_or_default();
                    for n in &mut groups[i - 1].1 {
                        n.duration = n.duration.max(end - n.start);
                    }
                }
                group.sort_by_key(|n| n.pitch);
                groups[i].1 = group;
            }
            changed_rhythms.insert(figure);
        }
        groups.retain(|(_, g)| !g.is_empty());
        if changed_rhythms.is_empty() {
            break;
        }
    }
}

/// An eighth. Within it there is no time to look for the next keys.
const QUICK: i32 = crate::note::TICKS / 2;

/// Lighten the grips that the right hand has to leap to or from in a hurry, wherever the same leap is played.
fn lighten_leaps(player: &Player, groups: &mut [Group], left: &[crate::note::Note], sung: &crate::arrange::NoteKeys) {
    let hand = crate::note::Hand::Right;
    let pitches = |g: &Group| -> Vec<i32> { g.1.iter().map(|n| n.pitch).collect() };
    let flagged: std::collections::BTreeSet<usize> = hardest(&player.strains(groups, hand)).into_iter().collect();
    let mut same = std::collections::BTreeMap::<_, Vec<usize>>::new();
    for i in (1..groups.len()).filter(|&i| groups[i].0 - groups[i - 1].0 <= QUICK) {
        let gap = groups[i].0 - groups[i - 1].0;
        same.entry((gap, pitches(&groups[i - 1]), pitches(&groups[i])))
            .or_default()
            .push(i);
    }
    let free = |n: &crate::note::Note| !sung.contains(&crate::arrange::key(n));
    for all in same.into_values().filter(|all| all.iter().any(|i| flagged.contains(i))) {
        // Either end of the leap may give way: its lowest tone, or all of it an octave nearer.
        let mut options: Vec<(usize, i32)> = vec![];
        for end in [0, 1] {
            let ready = |test: &dyn Fn(&Group) -> bool| all.iter().all(|&i| test(&groups[i - 1 + end]));
            if ready(&|(_, g)| g.iter().all(free)) {
                options.extend([(end, OCTAVE), (end, -OCTAVE)]);
            }
            if ready(&|(_, g)| g.len() > 1 && free(&g[0])) {
                options.push((end, 0));
            }
        }
        let changed = |group: &Group, shift: i32| -> Option<Group> {
            let mut group = group.clone();
            if shift == 0 {
                if group.1.len() < 2 {
                    return None;
                }
                group.1.remove(0);
                return Some(group);
            }
            let end = group.1.iter().map(|n| n.start + n.duration).max()?;
            let below = left
                .iter()
                .filter(|n| n.start < end && n.start + n.duration > group.0)
                .map(|n| n.pitch)
                .max();
            group.1.iter_mut().for_each(|n| n.pitch += shift);
            (group.1[0].pitch > below.unwrap_or(0)).then_some(group)
        };
        let mut best: Option<(f64, usize, Vec<Group>)> = None;
        'option: for (end, shift) in options {
            let (mut before, mut after) = (0.0, 0.0);
            let mut result = vec![];
            for &i in &all {
                let Some(group) = changed(&groups[i - 1 + end], shift) else {
                    continue 'option;
                };
                let (from, to) = (i.saturating_sub(3), (i + 3).min(groups.len()));
                let mut around = groups[from..to].to_vec();
                before += player.effort(&around, hand).0;
                around[i - 1 + end - from] = group.clone();
                after += player.effort(&around, hand).0;
                result.push(group);
            }
            if after < WORTH * before && best.as_ref().is_none_or(|(least, ..)| after < *least) {
                best = Some((after, end, result));
            }
        }
        if let Some((_, end, result)) = best {
            for (i, group) in all.into_iter().zip(result) {
                groups[i - 1 + end] = group;
            }
        }
    }
}

/// Put whole figures of the left hand an octave higher or lower where that spares a leap.
fn move_figures(
    player: &Player,
    groups: &mut [Group],
    right: &[crate::note::Note],
    changes: &[i32],
    sung: &crate::arrange::NoteKeys,
) {
    let hand = crate::note::Hand::Left;
    let units = units(groups, changes);
    let flagged: std::collections::BTreeSet<usize> = hardest(&player.strains(groups, hand)).into_iter().collect();
    let mut same = std::collections::BTreeMap::<Vec<(i32, Vec<i32>)>, Vec<&Unit>>::new();
    for u in &units {
        let content = groups[u.first..u.stop]
            .iter()
            .map(|(s, g)| (s - u.start, g.iter().map(|n| n.pitch).collect()))
            .collect();
        same.entry(content).or_default().push(u);
    }
    let fits = |u: &Unit, shift: i32, groups: &[Group]| {
        groups[u.first..u.stop].iter().enumerate().all(|(i, (s, g))| {
            let end = g.iter().map(|n| n.start + n.duration).max().unwrap_or(*s);
            let above = right
                .iter()
                .filter(|n| n.start < end && n.start + n.duration > *s)
                .map(|n| n.pitch)
                .min()
                .unwrap_or(128);
            g.iter().all(|n| !sung.contains(&crate::arrange::key(n)))
                && g[0].pitch + shift >= LOWEST
                && g[g.len() - 1].pitch + shift < above
                && (i > 0 || shift < 0 || g[0].pitch + shift <= HIGHEST_BASS)
        })
    };
    for all in same.into_values() {
        // The leap to a figure may as well be spared by moving the one before it.
        if !all.iter().any(|u| flagged.range(u.first..=u.stop).next().is_some()) {
            continue;
        }
        let mut best: Option<(f64, i32)> = None;
        for shift in [OCTAVE, -OCTAVE] {
            if !all.iter().all(|u| fits(u, shift, groups)) {
                continue;
            }
            let (mut before, mut after) = (0.0, 0.0);
            for u in all.iter().step_by(all.len().div_ceil(TRIED)) {
                let (from, to) = (u.first.saturating_sub(2), (u.stop + 2).min(groups.len()));
                let mut around = groups[from..to].to_vec();
                before += player.effort(&around, hand).0;
                for (_, g) in &mut around[u.first - from..u.stop - from] {
                    g.iter_mut().for_each(|n| n.pitch += shift);
                }
                after += player.effort(&around, hand).0;
            }
            if after < WORTH * before && best.is_none_or(|(least, _)| after < least) {
                best = Some((after, shift));
            }
        }
        let Some((_, shift)) = best else { continue };
        for u in all {
            for (_, g) in &mut groups[u.first..u.stop] {
                g.iter_mut().for_each(|n| n.pitch += shift);
            }
        }
    }
}

pub fn ease(
    player: &Player,
    right: &[crate::note::Note],
    left: &[crate::note::Note],
    bars: &[crate::note::Bar],
    sung: &[crate::note::Note],
) -> crate::arrange::HandPair {
    let sung = &sung.iter().map(crate::arrange::key).collect();
    let flat = |groups: Vec<Group>| groups.into_iter().flat_map(|(_, g)| g).collect::<Vec<_>>();
    // The tune is on top, and the bass carries the song.
    let narrow = |notes: &[crate::note::Note], keep_low: bool| -> Vec<Group> {
        crate::note::group_by_start(notes)
            .into_iter()
            .map(|(s, g)| (s, player.narrowed(&g, keep_low, sung)))
            .collect()
    };
    let mut above = narrow(right, false);
    lighten_leaps(player, &mut above, left, sung);
    let right = flat(above);
    let mut below = narrow(left, true);
    change_figures(player, &mut below, bars, sung);
    let mut changes: Vec<i32> = bars
        .iter()
        .flat_map(|&bar| {
            let found = crate::restyle::harmony(&right, left, bar);
            std::iter::once(bar.start).chain(found.into_iter().map(|c| c.start))
        })
        .collect();
    changes.sort_unstable();
    changes.dedup();
    move_figures(player, &mut below, &right, &changes, sung);
    crate::arrange::separate_hands(right, flat(below))
}

/// The lowest line of the left hand alone, one note for each chord.
pub fn bass_line(
    right: &[crate::note::Note],
    left: &[crate::note::Note],
    bars: &[crate::note::Bar],
    sung: &crate::arrange::NoteKeys,
) -> Vec<crate::note::Note> {
    let mut result: Vec<crate::note::Note> = vec![];
    let mut last = None::<i32>;
    for &bar in bars {
        let own = crate::restyle::in_bar(left, bar);
        let Some(first) = own.iter().map(|n| n.start).min() else {
            continue;
        };
        let above = crate::restyle::in_bar(right, bar);
        if crate::restyle::tune_is_below(&above, &own, sung) {
            last = own.last().map(|n| n.pitch);
            result.extend(own);
            continue;
        }
        let velocity =
            (f64::from(own.iter().map(|n| n.velocity).sum::<i32>()) / own.len() as f64).round_ties_even() as i32;
        let mut before = None;
        for change in crate::restyle::harmony(right, left, bar) {
            if change.end <= first {
                continue;
            }
            let tone = real_bass(&change, left);
            // The rest of a chord over its bass may look like another chord.
            if before.is_some() && (before == Some(tone) || !has_own_bass(&change, &own)) {
                let n = result.last_mut().unwrap();
                n.duration = change.end - n.start;
                continue;
            }
            before = Some(tone);
            let ceiling = right
                .iter()
                .filter(|n| n.start < change.end && n.start + n.duration > change.start)
                .map(|n| n.pitch - 1)
                .min()
                .unwrap_or(127);
            let near = last.unwrap_or(43);
            let pitch = (36..=52)
                .filter(|p| p % 12 == tone && *p <= ceiling)
                .min_by_key(|p| ((p - near).abs().max(7), *p))
                .unwrap_or(24 + tone);
            last = Some(pitch);
            result.push(crate::note::Note {
                start: change.start,
                duration: change.end - change.start,
                pitch,
                velocity,
                onset: 0.0,
            });
        }
    }
    result
}

/// Whether a new bass is struck with the chord, rather than only more of the hand's chord above the last one.
fn has_own_bass(change: &crate::restyle::Change, own: &[crate::note::Note]) -> bool {
    let struck: Vec<i32> = own
        .iter()
        .filter(|n| n.start == change.start)
        .map(|n| n.pitch)
        .collect();
    let Some(lowest) = struck.iter().min() else {
        return false;
    };
    let earlier = own.iter().filter(|n| n.start < change.start).map(|n| n.pitch).min();
    struck.iter().all(|p| (p - lowest) % OCTAVE == 0) || earlier.is_none_or(|p| *lowest <= p)
}

/// The root, or another tone if the song really stands on it.
fn real_bass(change: &crate::restyle::Change, left: &[crate::note::Note]) -> i32 {
    let root = change.chord[0];
    if change.bass == root {
        return root;
    }
    let held: i32 = left
        .iter()
        .filter(|n| n.pitch % 12 == change.bass)
        .map(|n| (n.start + n.duration).min(change.end) - n.start.max(change.start))
        .filter(|ticks| *ticks > 0)
        .sum();
    if held >= crate::note::TICKS { change.bass } else { root }
}
