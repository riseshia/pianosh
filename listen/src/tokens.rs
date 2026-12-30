//! The words in which SheetSage2 writes a song down.

const START: u32 = 1;
pub const END: u32 = 2;
const ANSWER: u32 = 3;
/// Asks for times, bars, structure, key, full chords and melody of both singer and instruments.
pub const QUESTION: [u32; 8] = [START, 4, 5, 6, 7, 9, 11, ANSWER];

const SHIFT: std::ops::Range<u32> = 260..517;
const TIME: std::ops::Range<u32> = 517..30517;
const METER: std::ops::Range<u32> = 30517..30709;
const EIGHTH: std::ops::Range<u32> = 30709..30965;
const SECTION: std::ops::Range<u32> = 30965..30988;
const KEY: std::ops::Range<u32> = 30988..31012;
const CHORD: std::ops::Range<u32> = 31037..31398;
const PITCH: std::ops::Range<u32> = 31398..31654;
const DURATION: std::ops::Range<u32> = 31654..31678;

pub const TIMES_PER_SECOND: f64 = 100.0;
const LONGEST_SHIFT: u32 = 256;
const SHIFTS_IN_A_ROW: usize = 4;
/// Pitches from here on are played, not sung.
const INSTRUMENTAL: u32 = 128;

const DURATIONS: [u32; 24] = [
    1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048, 3072, 4096,
];
const SECTIONS: [&str; 23] = [
    "silence",
    "intro",
    "outro",
    "verse",
    "chorus",
    "bridge",
    "pre-chorus",
    "post-chorus",
    "interlude",
    "fade-out",
    "loop",
    "rap",
    "preshot",
    "irregular",
    "instrumental",
    "intro and verse",
    "pre-chorus and chorus",
    "verse and pre-chorus",
    "solo",
    "theme",
    "development",
    "variation",
    "pre-outro",
];
const ROOTS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// Each quality with its inversions, in the order of the vocabulary.
const QUALITIES: [(&str, &[&str]); 15] = [
    ("maj", &["/2", "/3", "/5", ""]),
    ("min", &["/2", "/b3", "/5", ""]),
    ("dim", &[""]),
    ("aug", &[""]),
    ("maj7", &["/3", "/5", "/7", ""]),
    ("min7", &["/b3", "/5", "/b7", ""]),
    ("7", &["/3", "/5", "/b7", ""]),
    ("hdim7", &[""]),
    ("dim7", &[""]),
    ("minmaj7", &[""]),
    ("sus2", &[""]),
    ("sus4", &[""]),
    ("sus4(b7)", &[""]),
    ("maj6", &[""]),
    ("min6", &[""]),
];

/// What a token tells about a moment, in the order in which it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    Time,
    Rhythm,
    Section,
    Key,
    Chord,
    Melody,
}

pub fn field(token: u32) -> Option<Field> {
    match token {
        t if TIME.contains(&t) => Some(Field::Time),
        t if METER.contains(&t) || EIGHTH.contains(&t) => Some(Field::Rhythm),
        t if SECTION.contains(&t) => Some(Field::Section),
        t if KEY.contains(&t) => Some(Field::Key),
        t if CHORD.contains(&t) => Some(Field::Chord),
        t if PITCH.contains(&t) || DURATION.contains(&t) => Some(Field::Melody),
        _ => None,
    }
}

pub fn time(token: u32) -> Option<f64> {
    TIME.contains(&token)
        .then(|| f64::from(token - TIME.start) / TIMES_PER_SECOND)
}

pub fn time_token(seconds: f64) -> u32 {
    let last = f64::from(TIME.end - TIME.start - 1);
    TIME.start + (seconds * TIMES_PER_SECOND).round_ties_even().clamp(0.0, last) as u32
}

pub fn meter(token: u32) -> Option<(i32, i32)> {
    let index = METER.contains(&token).then(|| token - METER.start)?;
    Some((index as i32 / 6 + 1, 1 << (index % 6)))
}

pub fn eighth(token: u32) -> Option<i32> {
    EIGHTH.contains(&token).then(|| (token - EIGHTH.start) as i32)
}

