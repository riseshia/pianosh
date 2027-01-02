//! Name chords as in songbooks: C, Am, F#m7, G/B.

/// How a chord is called after its root, the same for MusicXML, and its tones over the root on the line of fifths.
type Kind = (&'static str, &'static str, &'static [i32]);

#[derive(Debug, PartialEq, Eq)]
pub struct ChordName {
    /// Step and sharps, or flats if negative.
    pub root: (char, i32),
    pub kind: &'static str,
    pub musicxml_kind: &'static str,
    /// If it is not the root.
    pub bass: Option<(char, i32)>,
}

fn kind(intervals: &[i32]) -> Option<Kind> {
    Some(match intervals {
        [0, 4, 7] => ("", "major", &[0, 4, 1]),
        [0, 3, 7] => ("m", "minor", &[0, -3, 1]),
        [0, 4, 7, 10] => ("7", "dominant", &[0, 4, 1, -2]),
        [0, 4, 7, 11] => ("maj7", "major-seventh", &[0, 4, 1, 5]),
        [0, 3, 7, 10] => ("m7", "minor-seventh", &[0, -3, 1, -2]),
        [0, 3, 7, 11] => ("m(maj7)", "major-minor", &[0, -3, 1, 5]),
        [0, 4, 7, 9] => ("6", "major-sixth", &[0, 4, 1, 3]),
        [0, 3, 7, 9] => ("m6", "minor-sixth", &[0, -3, 1, 3]),
        [0, 3, 6] => ("dim", "diminished", &[0, -3, -6]),
        [0, 3, 6, 9] => ("dim7", "diminished-seventh", &[0, -3, -6, -9]),
        [0, 3, 6, 10] => ("m7(♭5)", "half-diminished", &[0, -3, -6, -2]),
        [0, 4, 8] => ("aug", "augmented", &[0, 4, 8]),
        [0, 2, 7] => ("sus2", "suspended-second", &[0, 2, 1]),
        [0, 5, 7] => ("sus4", "suspended-fourth", &[0, -1, 1]),
        [0, 5, 7, 10] => ("7sus4", "suspended-fourth", &[0, -1, 1, -2]),
        _ => return None,
    })
}

/// A root outside the key gets the letter with which all tones of the chord lie closest to the key: in C the same key of
/// the piano is the root of Ab and of G#dim.
fn root_fifths(root: i32, tones: &[i32], sharps: i32) -> i32 {
    let middle = f64::from(tones.iter().sum::<i32>()) / tones.len() as f64;
    crate::spelling::fifths_in(root, crate::spelling::center(sharps) - middle)
}

/// Where a tone of a chord lies on the line of fifths. None if the chord does not tell.
///
/// Diminished and augmented chords do not: their tones are equally far apart, so each could be the root. In six flats,
/// A7 stands for a chord on B double flat, and its tones are spelled so, to fit the others that are in the key.
pub(crate) fn fifths_in_chord(pitch: i32, chord: &[i32], sharps: i32) -> Option<i32> {
    let &root = chord.first()?;
    let intervals: Vec<i32> = chord.iter().map(|p| (p - root).rem_euclid(12)).collect();
    let tone = intervals.iter().position(|i| *i == (pitch - root).rem_euclid(12))?;
    let (_, _, tones) = kind(&intervals)?;
    if matches!(tones, [0, -3, -6] | [0, -3, -6, -9] | [0, 4, 8]) {
        return None;
    }
    Some(root_fifths(root, tones, sharps) + tones[tone])
}

/// None for tones that have no usual name.
pub fn chord_name(chord: &[i32], bass: i32, sharps: i32) -> Option<ChordName> {
    let &root = chord.first()?;
    let intervals: Vec<i32> = chord.iter().map(|p| (p - root).rem_euclid(12)).collect();
    let (kind, musicxml_kind, tones) = kind(&intervals)?;
    let root_fifths = crate::spelling::with_one_sign(root_fifths(root, tones, sharps));
    let over_root = (bass - root).rem_euclid(12);
    let bass_fifths = match intervals.iter().position(|i| *i == over_root) {
        Some(tone) => root_fifths + tones[tone],
        None => crate::spelling::fifths_in(bass, crate::spelling::center(sharps)),
    };
    let letter = |pitch: i32, fifths: i32| {
        let name = crate::spelling::name(pitch, crate::spelling::with_one_sign(fifths));
        (name.step, name.alter)
    };
    Some(ChordName {
        root: letter(root, root_fifths),
        kind,
        musicxml_kind,
        bass: (over_root != 0).then(|| letter(bass, bass_fifths)),
    })
}

#[cfg(test)]
mod tests {
    fn name(chord: &[i32], bass: i32, sharps: i32) -> String {
        let name = super::chord_name(chord, bass, sharps).unwrap();
        let letter = |(step, alter): (char, i32)| {
            let sign = if alter < 0 { "b" } else { "#" };
            format!("{step}{}", sign.repeat(alter.unsigned_abs() as usize))
        };
        let bass = name.bass.map(|b| format!("/{}", letter(b))).unwrap_or_default();
        format!("{}{}{bass}", letter(name.root), name.kind)
    }

    #[test]
    fn chords_have_the_names_of_songbooks() {
        assert_eq!(name(&[0, 4, 7], 0, 0), "C");
        assert_eq!(name(&[9, 0, 4], 9, 0), "Am");
        assert_eq!(name(&[6, 9, 1, 4], 6, 2), "F#m7");
        assert_eq!(name(&[7, 11, 2], 11, 0), "G/B");
        // The same tones are another chord over another root.
        assert_eq!(name(&[0, 4, 7, 9], 0, 0), "C6");
        assert_eq!(name(&[9, 0, 4, 7], 9, 0), "Am7");
        assert_eq!(name(&[11, 2, 5, 9], 11, 0), "Bm7(♭5)");
        // A bass that is not in the chord.
        assert_eq!(name(&[5, 9, 0], 7, 0), "F/G");
        assert_eq!(super::chord_name(&[0, 1, 2], 0, 0), None);
        assert_eq!(super::chord_name(&[], 0, 0), None);
    }

    #[test]
    fn chords_are_spelled_in_the_key() {
        assert_eq!(name(&[6, 10, 1], 10, 6), "F#/A#");
        assert_eq!(name(&[6, 10, 1], 10, -6), "Gb/Bb");
        assert_eq!(name(&[8, 0, 3], 8, 0), "Ab");
        assert_eq!(name(&[8, 11, 2], 8, 0), "G#dim");
        assert_eq!(name(&[1, 4, 7], 1, 0), "C#dim");
        assert_eq!(name(&[1, 5, 8], 1, 0), "Db");
        assert_eq!(name(&[4, 8, 11], 8, 0), "E/G#");
    }

    #[test]
    fn tones_are_spelled_around_the_root() {
        let spelled = |pitch: i32, chord: &[i32], sharps: i32| {
            let name = crate::spelling::name(pitch, super::fifths_in_chord(pitch, chord, sharps)?);
            Some((name.step, name.alter))
        };
        assert_eq!(spelled(8, &[4, 8, 11], 0), Some(('G', 1)));
        assert_eq!(spelled(8, &[5, 8, 0], 0), Some(('A', -1)));
        assert_eq!(spelled(2, &[10, 2, 5, 8], -6), Some(('D', 0)));
        // The name has A, but D flat and A flat are in the key.
        assert_eq!(spelled(9, &[9, 1, 4, 8], -6), Some(('B', -2)));
        assert_eq!(spelled(8, &[8, 0, 4], 0), None);
        assert_eq!(spelled(7, &[4, 8, 11], 0), None);
    }

    #[test]
    fn no_letter_has_two_signs() {
        for sharps in -6..=6 {
            for root in 0..12 {
                for intervals in [vec![0, 4, 7], vec![0, 3, 7], vec![0, 3, 6, 9], vec![0, 4, 8]] {
                    let chord: Vec<i32> = intervals.iter().map(|i| (root + i) % 12).collect();
                    for bass in 0..12 {
                        let name = super::chord_name(&chord, bass, sharps).unwrap();
                        let letters = [Some(name.root), name.bass];
                        assert!(letters.iter().flatten().all(|l| l.1.abs() <= 1), "{chord:?} {sharps}");
                    }
                }
            }
        }
    }
}
