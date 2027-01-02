//! Write two hands as MusicXML.

const TICKS: i32 = crate::note::TICKS;

/// Lengths that one symbol can show: ticks, name, dots, and whether three take the time of two.
const VALUES: [Value; 14] = [
    Value::new(144, "whole", 1, false),
    Value::new(96, "whole", 0, false),
    Value::new(72, "half", 1, false),
    Value::new(48, "half", 0, false),
    Value::new(36, "quarter", 1, false),
    Value::new(24, "quarter", 0, false),
    Value::new(18, "eighth", 1, false),
    Value::new(16, "quarter", 0, true),
    Value::new(12, "eighth", 0, false),
    Value::new(9, "16th", 1, false),
    Value::new(8, "eighth", 0, true),
    Value::new(6, "16th", 0, false),
    Value::new(4, "16th", 0, true),
    Value::new(3, "32nd", 0, false),
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Value {
    ticks: i32,
    name: &'static str,
    dots: usize,
    triplet: bool,
}

impl Value {
    const fn new(ticks: i32, name: &'static str, dots: usize, triplet: bool) -> Self {
        Self {
            ticks,
            name,
            dots,
            triplet,
        }
    }

    fn beams(self) -> usize {
        match self.name {
            "eighth" => 1,
            "16th" => 2,
            "32nd" => 3,
            _ => 0,
        }
    }
}

pub struct Score<'a> {
    /// What stands above the first line.
    pub title: &'a str,
    pub right: &'a [crate::note::Note],
    pub left: &'a [crate::note::Note],
    pub bars: &'a [crate::note::Bar],
    /// Sharps of each bar, or flats if negative.
    pub signatures: &'a [i32],
    pub seconds_per_beat: f64,
    /// The bars to write. The others still decide how notes are spelled and what is tied.
    pub shown: std::ops::Range<usize>,
    /// Positions from which the ending slows down, with the share of the normal tempo.
    pub slowing: &'a [(i32, f64)],
    /// Positions from which the song goes on at another tempo, with its share of the normal one.
    pub paces: &'a [(i32, f64)],
    /// Positions where the pedal is renewed.
    pub pedal: &'a [i32],
    /// Whether to ask for sixteenths long and short in turn.
    pub swings: bool,
    /// Another right and left hand. What is written differently from them gets the colour `CHANGED`.
    pub against: Option<&'a crate::arrange::HandPair>,
    /// The hand to print finger numbers for, if they are wanted.
    pub fingers_for: Option<crate::hand::Size>,
    /// The chords that were heard, for the spelling of notes outside the key.
    pub harmony: &'a [crate::restyle::Change],
    /// The chords to write above the staff.
    pub chords: &'a [crate::restyle::Change],
    /// Bars to mark as the start of a section, with what stands in the box.
    pub sections: &'a [(usize, String)],
}

pub const CHANGED: &str = "#D9540B";

/// What one voice does from one attack or rest to the next. A rest has no notes.
struct Piece {
    start: i32,
    end: i32,
    notes: Vec<crate::note::Note>,
    /// Where some of the notes end before the others, by pitch.
    earlier: std::collections::BTreeMap<i32, i32>,
    changed: Changed,
}

impl Piece {
    fn end_of(&self, pitch: i32) -> i32 {
        self.earlier.get(&pitch).copied().unwrap_or(self.end)
    }
}

#[derive(Clone, Default)]
enum Changed {
    #[default]
    Nothing,
    /// Pitches of the notes that are new or have another length.
    Pitches(std::collections::BTreeSet<i32>),
    /// Something else was played here, so that all of it reads differently.
    Everything,
}

impl Changed {
    fn has(&self, pitch: i32) -> bool {
        match self {
            Changed::Nothing => false,
            Changed::Pitches(pitches) => pitches.contains(&pitch),
            Changed::Everything => true,
        }
    }
}

/// One symbol. Positions count from the bar.
struct Symbol {
    start: i32,
    value: Value,
    notes: Vec<Printed>,
    rest_changed: bool,
    tied_before: bool,
    triplet_edge: Option<&'static str>,
    beams: Vec<&'static str>,
}

