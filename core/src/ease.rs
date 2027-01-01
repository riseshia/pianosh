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
    pub place: Place,
}

/// How long the left hand stays in one place. The effort does not ask for this, because a way that there is time for
/// costs little. But whoever looks for something easy has to look for the keys each time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// As long as a chord. The hand does not come back within the bar.
    Chord,
    Bar,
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
        place: Place::Chord,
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

fn spread(notes: &[crate::note::Note]) -> i32 {
    let pitches = notes.iter().map(|n| n.pitch);
    pitches.clone().max().unwrap_or(0) - pitches.min().unwrap_or(0)
}

/// The left hand from one key to its octave, for chords that follow each other, and how much is lost by that. The bass
/// of each chord keeps its name, and the other notes stay above it where there is room.
fn between(
    low: i32,
    chords: &[&[Group]],
    right: &[crate::note::Note],
    sung: &crate::arrange::NoteKeys,
) -> Option<(f64, Vec<Group>)> {
    /// What it counts to move the bass by an octave. For the other notes it is 1, shared by those struck together.
    const BASS: f64 = 2.0;
    /// It would no longer be the bass.
    const UNDER_BASS: f64 = 2.0;
    /// Thirds and seconds are muddy below this.
    const CLEAR: i32 = 48;
    const LEFT_OUT: f64 = 1.0;
    const REPEATED: f64 = 1.0;
    /// A note above the right hand.
    const CROSSED: f64 = 4.0;
    let mut lost = 0.0;
    let mut moved: Vec<Group> = vec![];
    for groups in chords {
        let is_free = |n: &crate::note::Note| !sung.contains(&crate::arrange::key(n));
        let free = groups.iter().flat_map(|(_, g)| g).filter(|n| is_free(n));
        let bass = free.map(|n| n.pitch).min();
        let bottom = low + bass.map_or(0, |bass| (bass - low).rem_euclid(OCTAVE));
        if bass.is_some() && !(LOWEST..=HIGHEST_BASS).contains(&bottom) {
            return None;
        }
        for (i, (start, before)) in groups.iter().enumerate() {
            // Left out for an earlier place.
            if before.is_empty() {
                moved.push((*start, vec![]));
                continue;
            }
            let above = right
                .iter()
                .filter(|n| n.start <= *start && *start < n.start + n.duration);
            let above = above.map(|n| n.pitch).min().unwrap_or(128);
            let mut group = before.clone();
            let share = 1.0 / group.len() as f64;
            for n in &mut group {
                if !is_free(n) {
                    lost += f64::from(u8::from(!(low..=low + OCTAVE).contains(&n.pitch)));
                    continue;
                }
                let octaves = |pitch: i32| f64::from((pitch - n.pitch).abs() / OCTAVE);
                let pitch = if Some(n.pitch) == bass {
                    lost += BASS * octaves(bottom);
                    bottom
                } else {
                    let same = (low..=low + OCTAVE).filter(|p| (p - n.pitch) % OCTAVE == 0);
                    let nearest = same.min_by_key(|p| (*p <= bottom, (p - n.pitch).abs()))?;
                    lost += share * octaves(nearest) + if nearest < bottom { UNDER_BASS } else { 0.0 };
                    nearest
                };
                lost += if pitch >= above { CROSSED } else { 0.0 };
                n.pitch = pitch;
            }
            group.sort_by_key(|n| n.pitch);
            group.dedup_by_key(|n| n.pitch);
            // The third says more about the chord than the fifth or the octave.
            let is_third = |n: &crate::note::Note| ![0, 7].contains(&(n.pitch - bottom).rem_euclid(OCTAVE));
            while let Some(i) =
                (1..group.len()).find(|&i| group[i - 1].pitch < CLEAR && group[i].pitch - group[i - 1].pitch < 5)
                && let Some(gone) = [i, i - 1]
                    .into_iter()
                    .filter(|&i| is_free(&group[i]) && group[i].pitch != bottom)
                    .min_by_key(|&i| is_third(&group[i]))
            {
                group.remove(gone);
                lost += LEFT_OUT;
            }
            // A note of the tune in the left hand stays, and the rest must be in reach of it. The lowest note that opens a
            // chord is its bass, also where a lower one follows.
            let is_same = |a: &crate::note::Note, b: &crate::note::Note| (a.pitch - b.pitch) % OCTAVE == 0;
            if spread(&group) > spread(before).max(OCTAVE) || i == 0 && !is_same(&group[0], &before[0]) {
                return None;
            }
            // Another octave of the same key would only be a quick repetition here.
            let pitches = |g: &[crate::note::Note]| g.iter().map(|n| n.pitch).collect::<Vec<_>>();
            if let Some((from, last)) = moved.iter_mut().rfind(|(_, g)| !g.is_empty())
                && start - *from <= QUICK
                && pitches(last) == pitches(&group)
                && !groups[..i]
                    .iter()
                    .any(|(s, g)| s == from && pitches(g) == pitches(before))
            {
                lost += REPEATED;
                if i > 0 && before.iter().all(|n| is_free(n) && Some(n.pitch) != bass) {
                    let end = group.iter().map(|n| n.start + n.duration).max().unwrap_or(*start);
                    last.iter_mut().for_each(|n| n.duration = n.duration.max(end - n.start));
                    group.clear();
                }
            }
            moved.push((*start, group));
        }
    }
    Some((lost, moved))
}

