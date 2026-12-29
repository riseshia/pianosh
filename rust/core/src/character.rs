#[derive(Debug, serde::Deserialize)]
pub struct Character {
    pub hook: f64,
    pub orphans: f64,
    pub consistency: f64,
}
type Rhythm = std::collections::BTreeSet<i32>;

fn orphan_rate(before: &crate::arrange::HandPair, after: &crate::arrange::HandPair) -> f64 {
    let starts = |hands: &crate::arrange::HandPair| hands.0.iter().chain(&hands.1).map(|n| n.start).collect::<Rhythm>();
    let had = starts(before);
    let has = starts(after);
    let mut plain = 0;
    let mut lost = 0;
    for &start in &has {
        let beat = start.div_euclid(crate::note::TICKS) * crate::note::TICKS;
        // A push replaces the next beat and can stand alone.
        if start != beat && had.range(start + 1..=beat + crate::note::TICKS).next().is_some() {
            plain += 1;
            if had.contains(&beat) && !has.contains(&beat) {
                lost += 1;
            }
        }
    }
    lost as f64 / plain.max(1) as f64
}

fn hook_retention(before: &[crate::note::Note], after: &[crate::note::Note]) -> f64 {
    const MOTIF: usize = 5;
    let line: Vec<_> = crate::note::group_by_start(&crate::arrange::melody_notes(before))
        .iter()
        .map(|(_, g)| *g.last().unwrap())
        .collect();
    let mut places = std::collections::BTreeMap::new();
    for (i, window) in line.windows(MOTIF).enumerate() {
        let shape: Vec<_> = window
            .windows(2)
            .map(|p| (p[1].pitch - p[0].pitch, p[1].start - p[0].start))
            .collect();
        places.entry(shape).or_insert_with(Vec::new).push(i);
    }
    let hook: std::collections::BTreeSet<_> = places
        .values()
        .filter(|v| v.len() > 1)
        .flatten()
        .flat_map(|&i| i..i + MOTIF)
        .collect();
    let kept: std::collections::BTreeSet<_> = after.iter().map(|n| (n.start, n.pitch)).collect();
    if hook.is_empty() {
        1.
    } else {
        hook.iter()
            .filter(|&&i| kept.contains(&(line[i].start, line[i].pitch)))
            .count() as f64
            / hook.len() as f64
    }
}

fn similarity(a: &Rhythm, b: &Rhythm) -> f64 {
    let shared = a.intersection(b).count();
    let total = a.len() + b.len() - shared;
    if total == 0 { 1. } else { shared as f64 / total as f64 }
}

fn consistency(before: &[crate::note::Note], after: &[crate::note::Note], bars: &[crate::note::Bar]) -> f64 {
    struct Group {
        beats: i32,
        prototype: Rhythm,
        rhythms: Vec<Rhythm>,
    }
    let mut groups: Vec<Group> = vec![];
    for &bar in bars {
        let rhythm = |notes| {
            crate::restyle::in_bar(notes, bar)
                .iter()
                .map(|n| n.start - bar.start)
                .collect::<Rhythm>()
        };
        let old = rhythm(before);
        let mut best = None;
        let mut score = 0.6;
        for (i, group) in groups.iter().enumerate() {
            let value = similarity(&old, &group.prototype);
            // bar_patterns explicitly replaces the earlier label on a tie.
            if group.beats == bar.beats && value >= score {
                best = Some(i);
                score = value;
            }
        }
        let index = best.unwrap_or_else(|| {
            groups.push(Group {
                beats: bar.beats,
                prototype: old,
                rhythms: vec![],
            });
            groups.len() - 1
        });
        groups[index].rhythms.push(rhythm(after));
    }
    let count = bars.len() - groups.len();
    if count == 0 {
        1.
    } else {
        crate::sum::sum(
            groups
                .iter()
                .flat_map(|g| g.rhythms.windows(2).map(|p| similarity(&p[0], &p[1]))),
        ) / count as f64
    }
}

pub fn character(
    before: &crate::arrange::HandPair,
    after: &crate::arrange::HandPair,
    bars: &[crate::note::Bar],
) -> Character {
    Character {
        hook: hook_retention(&before.0, &after.0),
        orphans: orphan_rate(before, after),
        consistency: consistency(&before.1, &after.1, bars),
    }
}
