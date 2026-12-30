//! Make a song easier for a hand and keep what it is known by: the tune, the rhythm, the harmony and the bass.
//!
//! Hard places are only where to look. What is changed is a figure, everywhere it is played, because one odd place in a
//! repeated figure sounds like a mistake. Of the changes that help, the one that is heard least is made, and a note is
//! left out only where nothing else helps.

const OCTAVE: i32 = 12;
/// A change has to bring the effort above the aim down to this share. Less of a difference is not felt.
const WORTH: f64 = 0.7;
/// Where a change brings it down to this share, one that is heard more is not needed.
const SOLVED: f64 = 0.15;
const LOWEST: i32 = 33;
/// Above this a bass does not carry a song any more.
const HIGHEST_BASS: i32 = 55;
/// Bars of a figure that are tried. The others are played alike.
const TRIED: usize = 12;
/// A figure has several hard places, and each time one of them is changed.
const PASSES: usize = 12;

/// For whom a song is made easier.
#[derive(Clone, Copy)]
pub struct Player {
    pub size: crate::hand::Size,
    pub seconds_per_beat: f64,
    /// The effort to stay below where that is possible, as in `playing::Effort`.
    pub aim: f64,
}

/// The effort to stay below for a version that is a little easier than a song that takes this effort.
///
/// Whoever asks for it wants it easier than the song is, so a fixed aim would do nothing for most songs. Below the
/// range even octaves have to go, and above it a song is still hard.
pub fn a_little_below(effort: f64) -> f64 {
    (effort - 0.1).clamp(0.6, 0.75)
}

/// The efforts to stay below for a version that is clearly easier than the one a little below the song, in the order to
/// try them. A low aim costs rhythm, and in most songs it brings no more ease, so it is only for where the first ones
/// make no difference.
pub const CLEARLY_BELOW: [f64; 3] = [0.6, 0.55, 0.5];
/// Less of a difference in effort between two versions is not worth a choice.
pub const STEP: f64 = 0.025;

/// Chords up to a sixth lie in the hand unless the aim is low. Taking them apart would cost the harmony and spare nothing.
const RESTING: f64 = 0.62;
const ABOVE_AIM: f64 = 0.05;

type Group = (i32, Vec<crate::note::Note>);

/// The effort above the aim, of all attacks together, and that of the hardest attack.
#[derive(Clone, Copy, Default)]
struct Load {
    over: f64,
    most: f64,
}

impl std::ops::AddAssign for Load {
    fn add_assign(&mut self, other: Self) {
        self.over += other.over;
        self.most = self.most.max(other.most);
    }
}

impl Load {
    fn is_worth(self, before: Self) -> bool {
        self.over < WORTH * before.over && self.most <= before.most + 0.02
    }
}

impl Player {
    /// How far each attack is above the aim, and its effort.
    fn efforts(&self, groups: &[Group], hand: crate::note::Hand) -> Vec<(f64, f64)> {
        let seconds = self.seconds_per_beat / f64::from(crate::note::TICKS);
        let attacks: Vec<_> = groups
            .iter()
            // Left out a moment ago.
            .filter(|(_, g)| !g.is_empty())
            .map(|(s, g)| crate::hand::Attack {
                time: f64::from(*s) * seconds,
                end: f64::from(g.iter().map(|n| n.start + n.duration).max().unwrap_or(*s)) * seconds,
                pitches: g.iter().map(|n| n.pitch).collect(),
            })
            .collect();
        crate::playing::play(&attacks, hand, self.size)
            .iter()
            .map(|g| {
                let hurry = g.effort.movement.max(g.effort.repetition) - self.aim;
                let over = hurry.max(g.effort.joints - self.aim.max(RESTING.min(self.aim + ABOVE_AIM)));
                (over.max(0.0), g.effort.most())
            })
            .collect()
    }

    fn load(&self, groups: &[Group], hand: crate::note::Hand) -> Load {
        let efforts = self.efforts(groups, hand);
        Load {
            over: crate::sum::sum(efforts.iter().map(|e| e.0)),
            most: efforts.iter().map(|e| e.1).fold(0.0, f64::max),
        }
    }

    /// Attacks above the aim, hardest first.
    fn hard(&self, groups: &[Group], hand: crate::note::Hand) -> Vec<usize> {
        let efforts = self.efforts(groups, hand);
        let mut order: Vec<usize> = (0..efforts.len()).filter(|i| efforts[*i].0 > 0.0).collect();
        order.sort_by(|a, b| efforts[*b].0.total_cmp(&efforts[*a].0));
        order
    }