struct Printed {
    name: crate::spelling::Name,
    accidental: Option<&'static str>,
    /// Whether the accidental changes nothing and only helps the reader.
    reminds: bool,
    changed: bool,
    finger: Option<usize>,
    tied_after: bool,
}

/// The upper and the lower voice of the right hand, and the left hand.
fn voices(right: &[crate::note::Note], left: &[crate::note::Note], end: i32) -> [Vec<Piece>; 3] {
    /// A note that is let go this much after the next one is struck is still being held.
    const LATE: i32 = TICKS / 2;
    // Accompaniment that moves under a sustained melody note gets a voice of its own. How long a performed note is held
    // has to be guessed, because of the pedal.
    let melody: std::collections::BTreeSet<i32> = crate::arrange::melody_notes(right).iter().map(|n| n.start).collect();
    let holds =
        |n: &crate::note::Note, start: i32| n.onset == 0.0 && n.start < start && n.start + n.duration - start >= LATE;
    let is_under = |start: i32, group: &[crate::note::Note]| {
        let top = group[group.len() - 1].pitch;
        right.iter().any(|n| n.pitch > top && holds(n, start))
    };
    let (mut upper, mut lower): (Vec<_>, Vec<_>) = crate::note::group_by_start(right)
        .into_iter()
        .partition(|(start, group)| melody.contains(start) && !is_under(*start, group));
    // The hand lets go of a chord to go on below, and holds only the note on top of it.
    for (start, group) in &mut upper {
        let top = group[group.len() - 1];
        if group.len() > 1 && lower.iter().any(|(below, _)| holds(&top, *below)) {
            lower.push((*start, group.drain(..group.len() - 1).collect()));
        }
    }
    lower.sort_by_key(|(start, _)| *start);
    // Of tones that are let go before the rest of their chord, if that is on a beat or long before.
    let end_of = |piece: &Piece, n: &crate::note::Note| {
        let last = piece.notes.iter().max_by_key(|n| n.duration)?;
        let released = n.start + n.duration;
        let end = written_end(n.start, released, piece.end);
        let is_clear = released % TICKS == 0 || piece.end - released >= TICKS;
        (holds(last, released) && is_clear && end < piece.end).then_some(end)
    };
    let [upper, lower] = [upper, lower].map(|groups| {
        let mut voice = pieces(&groups, end);
        for piece in &mut voice {
            let ends = piece.notes.iter().map(|n| (n.pitch, end_of(piece, n)));
            piece.earlier = ends.filter_map(|(pitch, end)| Some((pitch, end?))).collect();
        }
        voice
    });
    [upper, lower, pieces(&crate::note::group_by_start(left), end)]
}

/// Find what is different in the voices of one staff. Where notes are gone, whatever is left in their place counts.
fn mark_changes(voices: &mut [Vec<Piece>], before: &[Vec<Piece>]) {
    type Written = std::collections::BTreeMap<(i32, i32), i32>;
    let written = |voices: &[Vec<Piece>]| -> Written {
        let pieces = voices.iter().flatten();
        pieces
            .flat_map(|p| p.notes.iter().map(|n| ((p.start, n.pitch), p.end_of(n.pitch))))
            .collect()
    };
    let (now, then) = (written(voices), written(before));
    for piece in voices.iter_mut().flatten() {
        let other = |n: &&crate::note::Note| then.get(&(piece.start, n.pitch)) != Some(&piece.end_of(n.pitch));
        let pitches: std::collections::BTreeSet<i32> = piece.notes.iter().filter(other).map(|n| n.pitch).collect();
        if !pitches.is_empty() {
            piece.changed = Changed::Pitches(pitches);
        }
    }
    for (voice, before) in voices.iter_mut().zip(before) {
        for rest in voice.iter_mut().filter(|p| p.notes.is_empty()) {
            // What sounded here may have begun earlier.
            if before
                .iter()
                .any(|p| !p.notes.is_empty() && p.start < rest.end && rest.start < p.end)
            {
                rest.changed = Changed::Everything;
            }
        }
    }
    let gone: std::collections::BTreeSet<i32> = then
        .keys()
        .filter(|key| !now.contains_key(key))
        .map(|(start, _)| *start)
        .collect();
    for start in gone {
        // A chord that lost a note rather than a melody note that is held above it.
        let place = |voice: &Vec<Piece>| voice.iter().position(|p| p.start <= start && start < p.end);
        let places: Vec<(usize, usize)> = voices
            .iter()
            .enumerate()
            .filter_map(|(v, all)| Some((v, place(all)?)))
            .collect();
        let nearest = places.iter().min_by_key(|(v, i)| {
            let piece = &voices[*v][*i];
            (piece.start != start || piece.notes.is_empty(), *v)
        });
        if let Some(&(v, i)) = nearest {
            voices[v][i].changed = Changed::Everything;
        }
    }
}

