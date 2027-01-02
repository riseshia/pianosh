//! What a reader finds in the written score.

fn note(start: i32, duration: i32, pitch: i32) -> scoregen_core::note::Note {
    scoregen_core::note::Note {
        start,
        duration,
        pitch,
        velocity: 80,
        onset: 0.0,
    }
}

/// The notes and rests of a right hand in C, without line breaks, from bars of four beats.
fn written(right: &[scoregen_core::note::Note], bars: i32) -> Vec<String> {
    excerpt(right, bars, 0..bars as usize)
}

fn excerpt(right: &[scoregen_core::note::Note], bars: i32, shown: std::ops::Range<usize>) -> Vec<String> {
    let xml = musicxml(right, &vec![0; bars as usize], shown);
    assert!(xml.contains("<work-title>Tom &amp; Jerry &lt;1&gt;</work-title>"));
    let symbols = xml.split("<note").skip(1).filter(|n| n.contains("<staff>1</staff>"));
    symbols.map(str::to_string).collect()
}

fn musicxml(right: &[scoregen_core::note::Note], signatures: &[i32], shown: std::ops::Range<usize>) -> String {
    compared(right, None, signatures, shown)
}

fn compared(
    right: &[scoregen_core::note::Note],
    against: Option<&scoregen_core::arrange::HandPair>,
    signatures: &[i32],
    shown: std::ops::Range<usize>,
) -> String {
    let bars: Vec<_> = (0..)
        .take(signatures.len())
        .map(|i| scoregen_core::note::Bar {
            start: i * 96,
            beats: 4,
        })
        .collect();
    scoregen_core::score::Score {
        title: "Tom & Jerry <1>",
        right,
        left: &[],
        bars: &bars,
        signatures,
        seconds_per_beat: 0.5,
        shown,
        slowing: &[],
        paces: &[],
        pedal: &[],
        swings: false,
        against,
        fingers_for: None,
        harmony: &[],
        chords: &[],
        sections: &[],
    }
    .to_musicxml()
}

fn count(symbols: &[String], what: &str) -> usize {
    symbols.iter().filter(|s| s.contains(what)).count()
}

/// Which of the notes and rests of one bar are marked as changed.
fn marked(now: &[scoregen_core::note::Note], before: &[scoregen_core::note::Note]) -> Vec<bool> {
    let xml = compared(now, Some(&(before.to_vec(), vec![])), &[0], 0..1);
    let symbols = xml.split("<note").skip(1).filter(|n| n.contains("<staff>1</staff>"));
    symbols.map(|n| n.starts_with(" color=")).collect()
}

#[test]
fn only_what_is_written_differently_is_marked() {
    let quarters = [note(0, 24, 72), note(24, 24, 74), note(48, 24, 76), note(72, 24, 77)];
    assert_eq!(marked(&quarters, &quarters), [false; 4]);
    let mut other = quarters;
    other[1].pitch = 71;
    assert_eq!(marked(&other, &quarters), [false, true, false, false]);
}

#[test]
fn places_where_notes_are_gone_are_marked() {
    let quarters = [note(0, 24, 72), note(24, 24, 74), note(48, 24, 76), note(72, 24, 77)];
    let chord = [&quarters[..], &[note(48, 24, 72)]].concat();
    assert_eq!(marked(&quarters, &chord), [false, false, true, false]);
    // A rest is left.
    assert_eq!(marked(&quarters[..3], &quarters), [false, false, false, true]);
    // So it is where a note is not held any more.
    assert_eq!(marked(&[note(0, 24, 72)], &[note(0, 96, 72)]), [true, true, true]);
    // The note before is held longer.
    let held = [quarters[0], note(24, 48, 74), quarters[3]];
    assert_eq!(marked(&held, &quarters), [false, true, false]);
}