/// What it counts, as in `between`, that the hand has to leave its place: the more, the quicker and the farther.
fn leaps(groups: &[&Group]) -> f64 {
    const QUICK_LEAP: f64 = 3.0;
    let costs = groups.windows(2).map(|w| {
        let width = spread(&[&w[0].1[..], &w[1].1].concat());
        let time = (w[1].0 - w[0].0).max(QUICK);
        if width <= OCTAVE {
            return 0.0;
        }
        QUICK_LEAP * f64::from(width) / f64::from(OCTAVE) * f64::from(QUICK) / f64::from(time)
    });
    crate::sum::sum(costs)
}

/// Keeps the left hand in one place, in bars that are the same alike.
fn stay(
    place: Place,
    groups: &mut [Group],
    right: &[crate::note::Note],
    // The first of all chords of a bar begins with it.
    chords: &[Vec<i32>],
    sung: &crate::arrange::NoteKeys,
) {
    let range = |part: &[Group]| -> Option<(i32, i32)> {
        let pitches = || part.iter().flat_map(|(_, g)| g).map(|n| n.pitch);
        Some((pitches().min()?, pitches().max()?))
    };
    let is_wide = |part: &[Group]| range(part).is_some_and(|(low, high)| high - low > OCTAVE);
    let starts: Vec<i32> = chords.iter().map(|c| c[0]).collect();
    let mut same = std::collections::BTreeMap::<_, Vec<(Unit, &Vec<i32>)>>::new();
    for bar in units(groups, &starts) {
        let own = &chords[starts.partition_point(|s| *s <= bar.start) - 1];
        let from_bar = |tick: i32| tick - bar.start;
        let content: Vec<(i32, Vec<i32>)> = groups[bar.first..bar.stop]
            .iter()
            .map(|(s, g)| (from_bar(*s), g.iter().map(|n| n.pitch).collect()))
            .collect();
        let changes: Vec<i32> = own.iter().copied().map(from_bar).collect();
        same.entry((content, changes)).or_default().push((bar, own));
    }
    for bars in same.into_values() {
        // The attacks of each chord.
        let parts: Vec<Vec<std::ops::Range<usize>>> = bars
            .iter()
            .map(|(bar, own)| {
                let place = |start: &i32| bar.first + groups[bar.first..bar.stop].partition_point(|(s, _)| s < start);
                let ends = own.iter().skip(1).map(place).chain([bar.stop]);
                own.iter()
                    .map(place)
                    .zip(ends)
                    .map(|(a, b)| a..b)
                    .filter(|r| !r.is_empty())
                    .collect()
            })
            .collect();
        // The chords from one to another, moved as in the place where the least is lost, each with its first attack.
        let nearer = |groups: &[Group], part: std::ops::Range<usize>| -> Option<Vec<(usize, Vec<Group>)>> {
            let is_struck = |g: &&Group| !g.1.is_empty();
            (LOWEST - OCTAVE..=HIGHEST_BASS)
                .filter_map(|low| {
                    let mut sum = 0.0;
                    let mut all: Vec<(usize, Vec<Group>)> = vec![];
                    for parts in &parts {
                        let own: Vec<&[Group]> = parts[part.clone()].iter().map(|r| &groups[r.clone()]).collect();
                        let (lost, moved) = between(low, &own, right, sung)?;
                        sum += lost;
                        all.push((parts[part.start].start, moved));
                    }
                    for (i, (first, moved)) in all.iter().enumerate() {
                        let end = first + moved.len();
                        // The next bar may be one of those that move with this one.
                        let last = i.checked_sub(1).map(|i| &all[i]).filter(|(a, g)| a + g.len() == *first);
                        let next = all.get(i + 1).filter(|(a, _)| *a == end);
                        let last = last.map_or(&groups[..*first], |(_, g)| g).iter().rfind(is_struck);
                        let next = next.map_or(&groups[end..], |(_, g)| g).iter().find(is_struck);
                        let own = moved.iter().filter(is_struck);
                        sum += leaps(&last.into_iter().chain(own).chain(next).collect::<Vec<_>>());
                    }
                    Some((sum, all))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, all)| all)
        };
        let put = |groups: &mut [Group], moved: Vec<(usize, Vec<Group>)>| {
            for (first, moved) in moved {
                groups[first..first + moved.len()].clone_from_slice(&moved);
            }
        };
        let count = parts[0].len();
        if place == Place::Chord {
            for i in 0..count {
                if is_wide(&groups[parts[0][i].clone()])
                    && let Some(moved) = nearer(groups, i..i + 1)
                {
                    put(groups, moved);
                }
            }
        }
        // Which way the hand has to go from one chord to the next.
        let places: Vec<(i32, i32)> = parts[0].iter().filter_map(|r| range(&groups[r.clone()])).collect();
        let ways: std::collections::BTreeSet<i32> = places
            .windows(2)
            .filter(|w| w[0].1.max(w[1].1) - w[0].0.min(w[1].0) > OCTAVE)
            .map(|w| (w[1].0 + w[1].1 - w[0].0 - w[0].1).signum())
            .collect();
        let bar = parts[0][0].start..parts[0][count - 1].end;
        if is_wide(&groups[bar])
            && (place == Place::Bar || ways.len() > 1)
            && let Some(moved) = nearer(groups, 0..count)
        {
            put(groups, moved);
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
    // As in `Song::harmony`.
    harmony: &[crate::restyle::Change],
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
    let chords: Vec<Vec<i32>> = bars
        .iter()
        .map(|&bar| {
            let heard = crate::restyle::heard_harmony(harmony, &[], bar);
            let found = heard.unwrap_or_else(|| crate::restyle::harmony(&right, left, bar));
            let changes = found.into_iter().map(|c| c.start).filter(|s| *s > bar.start);
            std::iter::once(bar.start).chain(changes).collect()
        })
        .collect();
    stay(player.place, &mut below, &right, &chords, sung);
    below.retain(|(_, g)| !g.is_empty());
    change_figures(player, &mut below, bars, sung);
    crate::arrange::separate_hands(right, flat(below))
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

    fn struck(start: i32, pitches: &[i32]) -> Vec<crate::note::Note> {
        let note = |pitch: &i32| crate::note::Note {
            start,
            duration: 12,
            pitch: *pitch,
            velocity: 64,
            onset: 0.0,
        };
        pitches.iter().map(note).collect()
    }

    /// The pitches of two attacks an eighth apart after the edit, under a chord of E minor.
    fn edited(from: i32, pair: [&[i32]; 2], edit: super::Edit, bass: i32) -> Option<[Vec<i32>; 2]> {
        let [first, second] = [struck(from, pair[0]), struck(from + 12, pair[1])];
        let changed = super::edited([&first, &second], edit, bass, &[4, 7, 11].into())?;
        Some(changed.map(|group| group.iter().map(|n| n.pitch).collect()))
    }

    #[test]
    fn a_change_that_makes_one_place_harder_is_not_worth_it() {
        let load = |over, most| super::Load { over, most };
        let before = load(1.0, 0.8);
        assert!(load(0.5, 0.8).is_worth(before));
        assert!(!load(0.5, 0.9).is_worth(before));
        assert!(!load(0.9, 0.5).is_worth(before));
    }

    #[test]
    fn of_an_octave_the_lower_note_stays() {
        let single = |pair| edited(0, pair, super::Edit::Single, 36);
        assert_eq!(single([&[36, 48], &[43]]), Some([vec![36], vec![43]]));
        assert_eq!(single([&[43], &[36, 48]]), Some([vec![43], vec![36]]));
        assert_eq!(single([&[36, 47], &[43]]), None);
    }

    #[test]
    fn a_repeated_chord_keeps_its_outer_notes_on_the_beat() {
        use super::Edit::{Alternate, Rock};
        let chord: &[i32] = &[40, 47, 52];
        let [alternate, rock] = [Alternate, Rock].map(|edit| move |from, pair| edited(from, pair, edit, 40));
        assert_eq!(alternate(0, [chord, chord]), Some([vec![40, 52], vec![47]]));
        assert_eq!(alternate(12, [chord, chord]), Some([vec![47], vec![40, 52]]));
        // An octave gets a tone of the chord from its middle.
        assert_eq!(alternate(0, [&[40, 52], &[40, 52]]), Some([vec![40, 52], vec![47]]));
        assert_eq!(rock(0, [chord, chord]), Some([vec![40], vec![47, 52]]));
        assert_eq!(rock(12, [chord, chord]), Some([vec![47, 52], vec![40]]));
        // A single note has nothing to give away.
        assert_eq!(rock(0, [chord, &[40]]), None);
    }

    #[test]
    fn what_moves_down_stays_above_the_bass() {
        use super::Edit::{Fold, Lower};
        let under = |edit, chord, bass| Some(edited(0, [&[bass], chord], edit, bass)?[1].clone());
        assert_eq!(under(Fold, &[48, 52, 55], 36), Some(vec![43, 48, 52]));
        assert_eq!(under(Fold, &[48, 52, 55], 41), None);
        // It would be struck twice.
        assert_eq!(under(Fold, &[43, 52, 55], 36), None);
        assert_eq!(under(Lower, &[55, 59], 36), Some(vec![43, 47]));
        assert_eq!(under(Lower, &[55, 59], 41), None);
    }

    #[test]
    fn only_a_stroke_between_the_beats_is_left_out() {
        let held = |from| edited(from, [&[40], &[47]], super::Edit::Hold, 40);
        assert_eq!(held(0), Some([vec![40], vec![]]));
        assert_eq!(held(12), None);
    }
}