/// Performed lengths reflect touch and pedal. Readers expect rests to begin on beats, so shorter gaps are treated as
/// articulation.
fn written_end(start: i32, released: i32, following: i32) -> i32 {
    following.min((released + TICKS - 1).div_euclid(TICKS).max(start / TICKS + 1) * TICKS)
}

/// Turn attacks of one voice into pieces without gaps.
fn pieces(groups: &[(i32, Vec<crate::note::Note>)], end_of_piece: i32) -> Vec<Piece> {
    let mut found = vec![];
    let mut cursor = 0;
    for (i, (start, group)) in groups.iter().enumerate() {
        if *start > cursor {
            found.push(Piece {
                start: cursor,
                end: *start,
                notes: vec![],
                earlier: Default::default(),
                changed: Changed::Nothing,
            });
        }
        let following = groups.get(i + 1).map_or(end_of_piece, |(next, _)| *next);
        let released = start + group.iter().map(|n| n.duration).max().unwrap_or_default();
        let end = written_end(*start, released, following);
        found.push(Piece {
            start: *start,
            end,
            notes: group.clone(),
            earlier: Default::default(),
            changed: Changed::Nothing,
        });
        cursor = end;
    }
    if cursor < end_of_piece {
        found.push(Piece {
            start: cursor,
            end: end_of_piece,
            notes: vec![],
            earlier: Default::default(),
            changed: Changed::Nothing,
        });
    }
    found
}

/// The fewest symbols that add up to this many ticks. Off the beat the short ones come first, up to the beat.
fn values(start: i32, ticks: i32, beats: i32, rest: bool) -> Vec<Value> {
    // In printed scores, rests show the beats: one longer than a beat has a dot only where beats are counted in threes.
    let hides_beats =
        |v: &Value| rest && v.dots > 0 && v.ticks > TICKS && (beats % 3 != 0 || v.ticks % (3 * TICKS) != 0);
    let mut fewest: Vec<Option<Vec<Value>>> = vec![Some(vec![])];
    for sum in 1..=ticks as usize {
        let best = VALUES
            .iter()
            .filter(|v| v.ticks as usize <= sum && !hides_beats(v))
            .filter_map(|v| {
                let mut chosen = fewest[sum - v.ticks as usize].clone()?;
                chosen.push(*v);
                Some(chosen)
            })
            .min_by_key(Vec::len);
        fewest.push(best);
    }
    let mut chosen = fewest.pop().flatten().unwrap_or_default();
    chosen.sort_by_key(|v| if start % TICKS == 0 { -v.ticks } else { v.ticks });
    chosen
}