#[test]
fn note_over_the_bar_line_is_tied() {
    let mut symbols = written(&[note(72, 48, 72), note(120, 72, 74)], 2);
    symbols.retain(|s| !s.contains("<rest/>"));
    assert!(symbols[0].contains("<tie type=\"start\"/>") && !symbols[0].contains("<tie type=\"stop\"/>"));
    assert!(symbols[1].contains("<tie type=\"stop\"/>") && !symbols[1].contains("<tie type=\"start\"/>"));
    assert_eq!(count(&symbols, "<tie "), 2);
}

/// How long the symbols are that show one note, in a bar of so many beats.
fn symbols_of(start: i32, duration: i32, beats: i32) -> Vec<i32> {
    let segments = scoregen_core::layout::written_segments(start, start + duration, beats, false);
    segments.iter().map(|(from, to)| to - from).collect()
}

#[test]
fn no_dotted_quarter_hides_the_middle_of_the_bar() {
    assert_eq!(symbols_of(24, 36, 4), [24, 12]);
    assert_eq!(symbols_of(24, 42, 4), [24, 18]);
    assert_eq!(symbols_of(48, 36, 6), [24, 12]);
    // Here it hides nothing.
    for (start, beats) in [(0, 4), (12, 4), (48, 4), (60, 4), (24, 3)] {
        assert_eq!(symbols_of(start, 36, beats), [36], "{start} of {beats}");
    }
    // These are read at a glance, and longer ones show their last beat.
    for (start, duration) in [(0, 72), (0, 96), (24, 48), (24, 72)] {
        assert_eq!(symbols_of(start, duration, 4), [duration]);
    }
    assert_eq!(symbols_of(24, 60, 4), [48, 12]);
}

#[test]
fn rests_longer_than_a_beat_have_no_dot() {
    let rests = |start: i32, end: i32| {
        let notes = [note(0, start, 72), note(end, 96 - end, 74)];
        let symbols = written(if start == 0 { &notes[1..] } else { &notes }, 1);
        let rests = symbols.iter().filter(|s| s.contains("<rest/>"));
        rests
            .map(|s| {
                assert!(!s.contains("<dot/>"));
                let (_, rest) = s.split_once("<duration>").unwrap();
                rest.split_once('<').unwrap().0.parse().unwrap()
            })
            .collect::<Vec<i32>>()
    };
    assert_eq!(rests(0, 36), [24, 12]);
    assert_eq!(rests(24, 60), [24, 12]);
    assert_eq!(rests(48, 84), [24, 12]);
    assert_eq!(rests(0, 72), [48, 24]);
    // Notes keep theirs.
    assert_eq!(count(&written(&[note(0, 36, 72), note(36, 60, 74)], 1), "<dot/>"), 1);
}

#[test]
fn a_silent_bar_of_three_beats_has_one_rest() {
    let bars = [scoregen_core::note::Bar { start: 0, beats: 3 }];
    let xml = scoregen_core::score::Score {
        title: "",
        right: &[note(0, 72, 72)],
        left: &[],
        bars: &bars,
        signatures: &[0],
        seconds_per_beat: 0.5,
        shown: 0..1,
        slowing: &[],
        paces: &[],
        pedal: &[],
        swings: false,
        against: None,
        fingers_for: None,
        harmony: &[],
        chords: &[],
        sections: &[],
    }
    .to_musicxml();
    assert_eq!(xml.matches("<rest/><duration>72</duration>").count(), 1);
}

#[test]
fn short_notes_are_beamed_by_the_beat() {
    let symbols = written(&(0..8).map(|i| note(i * 12, 12, 72 + i)).collect::<Vec<_>>(), 1);
    assert_eq!(count(&symbols, "<beam number=\"1\">begin</beam>"), 4);
    assert_eq!(count(&symbols, "<beam number=\"1\">end</beam>"), 4);
}

#[test]
fn dotted_rhythm_gets_a_hook() {
    let symbols = written(&[note(0, 18, 72), note(18, 6, 74), note(24, 72, 76)], 1);
    assert!(symbols[0].contains("<dot/>"));
    assert!(symbols[1].contains("<beam number=\"2\">backward hook</beam>"));
}

