//! Finds the places in a score that a listener or player would complain about.
//!
//!     judge <song.lead.json> [person.piano.json] [song.voice.json]
//!     judge --all <folder> [--old] [--accept <why>]
//!
//! The first form lists the faults of one song. The second judges every `*.lead.json` in a folder and prints only what
//! is worse or better than in its baseline. It ends with 1 if something is worse, and with 2 if an analysis was not made
//! by the `listen` that is here now, unless `--old` allows that. `--accept` makes the present state the baseline.
//!
//! `lead` and `piano` files are written by the example `hear` of `scoregen-listen`, for a song and for an arrangement of
//! it that a person plays. A `voice` file has the pitch of the singer alone, see `heard::Voice`.

mod arranged;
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

fn main() -> std::process::ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let done = match arguments.iter().position(|a| a == "--all") {
        Some(at) => songs::all(&arguments[at + 1..]),
        None => one(&arguments).map(|()| 0),
    };
    match done {
        Ok(code) => code.into(),
        Err(error) => {
            eprintln!("{error}");
            3.into()
        }
    }
}
