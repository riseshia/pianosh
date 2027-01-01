#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Section {
    pub first: usize,
    pub stop: usize,
}
type Events = std::collections::BTreeSet<(i32, i32)>;

pub fn same_phrases(sections: &[Section], bars: &[crate::note::Bar], tune: &[crate::note::Note]) -> Vec<Vec<usize>> {
    // A last chorus is often taken up an octave in part.
    let events: Vec<Events> = bars
        .iter()
        .map(|&bar| {
            crate::restyle::in_bar(tune, bar)
                .iter()
                .map(|n| (n.start - bar.start, n.pitch.rem_euclid(12)))
                .collect()
        })
        .collect();
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut labels = vec![];
    for (i, s) in sections.iter().enumerate() {
        let label = groups
            .iter()
            .position(|g| {
                let other = &sections[g[0]];
                likeness(&events[s.first..s.stop], &events[other.first..other.stop]) >= 0.6
            })
            .unwrap_or_else(|| {
                groups.push(vec![]);
                groups.len() - 1
            });
        groups[label].push(i);
        labels.push(label);
    }
    labels.into_iter().map(|i| groups[i].clone()).collect()
}

/// A letter for each melody, in the order in which they come. After Z it goes on with A2.
pub fn letters(phrases: &[Vec<usize>]) -> Vec<String> {
    let firsts: Vec<usize> = (0..phrases.len()).filter(|i| phrases[*i].first() == Some(i)).collect();
    let letter = |group: &Vec<usize>| {
        let n = firsts.iter().position(|f| group.first() == Some(f)).unwrap_or_default();
        let round = if n < 26 {
            String::new()
        } else {
            (n / 26 + 1).to_string()
        };
        format!("{}{round}", char::from(b'A' + (n % 26) as u8))
    };
    phrases.iter().map(letter).collect()
}

fn likeness(short: &[Events], long: &[Events]) -> f64 {
    if short.len() > long.len() {
        return likeness(long, short);
    }
    // The model may miss section boundaries by a bar or two.
    let slack = (short.len() / 4).min(2) as isize;
    let mut best = 0_f64;
    for offset in -slack..=(long.len() - short.len()) as isize + slack {
        let pairs: Vec<_> = short
            .iter()
            .enumerate()
            .filter_map(|(i, x)| Some((x, long.get(i.checked_add_signed(offset)?)?)))
            .collect();
        let notes: usize = pairs.iter().map(|(x, y)| x.len() + y.len()).sum();
        if notes == 0 {
            continue;
        }
        for key in 0..12 {
            let shared: usize = pairs
                .iter()
                .map(|(x, y)| {
                    x.iter()
                        .filter(|&&(at, pitch)| y.contains(&(at, (pitch + key) % 12)))
                        .count()
                })
                .sum();
            best = best.max(2. * shared as f64 / notes as f64);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    #[test]
    fn sections_with_the_same_melody_have_the_same_letter() {
        let mut phrases = vec![vec![0, 2], vec![1], vec![0, 2]];
        phrases.extend((3..28).map(|i| vec![i]));
        let letters = super::letters(&phrases);
        assert_eq!(letters[..4], ["A", "B", "A", "C"]);
        assert_eq!(letters[26..], ["Z", "A2"]);
    }
}