#[test]
fn triplets_are_bracketed_by_the_beat() {
    let symbols = written(&(0..12).map(|i| note(i * 8, 8, 72)).collect::<Vec<_>>(), 1);
    assert_eq!(count(&symbols, "<actual-notes>3</actual-notes>"), 12);
    assert_eq!(count(&symbols, "<tuplet type=\"start\"/>"), 4);
    assert_eq!(count(&symbols, "<tuplet type=\"stop\"/>"), 4);
}

#[test]
fn accidental_holds_until_the_end_of_the_bar() {
    // Two beats apart, or the notes around would change how they are spelled.
    let notes: Vec<_> = (0..)
        .zip([78, 78, 78, 77, 77, 77])
        .map(|(i, p)| note(i * 48, 48, p))
        .collect();
    let symbols = written(&notes, 3);
    let shown: Vec<_> = symbols.iter().map(|s| s.contains("<accidental>")).collect();
    assert_eq!(shown, [true, false, true, true, false, false]);
}

/// What the first note is called in a bar without signs, with the others after it in the same beat.
fn first_is_called(pitches: &[i32], chords: &[(i32, i32, &[i32])]) -> (char, i32) {
    let notes: Vec<_> = (0..).zip(pitches).map(|(i, p)| note(18 + i, 12, *p)).collect();
    let harmony: Vec<_> = chords
        .iter()
        .map(|&(start, end, chord)| scoregen_core::restyle::Change {
            start,
            end,
            bass: chord[0],
            chord: chord.to_vec(),
        })
        .collect();
    let bars = [scoregen_core::note::Bar { start: 0, beats: 4 }];
    let name = scoregen_core::spelling::spell(&notes, &bars, &[0], &harmony)[&(18, pitches[0])];
    (name.step, name.alter)
}

#[test]
fn a_reminder_follows_a_sign_in_the_bar_before() {
    // Of each note: n for a sign that is needed, r for a reminder.
    let signs = |notes: &[(i32, i32, i32)], signatures: &[i32]| -> String {
        let notes: Vec<_> = notes.iter().map(|n| note(n.0, n.1, n.2)).collect();
        let xml = musicxml(&notes, signatures, 0..signatures.len());
        let symbols = xml.split("<note").skip(1).filter(|n| n.contains("<pitch>"));
        let sign = |n: &str| match (
            n.contains("<accidental>"),
            n.contains("<accidental cautionary=\"yes\">"),
        ) {
            (true, _) => 'n',
            (_, true) => 'r',
            _ => '-',
        };
        symbols.map(sign).collect()
    };
    // More than a beat apart, or the notes around would change how they are spelled.
    let c = &[0, 0];
    assert_eq!(signs(&[(60, 36, 78), (96, 48, 77), (144, 48, 77)], c), "nr-");
    assert_eq!(signs(&[(60, 36, 78), (96, 96, 78)], c), "nn");
    // More than two beats later, in another octave, or after the bar has taken the sign back.
    assert_eq!(signs(&[(60, 36, 78), (96, 24, 72), (120, 72, 77)], c), "n--");
    assert_eq!(signs(&[(60, 36, 78), (96, 96, 65)], c), "n-");
    assert_eq!(signs(&[(24, 24, 78), (60, 36, 77), (96, 96, 77)], c), "nn-");
    // It sounds on over the bar line.
    assert_eq!(signs(&[(72, 96, 78), (168, 24, 77)], c), "n-r");
    // The new signature tells, but not of a note that still sounds.
    assert_eq!(signs(&[(60, 36, 77), (96, 96, 78)], &[0, 1]), "--");
    assert_eq!(signs(&[(60, 36, 78), (96, 96, 77)], &[1, 0]), "--");
    assert_eq!(signs(&[(72, 48, 78), (120, 72, 77)], &[1, 0]), "--r");
}

