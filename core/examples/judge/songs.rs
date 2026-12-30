//! Judges all songs of a folder and compares the result with an earlier one.

const BASELINE: &str = "baseline.jsonl";
const CHANGES: &str = "baseline.md";
/// Seconds that a fault may move and still be the same.
const SAME_PLACE: f64 = 0.3;
/// A fault that grows by less is still the same.
const WORSE: f64 = 1.25;
/// Files that `listen` needs but that do not decide what is heard.
const HARMLESS: [&str; 2] = ["src/device.rs", "src/task.rs"];

/// What is compared for the whole song: its name, which way is better, if any, and the least difference that counts.
const NUMBERS: [(&str, Option<f64>, f64); 12] = [
    ("clear singing that was heard as notes", Some(1.0), 0.01),
    ("sung notes as the voice alone has them", Some(1.0), 0.01),
    ("notes of the tune that a person plays too", Some(1.0), 0.01),
    ("left hand rises and falls with a person's", Some(1.0), 0.05),
    ("rhythm of the bass kept", Some(1.0), 0.02),
    ("effort of original", Some(-1.0), 0.03),
    ("effort of a little easier", Some(-1.0), 0.03),
    ("effort of easy", Some(-1.0), 0.03),
    ("effort of very easy", Some(-1.0), 0.03),
    (crate::short::REPEATED, Some(-1.0), 0.03),
    // An easier version has to leave something out.
    ("attacks of the left hand kept in a little easier", None, 0.05),
    ("attacks of the left hand kept in easy", None, 0.05),
];

/// One line of the baseline, so that a comparison of two baselines can be read.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(untagged)]
enum Line {
    Fault {
        song: String,
        #[serde(flatten)]
        fault: crate::score::Fault,
    },
    Number {
        song: String,
        number: String,
        value: f64,
    },
    /// What the song was judged by.
    Files {
        song: String,
        files: crate::version::Stamp,
    },
}

impl Line {
    fn song(&self) -> &str {
        match self {
            Line::Fault { song, .. } | Line::Number { song, .. } | Line::Files { song, .. } => song,
        }
    }
}

pub fn read<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn place(f: &crate::score::Fault) -> String {
    let detail = if f.detail.is_empty() {
        String::new()
    } else {
        format!(", {}", f.detail)
    };
    if f.bar == 0 {
        return format!("whole song{detail}");
    }
    format!("bar {} at {:.1} s{detail}", f.bar, f.at)
}

/// The files of `listen` that differ from those an analysis was made by. None if it does not say.
fn outdated(lead: &serde_json::Value) -> Result<Option<Vec<String>>, String> {
    let Some(stamp) = lead.get("listen") else {
        return Ok(None);
    };
    let stamp: crate::version::Stamp = serde_json::from_value(stamp.clone()).map_err(|e| e.to_string())?;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../listen");
    let mut now = crate::version::Stamp::new();
    for folder in ["src", "graphs"] {
        for entry in std::fs::read_dir(root.join(folder)).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            let name = format!("{folder}/{}", path.file_name().unwrap_or_default().to_string_lossy());
            if !HARMLESS.contains(&&*name) {
                let contents = std::fs::read(&path).map_err(|e| e.to_string())?;
                now.insert(name.clone(), crate::version::mark(&name, &contents));
            }
        }
    }
    let names: std::collections::BTreeSet<_> = now.keys().chain(stamp.keys()).collect();
    let differs = |name: &&&String| now.get(**name) != stamp.get(**name);
    Ok(Some(names.iter().filter(differs).map(|n| (*n).clone()).collect()))
}

/// Why the song should be heard again.
fn old(folder: &std::path::Path, song: &str) -> Result<Option<String>, String> {
    Ok(match outdated(&read(&folder.join(format!("{song}.lead.json")))?)? {
        None => Some("does not say which `listen` made it".to_string()),
        Some(files) if files.is_empty() => None,
        Some(files) => Some(format!("was made before {} changed", files.join(", "))),
    })
}

fn judged(folder: &std::path::Path, song: &str) -> Result<Vec<Line>, String> {
    let file = |kind: &str| folder.join(format!("{song}.{kind}.json"));
    let mut files = crate::version::Stamp::new();
    for kind in ["lead", "piano", "voice"] {
        if let Ok(contents) = std::fs::read(file(kind)) {
            files.insert(kind.to_string(), crate::version::mark(kind, &contents));
        }
    }
    let lead = read(&file("lead"))?;
    let (lead, score) = crate::judged::converted(lead).ok_or(format!("{song}: no beats or chords"))?;
    let witnesses = crate::judged::Witnesses {
        voice: file("voice").exists().then(|| read(&file("voice"))).transpose()?,
        person: file("piano").exists().then(|| read(&file("piano"))).transpose()?,
    };
    if witnesses.voice.as_ref().is_some_and(|v| !v.is_whole()) {
        return Err(format!("{song}.voice.json: pitch and level differ in length"));
    }
    let found = crate::judged::judge(&lead, &score, &witnesses);
    let song = song.to_string();
    let mut lines = vec![Line::Files {
        song: song.clone(),
        files,
    }];
    lines.extend(found.numbers.into_iter().map(|(number, value)| Line::Number {
        song: song.clone(),
        number,
        value: rounded(value),
    }));
    let mut faults = found.faults;
    let order = |f: &crate::score::Fault| (f.version.clone(), f.what.clone());
    faults.sort_by(|a, b| order(a).cmp(&order(b)).then(a.at.total_cmp(&b.at)));
    lines.extend(faults.into_iter().map(|fault| Line::Fault {
        song: song.clone(),
        fault: crate::score::Fault {
            at: rounded(fault.at),
            size: rounded(fault.size),
            ..fault
        },
    }));
    Ok(lines)
}

