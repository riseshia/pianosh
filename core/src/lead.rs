#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChordSpan {
    pub start: f64,
    pub end: f64,
    pub tones: Vec<i32>,
    pub bass: i32,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Lead<T = f64> {
    pub vocal: Vec<(f64, f64, i32)>,
    pub instrumental: Vec<(f64, f64, i32)>,
    pub chords: Vec<ChordSpan>,
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    pub sections: Vec<(f64, f64, String)>,
    pub bass_onsets: Vec<f64>,
    pub loudness: Vec<T>,
}

fn accidentals(name: &str) -> i32 {
    name.matches('#').count() as i32 - name.matches('b').count() as i32
}

pub fn parse_chord(label: &str) -> Option<(Vec<i32>, i32)> {
    let (label, inversion) = label.split_once('/').unwrap_or((label, ""));
    let (name, quality) = label.split_once(':').unwrap_or((label, ""));
    let root = (crate::key::MAJOR_SCALE["CDEFGAB".find(name.chars().next()?)?] + accidentals(name)).rem_euclid(12);
    let intervals: &[i32] = match quality {
        "7" => &[0, 4, 7, 10],
        "maj7" => &[0, 4, 7, 11],
        "min7" => &[0, 3, 7, 10],
        "dim" => &[0, 3, 6],
        "aug" => &[0, 4, 8],
        "sus4" => &[0, 5, 7],
        "sus2" => &[0, 2, 7],
        "hdim7" => &[0, 3, 6, 10],
        "dim7" => &[0, 3, 6, 9],
        "min6" => &[0, 3, 7, 9],
        "maj6" => &[0, 4, 7, 9],
        "minmaj7" => &[0, 3, 7, 11],
        "sus4(b7)" => &[0, 5, 7, 10],
        q if q.starts_with("min") => &[0, 3, 7],
        _ => &[0, 4, 7],
    };
    let bass = if inversion.is_empty() {
        root
    } else {
        let degree = inversion.trim_matches(['#', 'b']).parse::<usize>().ok()?;
        (root + crate::key::MAJOR_SCALE.get(degree.checked_sub(1)?)? + accidentals(inversion)).rem_euclid(12)
    };
    Some((intervals.iter().map(|i| (root + i) % 12).collect(), bass))
}

pub(crate) fn edges(beats: &[f64]) -> Option<Vec<f64>> {
    let [.., a, b] = beats else { return None };
    let mut edges = beats.to_vec();
    edges.push(2.0 * b - a);
    Some(edges)
}

/// NumPy keeps the input precision through both bar and section averages.
pub trait Loudness: Copy + Default + std::ops::Add<Output = Self> + std::ops::Sub<Output = Self> + Into<f64> {
    fn mean(values: &[Self]) -> Self;
}

impl Loudness for f32 {
    fn mean(values: &[Self]) -> Self {
        crate::quantize::pairwise(values) / values.len() as f32
    }
}

impl Loudness for f64 {
    fn mean(values: &[Self]) -> Self {
        crate::quantize::pairwise(values) / values.len() as f64
    }
}

pub fn loudness<T: Loudness>(beats: &[f64], times: &[f64], rms: &[T]) -> Vec<T> {
    let frames = &times[..times.len().min(rms.len())];
    edges(beats)
        .unwrap_or_default()
        .windows(2)
        .map(|w| {
            let a = frames.partition_point(|&t| t < w[0]);
            let b = frames.partition_point(|&t| t < w[1]);
            if a >= b { T::default() } else { T::mean(&rms[a..b]) }
        })
        .collect()
}