    /// What is left of a grip that is too wide, without tones from its lower or its upper end.
    fn narrowed(
        &self,
        group: &[crate::note::Note],
        hand: crate::note::Hand,
        sung: &crate::arrange::NoteKeys,
    ) -> Vec<crate::note::Note> {
        let mut left = group.to_vec();
        while self.efforts(&[(left[0].start, left.clone())], hand)[0].0 > 0.0 {
            let free = |n: &crate::note::Note| !sung.contains(&crate::arrange::key(n));
            let last = left.len() - 1;
            // The tune is on top, and the bass carries the song.
            let gone = match (free(&left[0]), free(&left[last])) {
                _ if last == 0 => break,
                (true, true) if hand == crate::note::Hand::Left => last,
                (true, _) => 0,
                (false, true) => last,
                (false, false) => break,
            };
            left.remove(gone);
        }
        left
    }
}

/// Leaves out what a hand cannot reach from the rest of a chord.
pub fn within_reach(
    notes: &[crate::note::Note],
    hand: crate::note::Hand,
    size: crate::hand::Size,
    sung: &crate::arrange::NoteKeys,
) -> Vec<crate::note::Note> {
    let player = Player {
        size,
        // A chord by itself takes no time.
        seconds_per_beat: 1.0,
        aim: crate::pose::REACHED,
    };
    let groups = crate::note::group_by_start(notes).into_iter();
    groups
        .flat_map(|(_, group)| player.narrowed(&group, hand, sung))
        .collect()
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

/// Changes of attacks that follow each other, from what is hardly heard to what is missed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edit {
    /// Without the upper end of an octave.
    Single,
    /// The outer tones on the beat and an inner one after it, instead of the same chord twice.
    Alternate,
    /// The lower tones on the beat and the upper after it.
    Rock,
    /// The upper tones of a chord go under its lowest.
    Fold,
    Lower,
    /// The first attack rings on instead of the second.
    Hold,
}

const EDITS: [Edit; 6] = [
    Edit::Single,
    Edit::Alternate,
    Edit::Rock,
    Edit::Fold,
    Edit::Lower,
    Edit::Hold,
];

/// Two attacks of the left hand after the edit, or None where it is not possible. An empty one is left out.
fn edited(
    pair: [&[crate::note::Note]; 2],
    edit: Edit,
    // The lowest pitch of the bar, and all pitch classes of the chord.
    bass: i32,
    tones: &std::collections::BTreeSet<i32>,
) -> Option<[Vec<crate::note::Note>; 2]> {
    let [mut first, mut second] = pair.map(<[_]>::to_vec);
    let on_beat = |g: &[crate::note::Note]| g[0].start % crate::note::TICKS == 0;
    // Where both or none are on the beat, the first is the heavier.
    let second_is_strong = on_beat(&second) && !on_beat(&first);
    match edit {
        Edit::Single => {
            let is_octave = |g: &[crate::note::Note]| g.len() == 2 && g[1].pitch - g[0].pitch == OCTAVE;
            if !is_octave(&first) && !is_octave(&second) {
                return None;
            }
            for group in [&mut first, &mut second] {
                if is_octave(group) {
                    group.truncate(1);
                }
            }
        }
        Edit::Alternate => {
            let (strong, weak) = if second_is_strong {
                (&mut second, &mut first)
            } else {
                (&mut first, &mut second)
            };
            let (low, high) = (weak[0].pitch, weak[weak.len() - 1].pitch);
            let inner = if weak.len() > 2 {
                weak[weak.len() / 2].pitch
            } else {
                // A tone of the chord in the gap. Next to the outer ones it would be no rest for their fingers.
                let middle = (low + high) / 2;
                (low + 3..=high - 3)
                    .filter(|p| tones.contains(&p.rem_euclid(OCTAVE)))
                    .min_by_key(|p| (p - middle).abs())
                    .unwrap_or(high)
            };
            if weak.len() < 2 {
                return None;
            }
            weak.truncate(1);
            weak[0].pitch = inner;
            strong.retain(|n| n.pitch != inner);
            if strong.is_empty() {
                return None;
            }
        }
        Edit::Rock => {
            if first.len() < 2 || second.len() < 2 {
                return None;
            }
            let (strong, weak) = if second_is_strong {
                (&mut second, &mut first)
            } else {
                (&mut first, &mut second)
            };
            strong.truncate(strong.len() / 2);
            weak.drain(..weak.len() / 2);
        }
        Edit::Fold => {
            let mut top = second.pop().filter(|_| !second.is_empty())?;
            top.pitch -= OCTAVE;
            if top.pitch <= bass + 2 || second.iter().any(|n| n.pitch == top.pitch) {
                return None;
            }
            second.insert(0, top);
        }
        Edit::Lower => {
            second.iter_mut().for_each(|n| n.pitch -= OCTAVE);
            if second[0].pitch <= bass + 2 {
                return None;
            }
        }
        Edit::Hold => {
            // On the beat it would be missed.
            if on_beat(&second) {
                return None;
            }
            second.clear();
        }
    }
    Some([first, second])
}

