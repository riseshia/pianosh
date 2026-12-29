const TICKS: i32 = crate::note::TICKS;
pub fn phrases(
    sections: &[crate::phrases::Section],
    bars: &[crate::note::Bar],
    tune: &[crate::note::Note],
) -> Vec<(usize, usize)> {
    let begins: Vec<_> = crate::layout::phrase_starts(tune)
        .iter()
        .filter_map(|&p| (0..bars.len()).min_by_key(|&i| bars[i].start.abs_diff(p)))
        .collect();
    let mut found = vec![];
    for s in sections {
        let mut first = s.first;
        for &i in &begins {
            if i >= first + 4 && i + 4 <= s.stop {
                found.push((first, i));
                first = i;
            }
        }
        found.push((first, s.stop));
    }
    found
}

pub fn uneven(
    original: &crate::arrange::HandPair,
    now: &crate::arrange::HandPair,
    bars: &[crate::note::Bar],
    parts: &[(usize, usize)],
) -> Vec<(usize, f64, f64)> {
    let fullness = |hands: &crate::arrange::HandPair, (first, stop): (usize, usize)| {
        let start = bars[first].start;
        let end = crate::restyle::bar_end(bars[stop - 1]);
        hands
            .0
            .iter()
            .chain(&hands.1)
            .filter(|n| (start..end).contains(&n.start))
            .count() as f64
            / ((end - start) as f64 / TICKS as f64)
    };
    // Between neighbouring four bars of human arrangements 80% change less than the first threshold and 95% less than the second.
    let heard = 1.3_f64.log2();
    let unusual = 1.7_f64.log2();
    let rounded = |step: f64| format!("{:.2}", 2_f64.powf(step)).parse::<f64>().unwrap();
    let mut found = vec![];
    for pair in parts.windows(2) {
        let step = |hands| {
            let before = fullness(hands, pair[0]);
            let after = fullness(hands, pair[1]);
            // Next to near silence any phrase would be many times fuller.
            (before.min(after) >= 0.3).then(|| (after / before).log2())
        };
        if let (Some(was), Some(is)) = (step(original), step(now))
            && (was * is < 0. && was.abs().min(is.abs()) >= heard
                || is.abs() >= unusual && is.abs() - was.abs() >= heard)
        {
            found.push((pair[1].0, rounded(was), rounded(is)));
        }
    }
    found
}