#[test]
fn notes_outside_the_key_are_called_as_in_their_chord() {
    let (e, f_minor, d_minor): (&[i32], &[i32], &[i32]) = (&[4, 8, 11], &[5, 8, 0], &[2, 5, 9]);
    let notes = [68, 64, 71, 65, 72, 77, 60];
    assert_eq!(first_is_called(&notes, &[(0, 96, e)]), ('G', 1));
    assert_eq!(first_is_called(&notes, &[(0, 96, f_minor)]), ('A', -1));
    // Struck before the beat on which its chord begins.
    assert_eq!(first_is_called(&notes, &[(0, 24, d_minor), (24, 96, e)]), ('G', 1));
    // Without its chord, the notes around it decide.
    for chords in [&[][..], &[(0, 96, d_minor)]] {
        assert_eq!(first_is_called(&notes, chords), ('A', -1));
        assert_eq!(first_is_called(&[68, 64, 71], chords), ('G', 1));
    }
}

#[test]
fn accompaniment_under_a_long_note_has_its_own_voice() {
    let symbols = written(&[note(0, 48, 84), note(24, 24, 64), note(48, 48, 83)], 1);
    assert_eq!(
        count(&symbols, "<voice>2</voice>"),
        count(&symbols, "print-object=\"no\"") + 1
    );
}

/// What the upper voice shows of the first note that is struck.
fn first_lasts(right: &[scoregen_core::note::Note]) -> usize {
    let symbols = written(right, 1);
    let upper = symbols.iter().filter(|s| s.contains("<voice>1</voice>"));
    let value = |s: &String| s.split("<duration>").nth(1)?.split('<').next()?.parse::<usize>().ok();
    let shown = upper.filter(|s| s.contains(&pitch(right[0].pitch)));
    shown.filter_map(value).sum()
}

fn pitch(midi: i32) -> String {
    let step = ["C", "", "D", "", "E", "F", "", "G", "", "A", "", "B"][midi.rem_euclid(12) as usize];
    format!("<step>{step}</step><octave>{}</octave>", midi / 12 - 1)
}

#[test]
fn a_held_note_is_written_as_long_as_it_is_held() {
    // Close below it, and also when it has been held for long.
    for low in [71, 67, 60] {
        assert_eq!(first_lasts(&[note(0, 96, 72), note(24, 24, low)]), 96, "{low}");
        assert_eq!(first_lasts(&[note(0, 96, 72), note(72, 24, low)]), 96, "{low}");
    }
}

#[test]
fn only_the_top_of_a_chord_is_held_while_the_hand_goes_on_below() {
    let chord = [note(0, 96, 72), note(0, 96, 67), note(0, 96, 64)];
    let symbols = written(&[&chord[..], &[note(48, 48, 67)]].concat(), 1);
    let is_upper = |midi: i32| -> Vec<bool> {
        let name = pitch(midi);
        let shown = symbols.iter().filter(|s| s.contains(&name));
        shown.map(|s| s.contains("<voice>1</voice>")).collect()
    };
    assert_eq!(is_upper(72), [true]);
    assert_eq!(is_upper(67), [false, false]);
    assert_eq!(count(&written(&chord, 1), "<voice>2</voice>"), 0);
}

/// In how many symbols each note is shown, and whether there is a second voice.
fn shown(right: &[scoregen_core::note::Note]) -> (Vec<usize>, bool) {
    let symbols = written(right, 2);
    let count_of = |n: &scoregen_core::note::Note| symbols.iter().filter(|s| s.contains(&pitch(n.pitch))).count();
    (
        right.iter().map(count_of).collect(),
        count(&symbols, "<voice>2</voice>") > 0,
    )
}

#[test]
fn only_the_held_tones_of_a_chord_are_tied() {
    // The old chord ends at the bar line, and one of its tones belongs to the next one as well.
    for (middle, low) in [(108, 12), (12, 108)] {
        let struck = [note(84, 108, 76), note(84, middle, 72), note(84, low, 67)];
        let symbols = |duration: i32| if duration > 12 { 2 } else { 1 };
        assert_eq!(shown(&struck), (vec![2, symbols(middle), symbols(low)], false));
    }
    // On a beat inside a half note.
    assert_eq!(shown(&[note(0, 48, 76), note(0, 24, 67)]), (vec![2, 1], false));
}

