pub const MAJOR_SCALE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
pub(crate) fn in_key(pitch: i32, sharps: i32) -> bool {
    MAJOR_SCALE.contains(&(pitch - sharps * 7).rem_euclid(12))
}

pub fn key_signatures(notes: &[crate::note::Note], bars: &[crate::note::Bar]) -> Vec<i32> {
    let mut totals = [0.0_f64; 12];
    let best = |values: &[f64; 12]| (0..12).min_by(|&a, &b| values[a].total_cmp(&values[b])).unwrap();
    let mut back = vec![];
    for &bar in bars {
        let inside = crate::restyle::in_bar(notes, bar);
        let index = best(&totals);
        let change = totals[index] + 8.;
        let mut pointers = [index; 12];
        for (i, total) in totals.iter_mut().enumerate() {
            if *total <= change {
                pointers[i] = i;
            }
            *total = total.min(change)
                + crate::sum::sum(
                    inside
                        .iter()
                        .filter(|n| !in_key(n.pitch, i as i32 - 6))
                        .map(|n| n.duration.min(crate::note::TICKS) as f64 / crate::note::TICKS as f64),
                );
        }
        back.push(pointers);
    }
    let mut index = best(&totals);
    let mut path = vec![];
    for pointers in back.iter().rev() {
        path.push(index as i32 - 6);
        index = pointers[index];
    }
    path.reverse();
    path
}