fn symbols(
    pieces: &[Piece],
    bar: crate::note::Bar,
    names: &crate::spelling::Names,
    fingers: &crate::finger_numbers::Numbers,
) -> Vec<Symbol> {
    let mut found = vec![];
    for piece in pieces {
        let (first, last) = (
            piece.start.max(bar.start) - bar.start,
            piece.end.min(bar.start + bar.beats * TICKS) - bar.start,
        );
        if first >= last {
            continue;
        }
        let inside = |end: &i32| (first + 1..last).contains(end);
        let mut cuts: Vec<i32> = piece
            .earlier
            .values()
            .map(|end| end - bar.start)
            .filter(inside)
            .collect();
        cuts.extend([first, last]);
        cuts.sort_unstable();
        cuts.dedup();
        let segments = cuts
            .windows(2)
            .flat_map(|w| crate::layout::written_segments(w[0], w[1], bar.beats, piece.notes.is_empty()));
        for (from, to) in segments {
            let mut at = from;
            for value in values(from, to - from, bar.beats, piece.notes.is_empty()) {
                let tied_before = !piece.notes.is_empty() && piece.start < bar.start + at;
                let sounding = piece.notes.iter().filter(|n| piece.end_of(n.pitch) > bar.start + at);
                let notes = sounding.map(|n| Printed {
                    name: names[&(n.start, n.pitch)],
                    accidental: None,
                    reminds: false,
                    changed: piece.changed.has(n.pitch),
                    finger: fingers.get(&(n.start, n.pitch)).copied().filter(|_| !tied_before),
                    tied_after: piece.end_of(n.pitch) > bar.start + at + value.ticks,
                });
                found.push(Symbol {
                    start: at,
                    value,
                    notes: notes.collect(),
                    rest_changed: matches!(piece.changed, Changed::Everything),
                    tied_before,
                    triplet_edge: None,
                    beams: vec![],
                });
                at += value.ticks;
            }
        }
    }
    found
}

fn bracket_triplets(symbols: &mut [Symbol]) {
    let mut i = 0;
    while i < symbols.len() {
        if !symbols[i].value.triplet {
            i += 1;
            continue;
        }
        let (first, mut length) = (i, 0);
        while i < symbols.len() && symbols[i].value.triplet && (length == 0 || length % TICKS != 0) {
            length += symbols[i].value.ticks;
            i += 1;
        }
        if i - first > 1 {
            symbols[first].triplet_edge = Some("start");
            symbols[i - 1].triplet_edge = Some("stop");
        }
    }
}

/// Join the short notes of each beat.
fn beam(symbols: &mut [Symbol]) {
    let joined = |a: &Symbol, b: &Symbol| {
        [a, b].iter().all(|s| !s.notes.is_empty() && s.value.beams() > 0) && a.start / TICKS == b.start / TICKS
    };
    for group in symbols.chunk_by_mut(joined) {
        let depths: Vec<usize> = group.iter().map(|s| s.value.beams()).collect();
        if group.len() < 2 {
            continue;
        }
        for (i, symbol) in group.iter_mut().enumerate() {
            symbol.beams = (1..=depths[i])
                .map(|level| {
                    let before = i > 0 && depths[i - 1] >= level;
                    let after = depths.get(i + 1).is_some_and(|d| *d >= level);
                    match (before, after) {
                        (true, true) => "continue",
                        (false, true) => "begin",
                        (true, false) => "end",
                        (false, false) if i == 0 => "forward hook",
                        (false, false) => "backward hook",
                    }
                })
                .collect();
        }
    }
}

/// For each line of a staff, by step and octave: a sign that readers still have in mind, and until when.
type Remembered = std::collections::BTreeMap<(char, i32), (i32, i32)>;

/// The signs that are outside the key where each line of the staff was last used. Positions count from the next bar.
fn remembered(voices: &[Vec<Symbol>], sharps: i32, length: i32) -> Remembered {
    /// Of 233 printed scores, more than half have a reminder up to this long after the sign, and fewer later.
    const REMINDED: i32 = 2 * TICKS;
    let mut symbols: Vec<&Symbol> = voices.iter().flatten().collect();
    symbols.sort_by_key(|s| s.start);
    let mut last = Remembered::new();
    for symbol in symbols {
        for crate::spelling::Name { step, alter, octave } in symbol.notes.iter().map(|n| n.name) {
            last.insert((step, octave), (alter, symbol.start - length + REMINDED));
        }
    }
    last.retain(|(step, _), (alter, _)| *alter != crate::spelling::alter_in_key(*step, sharps));
    last
}