#[test]
fn a_chord_is_not_divided_beside_the_beat() {
    // The next note is struck a sixteenth after the beat.
    let struck = [note(0, 54, 76), note(0, 42, 67)];
    let whole = shown(&[&[note(0, 54, 76), note(0, 54, 67)][..], &[note(54, 42, 79)]].concat());
    assert_eq!(shown(&[&struck[..], &[note(54, 42, 79)]].concat()), whole);
}

#[test]
fn the_chord_below_a_held_note_ties_only_what_is_held() {
    let chord = [note(84, 108, 76), note(84, 12, 72), note(84, 48, 67)];
    let symbols = written(&[&chord[..], &[note(144, 48, 65)]].concat(), 2);
    let shown = |midi: i32| symbols.iter().filter(|s| s.contains(&pitch(midi))).count();
    assert_eq!((shown(76), shown(72), shown(67)), (2, 1, 2));
}

#[test]
fn chord_tones_that_are_let_go_a_little_earlier_stay_in_the_chord() {
    let lower = |right: &[scoregen_core::note::Note]| count(&written(right, 2), "<voice>2</voice>");
    assert_eq!(lower(&[note(0, 48, 76), note(0, 40, 67)]), 0);
    // Both are written up to the next note.
    assert_eq!(lower(&[note(0, 48, 76), note(0, 20, 67), note(24, 24, 79)]), 0);
    let performed = |n: scoregen_core::note::Note| scoregen_core::note::Note { onset: 1.0, ..n };
    assert_eq!(lower(&[performed(note(0, 96, 76)), performed(note(0, 24, 67))]), 0);
}

#[test]
fn a_tune_that_goes_down_stays_in_one_voice() {
    let two_voices = |right: &[scoregen_core::note::Note]| count(&written(right, 1), "<voice>2</voice>") > 0;
    assert!(!two_voices(&[note(0, 24, 72), note(24, 72, 67)]));
    // The first note is let go a little late.
    assert!(!two_voices(&[note(0, 30, 72), note(24, 72, 67)]));
    // A performed note seems to last as long as the pedal is down.
    let performed = |n: scoregen_core::note::Note| scoregen_core::note::Note { onset: 1.0, ..n };
    assert!(!two_voices(&[performed(note(0, 96, 72)), performed(note(24, 72, 67))]));
}

#[test]
fn bars_look_as_in_the_whole_score() {
    // What follows a note decides how it is spelled, also over the bar line.
    let notes = [note(0, 72, 76), note(72, 24, 80), note(96, 24, 81), note(120, 72, 80)];
    let whole = written(&notes, 2);
    let bars = [excerpt(&notes, 2, 0..1), excerpt(&notes, 2, 1..2)].concat();
    assert_eq!(bars, whole);
}

#[test]
fn barlines_show_a_new_key_and_the_end() {
    let styles = |shown| {
        let xml = musicxml(&[note(0, 288, 72)], &[0, 2, 2], shown);
        let measures = xml.split("</measure>").take(xml.matches("</measure>").count());
        measures
            .map(|m| (m.contains("light-light"), m.contains("light-heavy")))
            .collect::<Vec<_>>()
    };
    assert_eq!(styles(0..3), [(true, false), (false, false), (false, true)]);
    assert_eq!(styles(1..2), [(false, false)]);
}

#[test]
fn accidental_is_repeated_when_its_tie_is_cut_off() {
    let notes = [note(72, 48, 78), note(120, 72, 78)];
    let marked = |symbols: &[String]| symbols.iter().map(|s| s.contains("<accidental>")).collect::<Vec<_>>();
    let whole = written(&notes, 2);
    let second = excerpt(&notes, 2, 1..2);
    let before_bar_two = whole.len() - second.len();
    assert!(!marked(&whole)[before_bar_two]);
    assert!(marked(&second)[0]);
}

