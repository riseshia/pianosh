//! Name notes: the same key of the piano is G sharp in one place and A flat in another.

const STEPS_BY_FIFTHS: [char; 7] = ['F', 'C', 'G', 'D', 'A', 'E', 'B'];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize, serde::Serialize)]
pub struct Name {
    pub step: char,
    /// Sharps, or flats if negative.
    pub alter: i32,
    pub octave: i32,
}

impl Name {
    /// Lines and spaces of the staff, counted upwards.
    pub fn line(self) -> i32 {
        let within = "CDEFGAB".find(self.step).unwrap_or_default();
        7 * self.octave + within as i32
    }
}

pub type Names = std::collections::BTreeMap<(i32, i32), crate::spelling::Name>;

/// Position on the line of fifths (F -1, C 0, G 1, ...) of the spelling closest to a center.
pub(crate) fn fifths_in(pitch: i32, center: f64) -> i32 {
    (-15..20)
        .filter(|f| (f * 7_i32).rem_euclid(12) == pitch % 12)
        .fold(None, |best: Option<i32>, f| match best {
            Some(b) if (f64::from(b) - center).abs() <= (f64::from(f) - center).abs() => best,
            _ => Some(f),
        })
        .unwrap_or_default()
}

/// How many sharps (or flats, if negative) a key signature gives to a step.
pub fn alter_in_key(step: char, sharps: i32) -> i32 {
    let position = STEPS_BY_FIFTHS.iter().position(|s| *s == step).unwrap_or_default() as i32;
    (sharps - position + 6).div_euclid(7)
}

/// Where the names of a key lie on the line of fifths.
pub(crate) fn center(sharps: i32) -> f64 {
    f64::from(sharps + 2)
}

/// The same key of the piano without double sharps and flats.
pub(crate) fn with_one_sign(fifths: i32) -> i32 {
    match fifths {
        ..-8 => fifths + 12,
        13.. => fifths - 12,
        _ => fifths,
    }
}

pub(crate) fn name(pitch: i32, fifths: i32) -> crate::spelling::Name {
    let alter = (fifths + 1).div_euclid(7);
    crate::spelling::Name {
        step: STEPS_BY_FIFTHS[(fifths + 1).rem_euclid(7) as usize],
        alter,
        octave: (pitch - alter).div_euclid(12) - 1,
    }
}

/// Name every note, by its start and pitch.
///
/// Notes of the scale follow the key. For the others the key cannot decide: in C, the same key is G sharp in an E chord
/// and A flat in an F minor chord. So they are named as in the first chord they belong to while they sound, which is the
/// next one for a note struck before the beat, and otherwise by the notes around.
pub fn spell(
    notes: &[crate::note::Note],
    bars: &[crate::note::Bar],
    signatures: &[i32],
    harmony: &[crate::restyle::Change],
) -> crate::spelling::Names {
    const TICKS: i32 = crate::note::TICKS;
    let mut ordered = notes.to_vec();
    ordered.sort_by_key(|n| n.start);
    let first_from = |position: i32| ordered.partition_point(|n| n.start < position);
    let mut names = crate::spelling::Names::new();
    for (bar, &sharps) in bars.iter().zip(signatures) {
        let center = crate::spelling::center(sharps);
        let scale = sharps - 1..sharps + 6;
        for n in &ordered[first_from(bar.start)..first_from(bar.start + bar.beats * TICKS)] {
            let mut fifths = fifths_in(n.pitch, center);
            if !scale.contains(&fifths) {
                let mut sounding = harmony
                    .iter()
                    .filter(|c| c.start < n.start + n.duration && n.start < c.end);
                let in_chord =
                    |c: &crate::restyle::Change| crate::chord_names::fifths_in_chord(n.pitch, &c.chord, sharps);
                fifths = sounding.find_map(in_chord).unwrap_or_else(|| {
                    let near = &ordered[first_from(n.start - TICKS)..first_from(n.start + TICKS + 1)];
                    let around: Vec<i32> = near
                        .iter()
                        .map(|m| fifths_in(m.pitch, center))
                        .filter(|f| scale.contains(f))
                        .collect();
                    if around.is_empty() {
                        return fifths;
                    }
                    fifths_in(n.pitch, f64::from(around.iter().sum::<i32>()) / around.len() as f64)
                });
            }
            names.insert((n.start, n.pitch), name(n.pitch, fifths));
        }
    }
    names
}