pub fn section(token: u32) -> Option<&'static str> {
    SECTION
        .contains(&token)
        .then(|| SECTIONS[(token - SECTION.start) as usize])
}

/// A label such as `A:min7/5`, or `N` for no chord.
pub fn chord(token: u32) -> Option<String> {
    let mut index = CHORD.contains(&token).then(|| (token - CHORD.start) as usize)?;
    if index == 0 {
        return Some("N".to_string());
    }
    index -= 1;
    for (quality, inversions) in QUALITIES {
        let size = ROOTS.len() * inversions.len();
        if index < size {
            let (root, inversion) = (ROOTS[index / inversions.len()], inversions[index % inversions.len()]);
            return Some(format!("{root}:{quality}{inversion}"));
        }
        index -= size;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub pitch: i32,
    pub sung: bool,
    pub steps: u32,
}

pub fn melody(tokens: &[u32]) -> Vec<Tone> {
    let mut found: Vec<Tone> = vec![];
    for &token in tokens {
        if PITCH.contains(&token) {
            let pitch = token - PITCH.start;
            found.push(Tone {
                pitch: (pitch % INSTRUMENTAL) as i32,
                sung: pitch < INSTRUMENTAL,
                steps: DURATIONS[0],
            });
        } else if let (true, Some(tone)) = (DURATION.contains(&token), found.last_mut()) {
            tone.steps = DURATIONS[(token - DURATION.start) as usize];
        }
    }
    found
}

/// One moment of a song: how many steps after the start it is, and what was written about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub step: u32,
    pub tokens: Vec<u32>,
}

impl Moment {
    pub fn of(&self, wanted: Field) -> impl Iterator<Item = u32> {
        self.tokens.iter().copied().filter(move |t| field(*t) == Some(wanted))
    }

    pub fn has(&self, wanted: Field) -> bool {
        self.of(wanted).next().is_some()
    }

    pub fn time(&self) -> Option<f64> {
        self.of(Field::Time).find_map(time)
    }
}

/// Reads what follows the question.
pub fn read(answer: &[u32]) -> Vec<Moment> {
    let mut found: Vec<Moment> = vec![];
    let mut step = 0;
    let mut moved = true;
    for &token in answer {
        if token == END {
            break;
        }
        if SHIFT.contains(&token) {
            step += token - SHIFT.start;
            moved = true;
        } else {
            if std::mem::take(&mut moved) {
                found.push(Moment { step, tokens: vec![] });
            }
            if let Some(moment) = found.last_mut() {
                moment.tokens.push(token);
            }
        }
    }
    found
}

/// The question and the beginning of an answer, for the model to go on from.
pub fn write(moments: &[Moment]) -> Vec<u32> {
    let mut tokens = QUESTION.to_vec();
    let mut step = 0;
    for moment in moments {
        let mut shift = moment.step - step;
        while shift > LONGEST_SHIFT {
            tokens.push(SHIFT.start + LONGEST_SHIFT);
            shift -= LONGEST_SHIFT;
        }
        tokens.push(SHIFT.start + shift);
        step = moment.step;
        let mut written = moment.tokens.clone();
        written.sort_by_key(|t| field(*t));
        tokens.extend(written);
    }
    tokens
}

/// Which tokens can follow the ones so far.
#[derive(Default)]
pub struct Grammar {
    shifts: usize,
    /// The last token since the last shift.
    last: Option<u32>,
    /// Whether this moment has its note, or is from the earlier window, where a new note would be thrown away.
    settled: bool,
}

impl Grammar {
    /// `told` is what a later window is told of the song so far.
    pub fn after(told: &[u32]) -> Self {
        let mut grammar = Self::default();
        for &token in told {
            grammar.take(token);
        }
        grammar.settled = !told.is_empty();
        grammar
    }

    pub fn take(&mut self, token: u32) {
        if PITCH.contains(&token) {
            self.settled = true;
        } else if SHIFT.contains(&token) && token > SHIFT.start {
            self.settled = false;
        }
        if SHIFT.contains(&token) {
            self.shifts += 1;
            self.last = None;
        } else {
            self.shifts = 0;
            self.last = Some(token);
        }
    }