#[test]
fn no_tie_ends_that_has_not_begun() {
    // The first note is held through the second bar into the third.
    let notes = [note(72, 132, 72), note(204, 84, 74)];
    let ends = |shown| {
        let symbols = excerpt(&notes, 3, shown);
        let notes = symbols.iter().filter(|s| s.contains("<step>C</step>"));
        notes
            .map(|s| ["stop", "start"].map(|end| s.contains(&format!(" type=\"{end}\"/>"))))
            .collect::<Vec<_>>()
    };
    assert_eq!(ends(0..3), [[false, true], [true, true], [true, false]]);
    assert_eq!(ends(1..3), [[false, true], [true, false]]);
    assert_eq!(ends(2..3), [[false, false]]);
}

#[test]
fn finger_numbers_add_nothing_else() {
    // The second note is tied over the bar line.
    let right = [note(0, 72, 72), note(72, 48, 74), note(120, 24, 72)];
    let left = [note(0, 96, 48), note(96, 96, 36)];
    let bars = [0, 96].map(|start| scoregen_core::note::Bar { start, beats: 4 });
    let written = |fingers_for| {
        let score = scoregen_core::score::Score {
            title: "",
            right: &right,
            left: &left,
            bars: &bars,
            signatures: &[0, 0],
            seconds_per_beat: 0.5,
            shown: 0..2,
            slowing: &[],
            paces: &[],
            pedal: &[],
            swings: false,
            against: None,
            fingers_for,
            harmony: &[],
            chords: &[],
            sections: &[],
        };
        score.to_musicxml()
    };
    let (without, with) = (written(None), written(Some(scoregen_core::hand::Size::default())));
    let numbers: Vec<_> = with.split("<note").filter(|n| n.contains("<fingering")).collect();
    assert!(!without.contains("<fingering") && !numbers.is_empty());
    for number in &numbers {
        let place = if number.contains("<staff>1</staff>") {
            "above"
        } else {
            "below"
        };
        assert!(number.contains(&format!("<technical><fingering placement=\"{place}\">")));
        assert!(!number.contains("<tie type=\"stop\"/>"));
    }
    let mut left_out = with.clone();
    while let Some((before, rest)) = left_out.split_once("<technical>") {
        left_out = [before, rest.split_once("</technical>").unwrap().1].concat();
    }
    assert_eq!(left_out.replace("<notations></notations>", ""), without);
}

#[test]
fn an_upbeat_has_the_meter_of_the_song_and_is_not_counted() {
    let written = |lengths: &[i32]| {
        let mut start = 0;
        let bars = lengths.iter().map(|beats| {
            start += beats * 24;
            scoregen_core::note::Bar {
                start: start - beats * 24,
                beats: *beats,
            }
        });
        let bars: Vec<_> = bars.collect();
        let xml = scoregen_core::score::Score {
            title: "",
            right: &[note(0, 24, 72)],
            left: &[],
            bars: &bars,
            signatures: &vec![0; bars.len()],
            seconds_per_beat: 0.5,
            shown: 0..bars.len(),
            slowing: &[],
            paces: &[],
            pedal: &[],
            swings: false,
            against: None,
            fingers_for: None,
            harmony: &[],
            chords: &[],
            sections: &[],
        }
        .to_musicxml();
        let inside = |text: &str, tag: &str, end: &str| {
            let rest = text.split_once(tag)?.1;
            Some(rest.split_once(end)?.0.to_string())
        };
        let measures = xml.split("<measure ").skip(1);
        measures
            .map(|m| (inside(m, "number=", ">").unwrap(), inside(m, "<beats>", "<")))
            .collect::<Vec<_>>()
    };
    let bar = |number: &str, meter: Option<&str>| (number.to_string(), meter.map(str::to_string));
    let upbeat = "\"0\" implicit=\"yes\"";
    assert_eq!(
        written(&[1, 4, 4, 2, 4]),
        [
            bar(upbeat, Some("4")),
            bar("\"1\"", None),
            bar("\"2\"", None),
            bar("\"3\"", Some("2")),
            bar("\"4\"", Some("4")),
        ]
    );
    // A bar of another meter comes later and is counted.
    assert_eq!(written(&[3, 3, 2])[0], bar("\"1\"", Some("3")));
}
