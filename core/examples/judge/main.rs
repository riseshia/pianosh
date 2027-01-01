//! Finds the places in a score that a listener or player would complain about.
//!
//!     judge [-j <cores>] <song.lead.json> [person.piano.json] [song.voice.json]
//!     judge [-j <cores>] --all <folder> [--old] [--accept <why>]
//!
//! The first form lists the faults of one song. The second judges every `*.lead.json` in a folder and prints only what
//! is worse or better than in its baseline. It ends with 1 if something is worse, and with 2 if an analysis was not made
//! by the `listen` that is here now, unless `--old` allows that. `--accept` makes the present state the baseline.
//!
//! With COMPOSED set, it judges what the app does not use yet: the right hand of `right` over the left hand of the app.
//!
//! It works on half of the cores unless `-j` says how many. How hands hold the grips is kept in `target/grips.json`.
//!
//! `lead` and `piano` files are written by the example `hear` of `scoregen-listen`, for a song and for an arrangement of
//! it that a person plays. A `voice` file has the pitch of the singer alone, see `heard::Voice`.

mod arranged;
mod grips;
mod heard;
mod judged;
mod person;
mod score;
mod short;
mod songs;
mod version;

fn one(files: &[String]) -> Result<(), String> {
    let path = |name: &String| std::path::PathBuf::from(name);
    let lead = songs::read(&path(files.first().ok_or("which song?")?))?;
    let (lead, song) = judged::converted(lead).ok_or("a song needs beats and chords")?;
    let mut witnesses = judged::Witnesses::default();
    for file in &files[1..] {
        if file.ends_with(".voice.json") {
            witnesses.voice = Some(songs::read(&path(file))?);
        } else {
            witnesses.person = Some(songs::read(&path(file))?);
        }
    }
    let judgement = judged::judge(&lead, &song, &witnesses);
    let mut kinds = std::collections::BTreeMap::<(&str, &str), Vec<&score::Fault>>::new();
    for fault in &judgement.faults {
        kinds.entry((&fault.version, &fault.what)).or_default().push(fault);
    }
    for ((version, what), faults) in kinds {
        println!("{:>4}  {version}: {what}", faults.len());
        for f in faults {
            println!("        {}", songs::place(f));
        }
    }
    for (name, values) in &judgement.bustle {
        let row: Vec<_> = values.iter().map(|v| format!("{v:.1}")).collect();
        println!(
            "      left hand a second by {} bars, {name}: {}",
            score::BLOCK,
            row.join(" ")
        );
    }
    for (name, value) in &judgement.numbers {
        println!("{value:>6.2}  {name}");
    }
    Ok(())
}

/// Takes `-j` with its number out of the arguments.
fn cores(arguments: &mut Vec<String>) -> Result<(), String> {
    let Some(at) = arguments.iter().position(|a| a == "-j") else {
        return Ok(());
    };
    let count = arguments.get(at + 1).and_then(|n| n.parse().ok());
    scoregen_core::threads::use_cores(count.filter(|n| *n > 0).ok_or("-j needs a number of cores")?);
    arguments.drain(at..at + 2);
    Ok(())
}

fn judged(mut arguments: Vec<String>) -> Result<u8, String> {
    cores(&mut arguments)?;
    let grips = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/grips.json");
    grips::recall(&grips);
    let before = scoregen_core::pose::known().len();
    let code = match arguments.iter().position(|a| a == "--all") {
        Some(at) => songs::all(&arguments[at + 1..]),
        None => one(&arguments).map(|()| 0),
    }?;
    if scoregen_core::pose::known().len() > before {
        grips::keep(&grips).map_err(|e| format!("{}: {e}", grips.display()))?;
    }
    Ok(code)
}

fn main() -> std::process::ExitCode {
    match judged(std::env::args().skip(1).collect()) {
        Ok(code) => code.into(),
        Err(error) => {
            eprintln!("{error}");
            3.into()
        }
    }
}