    fn allowed(&self) -> Vec<std::ops::Range<u32>> {
        let mut allowed = vec![];
        if self.last.is_some() {
            allowed.push(END..END + 1);
        }
        if self.shifts < SHIFTS_IN_A_ROW {
            allowed.push(SHIFT);
        }
        match self.last {
            Some(t) if METER.contains(&t) => allowed.push(EIGHTH),
            Some(t) if PITCH.contains(&t) => allowed.extend([PITCH, DURATION]),
            last => {
                let last = last.and_then(field);
                for start in [TIME, METER, EIGHTH, SECTION, KEY, CHORD] {
                    if field(start.start) > last {
                        allowed.push(start);
                    }
                }
                allowed.push(PITCH);
            }
        }
        allowed
    }

    pub fn best(&self, scores: &[f32]) -> u32 {
        let candidates = self.allowed().into_iter().flatten();
        let better = |a: u32, b: u32| if scores[b as usize] > scores[a as usize] { b } else { a };
        let best = candidates.reduce(better).unwrap_or(END);
        self.nearly_sung(scores, best).unwrap_or(best)
    }

    /// What to write instead of going on by `shift` where a sung note is nearly as likely. The network is unsure of a
    /// call or a slide, though it is there.
    fn nearly_sung(&self, scores: &[f32], shift: u32) -> Option<u32> {
        /// Where the network is sure that nothing is sung, a note is far below this.
        const NOTE: f32 = 0.25;
        const SOONER: f32 = 0.1;
        let allowed = self.allowed();
        if self.settled || !(SHIFT.start + 1..SHIFT.end).contains(&shift) || !allowed.contains(&PITCH) {
            return None;
        }
        let weight = |t: u32| (scores[t as usize] - scores[shift as usize]).exp();
        let all: f32 = allowed.into_iter().flatten().map(weight).sum();
        let likeliest = |tokens: std::ops::Range<u32>, least: f32| {
            let best = tokens.max_by(|a, b| weight(*a).total_cmp(&weight(*b)));
            best.filter(|t| weight(*t) >= least * all)
        };
        let note = likeliest(PITCH, NOTE).filter(|t| *t < PITCH.start + INSTRUMENTAL)?;
        // The note may begin a little later. Then the network is asked again there.
        likeliest(SHIFT.start + 1..shift, SOONER).or(Some(note))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_follow_the_vocabulary() {
        let label = |i| chord(CHORD.start + i).unwrap();
        assert_eq!(label(0), "N");
        assert_eq!([label(1), label(4), label(5)], ["C:maj/2", "C:maj", "C#:maj/2"]);
        assert_eq!(label(360), "B:min6");
        assert_eq!(chord(CHORD.end), None);
        for token in CHORD.skip(1) {
            assert!(scoregen_core::lead::parse_chord(&chord(token).unwrap()).is_some());
        }
    }

    #[test]
    fn meters_follow_the_vocabulary() {
        assert_eq!(meter(METER.start), Some((1, 1)));
        assert_eq!(meter(METER.start + 3 * 6 + 2), Some((4, 4)));
        assert_eq!(meter(METER.end - 1), Some((32, 32)));
    }

    #[test]
    fn what_is_written_can_be_read() {
        let moments = vec![
            Moment {
                step: 0,
                tokens: vec![time_token(1.25), CHORD.start + 4, PITCH.start + 60, DURATION.start + 3],
            },
            Moment {
                step: 700,
                tokens: vec![PITCH.start + INSTRUMENTAL + 72],
            },
        ];
        let tokens = write(&moments);
        assert_eq!(tokens[..QUESTION.len()], QUESTION);
        assert_eq!(read(&tokens[QUESTION.len()..]), moments);
        assert_eq!(moments[0].time(), Some(1.25));
        let tones = melody(&moments[0].of(Field::Melody).collect::<Vec<_>>());
        assert_eq!(
            tones,
            [Tone {
                pitch: 60,
                sung: true,
                steps: 4
            }]
        );
        assert!(!melody(&moments[1].tokens)[0].sung);
    }

    #[test]
    fn grammar_keeps_the_order_of_fields() {
        let mut scores = vec![0.0; DURATION.end as usize];
        scores[TIME.start as usize] = 3.0;
        scores[EIGHTH.start as usize] = 2.0;
        scores[END as usize] = 1.0;
        let mut grammar = Grammar::default();
        // Nothing can end before something is said.
        scores[END as usize] = 9.0;
        assert_eq!(grammar.best(&scores), TIME.start);
        scores[END as usize] = 1.0;
        grammar.take(SHIFT.start);
        assert_eq!(grammar.best(&scores), TIME.start);
        grammar.take(TIME.start);
        assert_eq!(grammar.best(&scores), EIGHTH.start);
        grammar.take(KEY.start);
        assert_eq!(grammar.best(&scores), END);
        grammar.take(PITCH.start);
        scores[DURATION.start as usize] = 4.0;
        assert_eq!(grammar.best(&scores), DURATION.start);
    }

    /// The best token after `told` and `new`, for tokens with these chances.
    fn best(told: &[u32], new: &[u32], chances: &[(u32, f32)]) -> u32 {
        let mut scores = vec![f32::NEG_INFINITY; DURATION.end as usize];
        for (token, chance) in chances {
            scores[*token as usize] = chance.ln();
        }
        let mut grammar = Grammar::after(told);
        for token in new {
            grammar.take(*token);
        }
        grammar.best(&scores)
    }

    const REST: u32 = SHIFT.start + 4;
    const NOTE: u32 = PITCH.start + 78;
    const BEAT: u32 = EIGHTH.start;

    #[test]
    fn a_note_that_is_nearly_as_likely_as_a_rest_is_written() {
        let sooner = SHIFT.start + 1;
        assert_eq!(best(&[], &[BEAT], &[(REST, 0.6), (NOTE, 0.4)]), NOTE);
        assert_eq!(best(&[], &[BEAT], &[(REST, 0.5), (NOTE, 0.35), (sooner, 0.15)]), sooner);
        assert_eq!(best(&[], &[BEAT], &[(REST, 0.9), (NOTE, 0.1)]), REST);
    }

    #[test]
    fn many_unlikely_notes_are_no_note() {
        let mut chances = vec![(REST, 0.6)];
        chances.extend((0..8).map(|i| (NOTE + i, 0.05)));
        assert_eq!(best(&[], &[BEAT], &chances), REST);
    }

    #[test]
    fn a_likelier_instrument_is_no_singer() {
        let played = NOTE + INSTRUMENTAL;
        assert_eq!(best(&[], &[BEAT], &[(REST, 0.4), (played, 0.32), (NOTE, 0.28)]), REST);
    }

    #[test]
    fn a_moment_gets_one_note_at_most() {
        let chances = [(REST, 0.6), (NOTE, 0.4)];
        assert_eq!(best(&[], &[BEAT, NOTE], &chances), REST);
        // This stays at the same moment.
        assert_eq!(best(&[], &[BEAT, NOTE, SHIFT.start], &chances), REST);
        assert_eq!(best(&[], &[BEAT, NOTE, REST, BEAT], &chances), NOTE);
        assert_eq!(best(&[], &[BEAT], &[(SHIFT.start, 0.6), (NOTE, 0.4)]), SHIFT.start);
    }

    #[test]
    fn a_meter_is_not_followed_by_a_note() {
        assert_eq!(best(&[], &[METER.start], &[(REST, 0.6), (NOTE, 0.4)]), REST);
    }

    #[test]
    fn nothing_is_added_to_what_an_earlier_window_wrote() {
        let chances = [(REST, 0.6), (NOTE, 0.4)];
        assert_eq!(best(&[SHIFT.start, BEAT], &[], &chances), REST);
        assert_eq!(best(&[SHIFT.start, BEAT], &[REST, BEAT], &chances), NOTE);
    }
}