fn rounded(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// One line for each fault, or one for all of a kind if they are many.
fn listed(changes: Vec<Change>) -> Vec<String> {
    const MANY: usize = 5;
    let mut kinds = std::collections::BTreeMap::<(&str, String), Vec<Change>>::new();
    for change in changes {
        let kind = (change.0, format!("{}: {}", change.1.version, change.1.what));
        kinds.entry(kind).or_default().push(change);
    }
    let mut lines = vec![];
    for ((state, kind), changes) in kinds {
        if changes.len() <= MANY {
            lines.extend(
                changes
                    .iter()
                    .map(|(_, f, before)| format!("{state} {kind}, {}{before}", place(f))),
            );
            continue;
        }
        let mut ranges: Vec<(usize, usize, f64)> = vec![];
        for (_, f, _) in &changes {
            match ranges.last_mut() {
                Some(last) if (last.1..=last.1 + 1).contains(&f.bar) => last.1 = f.bar,
                _ => ranges.push((f.bar, f.bar, f.at)),
            }
        }
        let bars: Vec<_> = ranges
            .iter()
            .map(|&(first, last, at)| {
                let to = if last > first {
                    format!("-{last}")
                } else {
                    String::new()
                };
                format!("{first}{to} ({at:.1} s)")
            })
            .collect();
        lines.push(format!(
            "{state} {kind}, {} places, bars {}",
            changes.len(),
            bars.join(", ")
        ));
    }
    lines
}

/// `new`, `worse`, `less` or `gone`, the fault, and what it was before.
type Change = (&'static str, crate::score::Fault, String);

/// The lines to print. One line may stand for many faults, so those are counted.
struct Changes {
    worse: Vec<String>,
    better: Vec<String>,
    other: Vec<String>,
    counts: [usize; 2],
}

/// What is worse and what is better in a song than before.
fn compared(before: &[&Line], now: &[&Line]) -> Changes {
    let faults = |lines: &[&Line]| -> Vec<crate::score::Fault> {
        let faults = lines.iter().filter_map(|l| match l {
            Line::Fault { fault, .. } => Some(fault.clone()),
            _ => None,
        });
        faults.collect()
    };
    let numbers = |lines: &[&Line]| -> std::collections::BTreeMap<String, f64> {
        let numbers = lines.iter().filter_map(|l| match l {
            Line::Number { number, value, .. } => Some((number.clone(), *value)),
            _ => None,
        });
        numbers.collect()
    };
    let (mut worse, mut better) = (vec![], vec![]);
    let mut known = faults(before);
    for f in faults(now) {
        let is_same = |k: &crate::score::Fault| {
            k.version == f.version && k.what == f.what && (f.bar == 0 || (k.at - f.at).abs() < SAME_PLACE)
        };
        let nearest = (0..known.len())
            .filter(|i| is_same(&known[*i]))
            .min_by(|a, b| (known[*a].at - f.at).abs().total_cmp(&(known[*b].at - f.at).abs()));
        match nearest.map(|i| known.remove(i)) {
            None => worse.push(("new   ", f, String::new())),
            Some(k) if f.size > WORSE * k.size => worse.push(("worse ", f, format!(", before {}", k.detail))),
            Some(k) if k.size > WORSE * f.size => better.push(("less  ", f, format!(", before {}", k.detail))),
            Some(_) => {}
        }
    }
    better.extend(known.into_iter().map(|k| ("gone  ", k, String::new())));
    let counts = [worse.len(), better.len()];
    let (worse, better) = (listed(worse), listed(better));
    let mut changes = Changes {
        worse,
        better,
        other: vec![],
        counts,
    };
    let (before, now) = (numbers(before), numbers(now));
    for (name, better, least) in NUMBERS {
        let Some(was) = before.get(name) else { continue };
        let Some(is) = now.get(name) else {
            // The faults that need it would only seem to be gone.
            changes.worse.push(format!("number {name}: cannot be told any more"));
            changes.counts[0] += 1;
            continue;
        };
        if (is - was).abs() < least {
            continue;
        }
        let line = format!("number {name}: {is:.2} after {was:.2}");
        match better.map(|way| way * (is - was) > 0.0) {
            Some(true) => {
                changes.better.push(line);
                changes.counts[1] += 1;
            }
            Some(false) => {
                changes.worse.push(line);
                changes.counts[0] += 1;
            }
            None => changes.other.push(line),
        }
    }
    changes
}

pub fn all(arguments: &[String]) -> Result<u8, String> {
    let folder = std::path::Path::new(arguments.first().ok_or("which folder?")?);
    let has = |flag: &str| arguments.iter().position(|a| a == flag);
    let accepted = match has("--accept") {
        None => None,
        Some(i) => Some(arguments.get(i + 1).ok_or("--accept needs a reason")?),
    };
    let mut songs: Vec<String> = std::fs::read_dir(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .filter_map(|e| {
            e.ok()?
                .file_name()
                .to_str()?
                .strip_suffix(".lead.json")
                .map(String::from)
        })
        .collect();
    songs.sort();
    if songs.is_empty() {
        return Err(format!("no *.lead.json in {}", folder.display()));
    }
    let mut is_old = false;
    for song in &songs {
        if let Some(why) = old(folder, song)? {
            println!("OLD    {song}: the analysis {why}");
            is_old = true;
        }
    }
    if is_old && has("--old").is_none() {
        println!("Nothing was judged. Hear these songs again, or add --old to judge only what follows the hearing.");
        return Ok(2);
    }
    let results = std::thread::scope(|scope| {
        let work: Vec<_> = songs.iter().map(|s| scope.spawn(move || judged(folder, s))).collect();
        let done = work.into_iter().map(|w| w.join().expect("judging does not panic"));
        done.collect::<Result<Vec<_>, _>>()
    })?;
    let now: Vec<Line> = results.into_iter().flatten().collect();
    let store = folder.join(BASELINE);
    let before: Vec<Line> = match std::fs::read_to_string(&store) {
        Ok(text) => {
            let lines = text.lines().map(serde_json::from_str);
            lines
                .collect::<Result<_, _>>()
                .map_err(|e| format!("{}: {e}", store.display()))?
        }
        Err(_) if accepted.is_some() => vec![],
        Err(e) => return Err(format!("{}: {e}. Make it with --accept.", store.display())),
    };
    let mut report = String::new();
    let (mut worse, mut better) = (0, 0);
    let all: std::collections::BTreeSet<_> = before.iter().chain(&now).map(Line::song).collect();
    for song in all {
        let of = |lines: &'_ [Line]| lines.iter().filter(|l| l.song() == song).cloned().collect::<Vec<_>>();
        let (was, is) = (of(&before), of(&now));
        if is.is_empty() {
            worse += 1;
            report += &format!("\n== {song}\n  is not there any more\n");
            continue;
        }
        let mut changes = compared(&was.iter().collect::<Vec<_>>(), &is.iter().collect::<Vec<_>>());
        let files = |lines: &[Line]| {
            lines.iter().find_map(|l| match l {
                Line::Files { files, .. } => Some(files.clone()),
                _ => None,
            })
        };
        let (was, is) = (files(&was), files(&is));
        if changes.counts == [0, 0] && changes.other.is_empty() && was == is {
            continue;
        }
        report += &format!("\n== {song}\n");
        if was.is_none() {
            report += "  has no baseline yet\n";
        } else if was != is {
            report += "  the analysis or what it is compared with is another one than in the baseline\n";
        }
        // Its faults would only seem to be gone.
        let lacks = |kind: &&String| is.as_ref().is_some_and(|f| !f.contains_key(*kind));
        for kind in was.iter().flat_map(|f| f.keys()).filter(lacks) {
            changes.worse.push(format!("{song}.{kind}.json is missing"));
            changes.counts[0] += 1;
        }
        worse += changes.counts[0];
        better += changes.counts[1];
        for (mark, lines) in [('-', changes.worse), ('+', changes.better), (' ', changes.other)] {
            for line in lines {
                report += &format!("  {mark} {line}\n");
            }
        }
    }
    let open = now.iter().filter(|l| matches!(l, Line::Fault { .. })).count();
    let summary = format!(
        "{} songs, {worse} worse, {better} better, {open} open faults",
        songs.len()
    );
    print!("{report}");
    println!("{summary}");
    let Some(why) = accepted else {
        return Ok(u8::from(worse > 0));
    };
    let write = |path: &std::path::Path, text: String| {
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    let lines: Vec<_> = now
        .iter()
        .map(|l| serde_json::to_string(l).expect("lines are plain"))
        .collect();
    write(&store, lines.join("\n") + "\n")?;
    let changes = folder.join(CHANGES);
    let earlier = std::fs::read_to_string(&changes).unwrap_or_default();
    write(&changes, format!("# {why}\n\n{summary}\n{report}\n{earlier}"))?;
    println!("This is the baseline now. {} has what changed.", changes.display());
    Ok(0)
}