/// Change figures of the left hand around its hard places, in all bars of the same rhythm alike.
fn change_figures(
    player: &Player,
    groups: &mut Vec<Group>,
    bars: &[crate::note::Bar],
    sung: &crate::arrange::NoteKeys,
) {
    let hand = crate::note::Hand::Left;
    let starts: Vec<i32> = bars.iter().map(|b| b.start).collect();
    for _ in 0..PASSES {
        let all = units(groups, &starts);
        let rhythm = |u: &Unit| -> Vec<i32> { groups[u.first..u.stop].iter().map(|(s, _)| s - u.start).collect() };
        let rhythms: Vec<Vec<i32>> = all.iter().map(rhythm).collect();
        let mut targets: Vec<(usize, usize)> = vec![];
        for i in player.hard(groups, hand) {
            // It takes two attacks to be hard, and the next one may as well be the one that gives way.
            for i in [i, i + 1] {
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
        let mut changed = std::collections::BTreeSet::new();
        for (figure, at) in targets {
            if changed.contains(&figure) {
                continue;
            }
            let same: Vec<&Unit> = all
                .iter()
                .zip(&rhythms)
                .filter(|(_, r)| **r == rhythms[figure])
                .map(|(u, _)| u)
                .collect();
            // The attacks of a bar after the edit, or None where nothing changes.
            let result = |u: &Unit, (edit, is_run): (Edit, bool)| -> Option<Vec<Group>> {
                let mut own = groups[u.first..u.stop].to_vec();
                let mut is_changed = false;
                let places = if is_run { 1..own.len() } else { at..at + 1 };
                for i in places {
                    // In a run, only what is struck again at once.
                    if is_run && (own[i].0 - own[i - 1].0 > QUICK || own[i].0 % crate::note::TICKS == 0) {
                        continue;
                    }
                    let pair = [&own[i - 1].1[..], &own[i].1[..]];
                    if pair.iter().any(|g| g.is_empty())
                        || pair.concat().iter().any(|n| sung.contains(&crate::arrange::key(n)))
                    {
                        continue;
                    }
                    let written = &groups[u.first..u.stop];
                    let bass = written[..i].iter().map(|(_, g)| g[0].pitch).min()?;
                    let around = written.iter().take(i + 2).skip(i.saturating_sub(2));
                    let tones = around
                        .flat_map(|(_, g)| g)
                        .map(|n| n.pitch.rem_euclid(OCTAVE))
                        .collect();
                    let Some([mut first, mut second]) = edited(pair, edit, bass, &tones) else {
                        continue;
                    };
                    // The first note of a bar carries it.
                    if i == 1 && first.iter().all(|n| n.pitch != pair[0][0].pitch) {
                        continue;
                    }
                    if second.is_empty() {
                        let end = pair[1].iter().map(|n| n.start + n.duration).max();
                        for n in &mut first {
                            n.duration = n.duration.max(end.unwrap_or_default() - n.start);
                        }
                    }
                    first.sort_by_key(|n| n.pitch);
                    second.sort_by_key(|n| n.pitch);
                    own[i - 1].1 = first;
                    own[i].1 = second;
                    is_changed = true;
                }
                is_changed.then_some(own)
            };
            let options = EDITS
                .into_iter()
                .flat_map(|edit| [(edit, false), (edit, true)])
                // A whole bar without its offbeats would be another rhythm.
                .filter(|option| *option != (Edit::Hold, true));
            let mut best: Option<(f64, (Edit, bool))> = None;
            for edit in options {
                if 4 * same.iter().filter(|u| result(u, edit).is_some()).count() < 3 * same.len() {
                    continue;
                }
                let (mut before, mut after) = (Load::default(), Load::default());
                for u in same.iter().step_by(same.len().div_ceil(TRIED)) {
                    let (from, to) = (u.first.saturating_sub(3), (u.stop + 3).min(groups.len()));
                    let mut around = groups[from..to].to_vec();
                    before += player.load(&around, hand);
                    if let Some(own) = result(u, edit) {
                        around.splice(u.first - from..u.stop - from, own);
                    }
                    after += player.load(&around, hand);
                }
                if after.is_worth(before) && best.is_none_or(|(least, _)| after.over < least) {
                    best = Some((after.over, edit));
                    if after.over < SOLVED * before.over {
                        break;
                    }
                }
            }
            let Some((_, edit)) = best else { continue };
            let results: Vec<_> = same.iter().filter_map(|u| Some((u.first, result(u, edit)?))).collect();
            for (first, own) in results {
                let stop = first + own.len();
                groups.splice(first..stop, own);
            }
            changed.insert(figure);
        }
        groups.retain(|(_, g)| !g.is_empty());
        if changed.is_empty() {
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
    let flagged: std::collections::BTreeSet<usize> = player.hard(groups, hand).into_iter().collect();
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
            let (mut before, mut after) = (Load::default(), Load::default());
            let mut result = vec![];
            for &i in &all {
                let Some(group) = changed(&groups[i - 1 + end], shift) else {
                    continue 'option;
                };
                let (from, to) = (i.saturating_sub(3), (i + 3).min(groups.len()));
                let mut around = groups[from..to].to_vec();
                before += player.load(&around, hand);
                around[i - 1 + end - from] = group.clone();
                after += player.load(&around, hand);
                result.push(group);
            }
            if after.is_worth(before) && best.as_ref().is_none_or(|(least, ..)| after.over < *least) {
                best = Some((after.over, end, result));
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
    let flagged: std::collections::BTreeSet<usize> = player.hard(groups, hand).into_iter().collect();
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
            let (mut before, mut after) = (Load::default(), Load::default());
            for u in all.iter().step_by(all.len().div_ceil(TRIED)) {
                let (from, to) = (u.first.saturating_sub(2), (u.stop + 2).min(groups.len()));
                let mut around = groups[from..to].to_vec();
                before += player.load(&around, hand);
                for (_, g) in &mut around[u.first - from..u.stop - from] {
                    g.iter_mut().for_each(|n| n.pitch += shift);
                }
                after += player.load(&around, hand);
            }
            if after.is_worth(before) && best.is_none_or(|(least, _)| after.over < least) {
                best = Some((after.over, shift));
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
    // What is sung, and what the hands play where nobody sings.
    tune: &[crate::note::Note],
) -> crate::arrange::HandPair {
    let sung = &tune.iter().map(crate::arrange::key).collect();
    let flat = |groups: Vec<Group>| groups.into_iter().flat_map(|(_, g)| g).collect::<Vec<_>>();
    let narrow = |notes: &[crate::note::Note], hand| -> Vec<Group> {
        crate::note::group_by_start(notes)
            .into_iter()
            .map(|(s, g)| (s, player.narrowed(&g, hand, sung)))
            .collect()
    };
    let mut above = narrow(right, crate::note::Hand::Right);
    lighten_leaps(player, &mut above, left, sung);
    let right = flat(above);
    let mut below = narrow(left, crate::note::Hand::Left);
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

#[cfg(test)]
mod tests {
    #[test]
    fn a_chord_is_left_with_what_the_hand_reaches() {
        let note = |pitch| crate::note::Note {
            start: 0,
            duration: 24,
            pitch,
            velocity: 64,
            onset: 0.0,
        };
        let size = crate::hand::Size { span: 20.0 };
        let reached = |pitches: &[i32], sung: &[i32]| -> Vec<i32> {
            let notes: Vec<_> = pitches.iter().map(|p| note(*p)).collect();
            let sung = sung.iter().map(|p| crate::arrange::key(&note(*p))).collect();
            let left = crate::note::Hand::Left;
            let kept = crate::ease::within_reach(&notes, left, size, &sung);
            kept.iter().map(|n| n.pitch).collect()
        };
        assert_eq!(reached(&[40, 47, 52], &[]), [40, 47, 52]);
        assert_eq!(reached(&[40, 47, 59], &[]), [40, 47]);
        assert_eq!(reached(&[40, 47, 59], &[59]), [47, 59]);
    }
}
