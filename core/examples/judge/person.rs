//! Puts what a person plays in their own time onto the beats of the song.

/// Seconds.
const FRAME: f64 = 0.1;

type Chroma = [f64; 12];
/// Start and end in seconds, pitch and velocity.
pub type Played = Vec<(f64, f64, i32, i32)>;

fn chroma(notes: impl Iterator<Item = (f64, f64, i32)>, end: f64) -> Vec<Chroma> {
    let mut frames = vec![[0.0; 12]; (end / FRAME) as usize + 1];
    for (from, to, pitch) in notes {
        // What is held on for long says less than what is struck.
        let last = (to.min(from + 1.0) / FRAME) as usize;
        for frame in frames.iter_mut().take(last + 1).skip((from / FRAME) as usize) {
            frame[pitch.rem_euclid(12) as usize] += 1.0;
        }
    }
    for frame in &mut frames {
        let length = frame.iter().map(|x| x * x).sum::<f64>().sqrt();
        frame.iter_mut().for_each(|x| *x /= length.max(1e-9));
    }
    frames
}

fn alike(a: &Chroma, b: &Chroma, up: usize) -> f64 {
    (0..12).map(|i| a[i] * b[(i + 12 - up) % 12]).sum()
}

/// Beats and pitches of the person's notes, in the key of the song, and how well the harmonies agree.
pub fn on_beats(played: &[(f64, f64, i32, i32)], lead: &crate::score::Lead) -> (Vec<(f64, i32)>, f64) {
    let beats = &lead.beats;
    let end = |ends: &mut dyn Iterator<Item = f64>| ends.fold(0.0, f64::max);
    // Not the score, or another conversion would seem to be heard differently.
    let chords = lead.chords.iter().flat_map(|c| {
        let strokes = beats.iter().filter(|b| (c.start - 0.1..c.end - 0.1).contains(*b));
        strokes.flat_map(|b| c.tones.iter().map(|t| (*b, c.end, *t)))
    });
    let tune = lead.vocal.iter().chain(&lead.instrumental).copied();
    let song = chroma(chords.chain(tune), end(&mut lead.chords.iter().map(|c| c.end)));
    let person = chroma(
        played.iter().map(|n| (n.0, n.1, n.2)),
        end(&mut played.iter().map(|n| n.1)),
    );
    let mean = |frames: &[Chroma]| -> Chroma { std::array::from_fn(|i| frames.iter().map(|f| f[i]).sum()) };
    let (a, b) = (mean(&song), mean(&person));
    let up = (0..12)
        .max_by(|x, y| alike(&a, &b, *x).total_cmp(&alike(&a, &b, *y)))
        .unwrap();
    // Dynamic time warping. The better way to each pair of moments is kept as a step back in the song, the person's
    // playing or both.
    let width = person.len();
    let mut way = vec![0_u8; song.len() * width];
    let mut before = vec![f64::INFINITY; width];
    for (i, s) in song.iter().enumerate() {
        let mut row = vec![f64::INFINITY; width];
        for (j, p) in person.iter().enumerate() {
            let cost = 1.0 - alike(s, p, up);
            // An arrangement may leave out the beginning.
            let skipped = 0.4 * (i + j) as f64;
            let both = if i > 0 && j > 0 {
                before[j - 1] + 1.9 * cost
            } else {
                skipped + cost
            };
            let in_song = before[j] + cost + 0.05;
            let in_person = if j > 0 { row[j - 1] + cost + 0.05 } else { f64::INFINITY };
            let least = both.min(in_song).min(in_person);
            way[i * width + j] = if least == both {
                0
            } else if least == in_song {
                1
            } else {
                2
            };
            row[j] = least;
        }
        before = row;
    }
    let (mut i, mut j) = (song.len() - 1, width - 1);
    let mut place = vec![0.0; width];
    let mut agreement = vec![];
    loop {
        place[j] = i as f64 * FRAME;
        agreement.push(alike(&song[i], &person[j], up));
        if i == 0 || j == 0 {
            break;
        }
        match way[i * width + j] {
            0 => (i, j) = (i - 1, j - 1),
            1 => i -= 1,
            _ => j -= 1,
        }
    }
    let shift = if up > 6 { up as i32 - 12 } else { up as i32 };
    let notes = played.iter().map(|n| {
        let at = place[((n.0 / FRAME) as usize).min(width - 1)];
        (crate::score::beat(at, beats), n.2 + shift)
    });
    let same = agreement.iter().filter(|a| **a > 0.6).count() as f64 / agreement.len() as f64;
    (notes.collect(), same)
}