/// Accidentals hold until the end of the bar for one line of a staff, whichever voice they are in.
fn mark_accidentals(voices: &mut [Vec<Symbol>], sharps: i32, mut remembered: Remembered) {
    let mut order: Vec<(i32, usize, usize)> = voices
        .iter()
        .enumerate()
        .flat_map(|(v, s)| s.iter().enumerate().map(move |(i, x)| (x.start, v, i)))
        .collect();
    order.sort_unstable();
    let mut in_force = std::collections::BTreeMap::new();
    let mut elsewhere = std::collections::BTreeMap::new();
    for (start, voice, index) in order {
        let symbol = &mut voices[voice][index];
        for printed in &mut symbol.notes {
            let crate::spelling::Name { step, alter, octave } = printed.name;
            let usual = crate::spelling::alter_in_key(step, sharps);
            let now = in_force.get(&(step, octave)).copied().unwrap_or(usual);
            // One that is only in force in another octave does not count, but leaves readers in doubt.
            let doubtful = !in_force.contains_key(&(step, octave)) && elsewhere.get(&step).is_some_and(|a| *a != alter);
            if symbol.tied_before {
                // It sounds on in this bar, also after a change of key.
                if alter != usual {
                    remembered.insert((step, octave), (alter, i32::MAX));
                }
                continue;
            }
            let before = remembered.remove(&(step, octave));
            let contradicts = before.is_some_and(|(sign, until)| sign != alter && start <= until);
            if now == alter && !doubtful && !contradicts {
                continue;
            }
            printed.accidental = Some(match alter {
                -2 => "flat-flat",
                -1 => "flat",
                0 => "natural",
                1 => "sharp",
                _ => "double-sharp",
            });
            printed.reminds = now == alter;
            if now != alter || doubtful {
                in_force.insert((step, octave), alter);
                elsewhere.insert(step, alter);
            }
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

struct Voice {
    number: usize,
    staff: usize,
    /// Rests under the tune only take up room.
    hide_rests: bool,
}

fn write_symbol(out: &mut String, symbol: &Symbol, voice: &Voice, fermata: bool) {
    use std::fmt::Write;
    let count = symbol.notes.len().max(1);
    for i in 0..count {
        let printed = symbol.notes.get(i);
        let hidden = if printed.is_none() && voice.hide_rests {
            " print-object=\"no\""
        } else {
            ""
        };
        let colour = if printed.map_or(symbol.rest_changed, |p| p.changed) {
            format!(" color=\"{CHANGED}\"")
        } else {
            String::new()
        };
        let _ = write!(out, "<note{hidden}{colour}>");
        if i > 0 {
            out.push_str("<chord/>");
        }
        match printed {
            Some(Printed { name, .. }) => {
                let _ = write!(out, "<pitch><step>{}</step>", name.step);
                if name.alter != 0 {
                    let _ = write!(out, "<alter>{}</alter>", name.alter);
                }
                let _ = write!(out, "<octave>{}</octave></pitch>", name.octave);
            }
            None => out.push_str("<rest/>"),
        }
        let _ = write!(out, "<duration>{}</duration>", symbol.value.ticks);
        let ties = [
            (symbol.tied_before, "stop"),
            (printed.is_some_and(|p| p.tied_after), "start"),
        ];
        for (_, kind) in ties.iter().filter(|(tied, _)| *tied) {
            let _ = write!(out, "<tie type=\"{kind}\"/>");
        }
        let _ = write!(out, "<voice>{}</voice><type>{}</type>", voice.number, symbol.value.name);
        out.push_str(&"<dot/>".repeat(symbol.value.dots));
        if let Some(Printed {
            accidental: Some(accidental),
            reminds,
            ..
        }) = printed
        {
            let cautionary = if *reminds { " cautionary=\"yes\"" } else { "" };
            let _ = write!(out, "<accidental{cautionary}>{accidental}</accidental>");
        }
        if symbol.value.triplet {
            out.push_str(
                "<time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification>",
            );
        }
        let _ = write!(out, "<staff>{}</staff>", voice.staff);
        if i == 0 {
            for (level, kind) in symbol.beams.iter().enumerate() {
                let _ = write!(out, "<beam number=\"{}\">{kind}</beam>", level + 1);
            }
        }
        let mut notations = String::new();
        for (_, kind) in ties.iter().filter(|(tied, _)| *tied) {
            let _ = write!(notations, "<tied type=\"{kind}\"/>");
        }
        if i == 0 {
            if let Some(edge) = symbol.triplet_edge {
                let _ = write!(notations, "<tuplet type=\"{edge}\"/>");
            }
            if fermata {
                notations.push_str("<fermata/>");
            }
        }
        if let Some(finger) = printed.and_then(|p| p.finger) {
            let placement = if voice.staff == 1 { "above" } else { "below" };
            let _ = write!(
                notations,
                "<technical><fingering placement=\"{placement}\">{finger}</fingering></technical>"
            );
        }
        if !notations.is_empty() {
            let _ = write!(out, "<notations>{notations}</notations>");
        }
        out.push_str("</note>");
    }
}

fn direction(placement: &str, content: &str, offset: i32, staff: usize, sound: Option<i64>) -> String {
    let sound = sound
        .map(|tempo| format!("<sound tempo=\"{tempo}\"/>"))
        .unwrap_or_default();
    format!(
        "<direction placement=\"{placement}\"><direction-type>{content}</direction-type><offset>{offset}</offset>\
         <staff>{staff}</staff>{sound}</direction>"
    )
}

impl Score<'_> {
    pub fn to_musicxml(&self) -> String {
        use std::fmt::Write;
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 \
             Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n<score-partwise version=\"4.0\"><work><work-title>{}\
             </work-title></work><identification><encoding><software>pianosh</software></encoding></identification><part-list><score-part id=\"P1\"><part-name/></score-part></part-list>\
             <part id=\"P1\">\n",
            escape(self.title)
        );
        let end = self.bars.last().map_or(0, |b| b.start + b.beats * TICKS);
        let every = [self.right, self.left].concat();
        let names = crate::spelling::spell(&every, self.bars, self.signatures, self.harmony);
        let mut voices = voices(self.right, self.left, end);
        if let Some((right, left)) = self.against {
            let before = crate::score::voices(right, left, end);
            mark_changes(&mut voices[..2], &before[..2]);
            mark_changes(&mut voices[2..], &before[2..]);
        }
        let fingers = [
            (self.right, crate::note::Hand::Right),
            (self.left, crate::note::Hand::Left),
        ]
        .map(|(notes, hand)| {
            self.fingers_for.map_or_else(Default::default, |size| {
                crate::finger_numbers::finger_numbers(notes, hand, size, self.seconds_per_beat, self.bars, &names)
            })
        });
        for index in self.shown.clone() {
            let number = index + crate::note::first_number(self.bars);
            let implicit = if number == 0 { " implicit=\"yes\"" } else { "" };
            let _ = write!(out, "<measure number=\"{number}\"{implicit}>");
            self.write_attributes(&mut out, index);
            self.write_directions(&mut out, index);
            self.write_chords(&mut out, index);
            self.write_voices(&mut out, index, &voices, &names, &fingers);
            self.write_barline(&mut out, index);
            out.push_str("</measure>\n");
        }
        out.push_str("</part></score-partwise>\n");
        out
    }

    fn write_attributes(&self, out: &mut String, index: usize) {
        use std::fmt::Write;
        let first = index == self.shown.start;
        // What comes before the first full bar has the meter of the song, not one of its own.
        let meter = |index: usize| {
            if index == 0 && crate::note::first_number(self.bars) == 0 {
                crate::note::usual_beats(self.bars)
            } else {
                self.bars[index].beats
            }
        };
        let (key, beats) = (self.signatures[index], meter(index));
        let (new_key, new_time) = (
            first || self.signatures[index - 1] != key,
            first || meter(index - 1) != beats,
        );
        if !new_key && !new_time {
            return;
        }
        out.push_str("<attributes>");
        if first {
            let _ = write!(out, "<divisions>{TICKS}</divisions>");
        }
        if new_key {
            let _ = write!(out, "<key><fifths>{key}</fifths></key>");
        }
        if new_time {
            let _ = write!(out, "<time><beats>{beats}</beats><beat-type>4</beat-type></time>");
        }
        if first {
            out.push_str(
                "<staves>2</staves><clef number=\"1\"><sign>G</sign><line>2</line></clef>\
                 <clef number=\"2\"><sign>F</sign><line>4</line></clef>",
            );
        }
        out.push_str("</attributes>");
    }

    fn write_barline(&self, out: &mut String, index: usize) {
        let style = match self.signatures.get(index + 1) {
            None => "light-heavy",
            Some(key) if *key != self.signatures[index] => "light-light",
            Some(_) => return,
        };
        out.push_str(&format!(
            "<barline location=\"right\"><bar-style>{style}</bar-style></barline>"
        ));
    }

    fn write_directions(&self, out: &mut String, index: usize) {
        let bar = self.bars[index];
        let inside = |position: &i32| (bar.start..bar.start + bar.beats * TICKS).contains(position);
        for (_, letter) in self.sections.iter().filter(|(first, _)| *first == index) {
            let mark = format!("<rehearsal enclosure=\"square\">{letter}</rehearsal>");
            out.push_str(&direction("above", &mark, 0, 1, None));
        }
        let tempo = 60.0 / self.seconds_per_beat;
        let begins = (index == 0 && self.paces.first().is_none_or(|p| p.0 > 0)).then_some((0, 1.0));
        for (position, share) in begins.iter().chain(self.paces).filter(|(p, _)| inside(p)) {
            let tempo = tempo * share;
            let mark =
                format!("<metronome><beat-unit>quarter</beat-unit><per-minute>{tempo:.0}</per-minute></metronome>");
            let played = Some(tempo.round_ties_even() as i64);
            out.push_str(&direction("above", &mark, position - bar.start, 1, played));
        }
        let tempo = tempo * self.paces.last().map_or(1.0, |p| p.1);
        if index == 0 && self.swings {
            out.push_str(&direction("above", "<words>Swing 16ths</words>", 0, 1, None));
        }
        for (i, (position, share)) in self.slowing.iter().enumerate().filter(|(_, (p, _))| inside(p)) {
            let words = if i == 0 {
                "<words>rit.</words>"
            } else {
                "<words></words>"
            };
            let slower = (tempo * share).round_ties_even() as i64;
            out.push_str(&direction("above", words, position - bar.start, 1, Some(slower)));
        }
        let first_shown = self.bars[self.shown.start].start;
        for change in self.pedal.iter().filter(|c| inside(c)) {
            let begins = self.pedal.iter().find(|c| **c >= first_shown) == Some(change);
            let mark = format!(
                "<pedal type=\"{}\" line=\"yes\"/>",
                if begins { "start" } else { "change" }
            );
            out.push_str(&direction("below", &mark, change - bar.start, 2, None));
        }
        let end_shown = crate::restyle::bar_end(self.bars[self.shown.end - 1]);
        for (first, last) in crate::layout::high_runs(self.right) {
            // The sign ends after the last of its notes.
            let released = self
                .right
                .iter()
                .filter(|n| n.start == last)
                .map(|n| n.start + n.duration)
                .max();
            let after = released.unwrap_or(last).min(self.next_attack(last));
            if after <= first_shown || first >= end_shown {
                continue;
            }
            for (position, kind) in [(first.max(first_shown), "down"), (after.min(end_shown) - 1, "stop")] {
                if inside(&position) {
                    let mark = format!("<octave-shift type=\"{kind}\" size=\"8\"/>");
                    out.push_str(&direction("above", &mark, position - bar.start, 1, None));
                }
            }
        }
    }

    /// A name stays in force until the next, so a chord that goes on has none.
    fn write_chords(&self, out: &mut String, index: usize) {
        use std::fmt::Write;
        let bar = self.bars[index];
        let letter = |out: &mut String, part: &str, (step, alter): (char, i32)| {
            let _ = write!(out, "<{part}><{part}-step>{step}</{part}-step>");
            if alter != 0 {
                let _ = write!(out, "<{part}-alter>{alter}</{part}-alter>");
            }
            let _ = write!(out, "</{part}>");
        };
        for (i, now) in self.chords.iter().enumerate() {
            let goes_on = |before: &crate::restyle::Change| {
                before.end == now.start && (&before.chord, before.bass) == (&now.chord, now.bass)
            };
            if !(bar.start..crate::restyle::bar_end(bar)).contains(&now.start) || i > 0 && goes_on(&self.chords[i - 1])
            {
                continue;
            }
            let Some(name) = crate::chord_names::chord_name(&now.chord, now.bass, self.signatures[index]) else {
                continue;
            };
            out.push_str("<harmony placement=\"above\">");
            letter(out, "root", name.root);
            let _ = write!(out, "<kind text=\"{}\">{}</kind>", name.kind, name.musicxml_kind);
            if let Some(bass) = name.bass {
                letter(out, "bass", bass);
            }
            let _ = write!(
                out,
                "<offset>{}</offset><staff>1</staff></harmony>",
                now.start - bar.start
            );
        }
    }

    fn next_attack(&self, position: i32) -> i32 {
        self.right
            .iter()
            .map(|n| n.start)
            .filter(|s| *s > position)
            .min()
            .unwrap_or(i32::MAX)
    }

    fn write_voices(
        &self,
        out: &mut String,
        index: usize,
        voices: &[Vec<Piece>; 3],
        names: &crate::spelling::Names,
        fingers: &[crate::finger_numbers::Numbers; 2],
    ) {
        use std::fmt::Write;
        let bar = self.bars[index];
        let length = bar.beats * TICKS;
        let last_bar = index + 1 == self.bars.len();
        let [upper, lower, left] = voices;
        let two = lower
            .iter()
            .any(|p| !p.notes.is_empty() && p.start < bar.start + length && p.end > bar.start);
        let staves = |bar: crate::note::Bar| {
            let right = [upper, lower].map(|voice| symbols(voice, bar, names, &fingers[0]));
            [Vec::from(right), vec![symbols(left, bar, names, &fingers[1])]]
        };
        let [mut right, mut left] = staves(bar);
        if !two {
            right.truncate(1);
        }
        // Where the bar before is left out, a tie from it has no beginning and carries no accidental over.
        if index > 0 && index == self.shown.start {
            let symbols = right.iter_mut().chain(&mut left).flatten();
            symbols.filter(|s| s.start == 0).for_each(|s| s.tied_before = false);
        }
        let before = index.checked_sub(1).map(|i| (staves(self.bars[i]), i));
        let [right_before, left_before] = before.map_or_else(Default::default, |(staves, i)| {
            staves.map(|voices| remembered(&voices, self.signatures[i], self.bars[i].beats * TICKS))
        });
        for (staff, mut staff_voices, before) in [(1, right, right_before), (2, left, left_before)] {
            mark_accidentals(&mut staff_voices, self.signatures[index], before);
            for (i, mut symbols) in staff_voices.into_iter().enumerate() {
                bracket_triplets(&mut symbols);
                beam(&mut symbols);
                if staff == 2 || i > 0 {
                    let _ = write!(out, "<backup><duration>{length}</duration></backup>");
                }
                let voice = Voice {
                    number: 4 * (staff - 1) + i + 1,
                    staff,
                    hide_rests: i > 0,
                };
                let closing = (last_bar && !self.slowing.is_empty() && i == 0)
                    .then(|| symbols.iter().rposition(|s| !s.notes.is_empty()))
                    .flatten();
                for (k, symbol) in symbols.iter().enumerate() {
                    write_symbol(out, symbol, &voice, closing == Some(k));
                }
            }
        }
        let pedalled = |c: &i32| *c >= self.bars[self.shown.start].start && *c < bar.start + length;
        if index + 1 == self.shown.end && self.pedal.iter().any(pedalled) {
            out.push_str(&direction("below", "<pedal type=\"stop\" line=\"yes\"/>", 0, 2, None));
        }
    }
}
