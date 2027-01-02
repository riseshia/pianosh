//! Find out what a recording is and write it down for the piano.

/// What is found out about a recording.
#[derive(serde::Deserialize, serde::Serialize)]
pub struct Analysis {
    pub kind: String,
    pub full: scoregen_core::session::Song,
    pub short: Option<scoregen_core::session::Song>,
}

/// Where the networks are.
pub struct Listener {
    /// Shipped with the app: the runtime library.
    shipped: std::path::PathBuf,
    /// Where what they have learned is downloaded to.
    fetched: std::path::PathBuf,
    /// Opened once, for there can be one in a process.
    models: std::sync::OnceLock<Result<scoregen_listen::model::Models, scoregen_core::message::Message>>,
}

/// Why an analysis did not come to an end.
pub enum Halt {
    /// The user has to agree to the download first.
    Unagreed,
    Failed(scoregen_core::message::Message),
}

impl<T: Into<scoregen_core::message::Message>> From<T> for Halt {
    fn from(error: T) -> Self {
        Self::Failed(error.into())
    }
}

pub struct Request<'a> {
    /// The recording, in the folder of the song.
    pub audio: &'a std::path::Path,
    pub kind: Option<scoregen_listen::Kind>,
    pub vocal: bool,
    /// Through which it can be stopped.
    pub task: &'a std::sync::Arc<scoregen_listen::task::Task>,
}

const HEARD_PIANO: &str = "heard-piano.json";
const HEARD_SONG: &str = "heard-song.json";
const HEARD_BAND: &str = "heard-band.json";
const HEARD_RESTS: &str = "heard-rests.json";

const RUNTIME: &str = if cfg!(windows) {
    "onnxruntime.dll"
} else if cfg!(target_os = "macos") {
    "libonnxruntime.dylib"
} else {
    "libonnxruntime.so"
};

pub fn kind(name: &str) -> Option<scoregen_listen::Kind> {
    match name {
        "piano" => Some(scoregen_listen::Kind::Piano),
        "instrumental" => Some(scoregen_listen::Kind::Instrumental),
        "band" => Some(scoregen_listen::Kind::Band),
        _ => None,
    }
}

fn name(kind: scoregen_listen::Kind) -> &'static str {
    match kind {
        scoregen_listen::Kind::Piano => "piano",
        scoregen_listen::Kind::Instrumental => "instrumental",
        scoregen_listen::Kind::Band => "band",
    }
}

/// The number of the way in which a score of this kind is written now.
pub fn way(kind: Option<&str>) -> u32 {
    match kind.and_then(crate::analysis::kind) {
        Some(scoregen_listen::Kind::Piano) => scoregen_core::build::TRANSCRIBING,
        _ => scoregen_core::build::ARRANGING,
    }
}

/// Whether a song of this kind can be written anew without hearing it again.
pub fn is_heard(song: &std::path::Path, kind: Option<&str>) -> bool {
    let needed: &[&str] = match kind.and_then(crate::analysis::kind) {
        Some(scoregen_listen::Kind::Piano) => &[HEARD_PIANO],
        _ => &[HEARD_SONG, HEARD_BAND, HEARD_RESTS],
    };
    needed.iter().all(|file| song.join(file).exists())
}

/// Whether chords were heard in a song, which a new score of it then has.
pub fn has_chords(song: &std::path::Path) -> bool {
    #[derive(serde::Deserialize)]
    struct Heard {
        chords: Vec<serde::de::IgnoredAny>,
    }
    let text = std::fs::read_to_string(song.join(HEARD_SONG)).unwrap_or_default();
    serde_json::from_str::<Heard>(&text).is_ok_and(|heard| !heard.chords.is_empty())
}

/// What was heard is kept, because hearing takes minutes and arranging it another way does not.
fn once<T: serde::Serialize + serde::de::DeserializeOwned>(
    store: &std::path::Path,
    hear: impl FnOnce() -> Result<T, Halt>,
) -> Result<T, Halt> {
    let known = std::fs::read_to_string(store)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    if let Some(known) = known {
        return Ok(known);
    }
    let heard = hear()?;
    crate::library::write(store, &heard)?;
    Ok(heard)
}

/// The beats alone are enough for a score, but whoever stops the analysis wants none.
fn or_without(
    counted: Result<Option<scoregen_core::beats::Counted>, Halt>,
    task: &scoregen_listen::task::Task,
) -> Result<Option<scoregen_core::beats::Counted>, scoregen_core::message::Message> {
    task.check()?;
    Ok(counted.unwrap_or_default())
}

fn download(done: u64, all: u64) -> scoregen_core::message::Message {
    if all < 100_000_000 {
        let megabytes = |bytes: u64| bytes.div_ceil(1_000_000);
        let amounts = format!("{} / {}", megabytes(done), megabytes(all));
        return scoregen_core::message::Message::with("step.download-small", amounts);
    }
    let gigabytes = |bytes: u64| bytes as f64 / 1e9;
    scoregen_core::message::Message::with(
        "step.download",
        format!("{:.2} / {:.2}", gigabytes(done), gigabytes(all)),
    )
}

impl Listener {
    pub fn new(shipped: std::path::PathBuf, fetched: std::path::PathBuf) -> Self {
        Self {
            shipped,
            fetched,
            models: std::sync::OnceLock::new(),
        }
    }

    /// Where the downloaded models are or will be.
    pub fn folder(&self) -> Result<&std::path::Path, scoregen_core::message::Message> {
        crate::weights::folder(&self.fetched)
    }

    /// Bytes that have been downloaded, and those still to come.
    pub fn amounts(&self) -> (u64, u64) {
        crate::weights::amounts(&self.fetched)
    }

    /// Whether an analysis can be made without a download.
    pub fn is_ready(&self) -> bool {
        !crate::weights::missing(&self.fetched)
    }

    /// Whether only the model for the bars is missing, and the user has not agreed to get it.
    pub fn lacks_bars(&self) -> bool {
        self.is_ready() && crate::weights::missing_bars(&self.fetched) && !crate::weights::agreed_to_bars(&self.fetched)
    }

    pub fn delete(&self) -> Result<(), scoregen_core::message::Message> {
        crate::weights::delete(&self.fetched)
    }

    pub fn agree(&self) -> Result<(), scoregen_core::message::Message> {
        crate::weights::agree(&self.fetched)
    }

    pub fn agreed(&self) -> bool {
        crate::weights::agreed(&self.fetched)
    }

    fn opened(&self) -> Result<&scoregen_listen::model::Models, scoregen_core::message::Message> {
        let open = || scoregen_listen::model::Models::new(&self.shipped.join(RUNTIME), &self.fetched, true);
        self.models.get_or_init(open).as_ref().map_err(Clone::clone)
    }

    /// The name of the graphics card that an analysis would use now, or why there is none.
    pub fn card(&self) -> Result<Option<String>, scoregen_core::message::Message> {
        scoregen_listen::device::card(self.opened()?)
    }

    /// Downloads them first if they are not there.
    fn models(
        &self,
        task: &std::sync::Arc<scoregen_listen::task::Task>,
        report: &impl Fn(scoregen_core::message::Message),
    ) -> Result<scoregen_listen::model::Models, Halt> {
        // Before the download, which takes long as well. If the runtime cannot be loaded, the analysis fails soon.
        if (self.agreed() || self.is_ready())
            && let Ok(models) = self.opened()
        {
            task.look_for_card(|| scoregen_listen::device::card(models).is_ok());
        }
        crate::weights::fetch(&self.fetched, task, |done, all| report(download(done, all)))?;
        Ok(self.opened()?.during(task))
    }

    /// The bars of a piano recording, with what is there already or needs no question.
    fn count_bars(
        &self,
        sound: impl FnOnce() -> Result<scoregen_listen::audio::Sound, scoregen_core::message::Message>,
        notes: &[scoregen_core::quantize::PerformedNote],
        task: &std::sync::Arc<scoregen_listen::task::Task>,
        report: &impl Fn(scoregen_core::message::Message),
    ) -> Result<Option<scoregen_core::beats::Counted>, Halt> {
        if !self.is_ready() {
            return Err(Halt::Unagreed);
        }
        crate::weights::fetch_bars(&self.fetched, task, |done, all| report(download(done, all)))?;
        let models = self.models(task, report)?;
        report("step.bars".into());
        Ok(scoregen_listen::count_bars(&models, &sound()?, notes)?)
    }

    fn lead(
        &self,
        sound: &scoregen_listen::audio::Sound,
        task: &std::sync::Arc<scoregen_listen::task::Task>,
        report: &impl Fn(scoregen_core::message::Message),
    ) -> Result<(scoregen_core::lead::Lead<f32>, scoregen_listen::Parts), Halt> {
        let models = self.models(task, report)?;
        report("step.listening".into());
        let heard = scoregen_listen::lead(&models, sound, |share| {
            report(scoregen_core::message::Message::with(
                "step.listening-share",
                format!("{:.0}", share * 100.0),
            ));
        })?;
        Ok(heard)
    }

    /// `report` is told what is being worked on.
    pub fn analyse(
        &self,
        request: &Request,
        report: impl Fn(scoregen_core::message::Message),
    ) -> Result<Analysis, Halt> {
        let sound = || {
            request.task.check()?;
            let sound = scoregen_listen::audio::read(request.audio)?;
            request.task.check()?;
            Ok::<_, scoregen_core::message::Message>(sound)
        };
        let kind = match request.kind {
            Some(kind) => kind,
            None => {
                let models = self.models(request.task, &report)?;
                report("step.kind".into());
                let mut separator = scoregen_listen::instruments::Separator::new(&models)?;
                scoregen_listen::instruments::kind(&mut separator, &scoregen_listen::instruments::ready(&sound()?))?
            }
        };
        let title = request.audio.file_stem().unwrap_or_default().to_string_lossy();
        let shapeless = "error.no-beat";
        if kind == scoregen_listen::Kind::Piano {
            let mut heard: scoregen_core::quantize::Transcription =
                once(&request.audio.with_file_name(HEARD_PIANO), || {
                    let models = self.models(request.task, &report)?;
                    report("step.transcribing".into());
                    Ok(scoregen_listen::transcribe(&models, &sound()?)?)
                })?;
            // Kept apart from the notes, for songs that were heard before the bars were.
            let counted = once(&request.audio.with_file_name("heard-bars.json"), || {
                self.count_bars(sound, &heard.notes, request.task, &report)
            });
            heard.counted = or_without(counted, request.task)?;
            report("step.bars".into());
            return Ok(Analysis {
                kind: name(kind).to_string(),
                full: scoregen_core::build::from_transcription(&title, &heard).ok_or(shapeless)?,
                short: None,
            });
        }
        // Not kept in a file, for they are large and only needed again if the analysis stops before the next step ends.
        let mut parts = None;
        let mut lead: scoregen_core::lead::Lead<f32> = once(&request.audio.with_file_name(HEARD_SONG), || {
            let (lead, found) = self.lead(&sound()?, request.task, &report)?;
            parts = Some(found);
            Ok(lead)
        })?;
        // Kept apart from the song, for songs that were heard before the parts were.
        let band: scoregen_core::lead::Band = once(&request.audio.with_file_name(HEARD_BAND), || {
            let models = self.models(request.task, &report)?;
            report("step.band".into());
            let parts = match parts {
                Some(parts) => parts,
                None => scoregen_listen::take_apart(&models, &sound()?)?.0,
            };
            Ok(scoregen_listen::band(&models, &parts)?)
        })?;
        lead.fills = once(&request.audio.with_file_name(HEARD_RESTS), || {
            Ok(scoregen_listen::passages(
                &self.models(request.task, &report)?,
                &sound()?,
                &band.others,
                &lead.rests(),
            )?)
        })?;
        lead.band = band;
        report("step.arranging".into());
        let mut lead = lead.with_steady_start().with_played_fifths().with_sung_thirds();
        if !request.vocal {
            lead.vocal.clear();
        }
        let sung = kind == scoregen_listen::Kind::Band && request.vocal;
        let full = scoregen_core::build::from_lead(&title, &lead, sung).ok_or(shapeless)?;
        Ok(Analysis {
            kind: name(kind).to_string(),
            short: scoregen_core::build::short_version(&full, &lead),
            full,
        })
    }
}

pub fn read(path: &std::path::Path) -> Result<Analysis, scoregen_core::message::Message> {
    let text =
        std::fs::read_to_string(path).map_err(|e| scoregen_core::message::Message::with("error.read-analysis", e))?;
    serde_json::from_str(&text).map_err(|e| scoregen_core::message::Message::with("error.read-analysis", e))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_small_download_is_told_in_megabytes() {
        let small = scoregen_core::message::Message::with("step.download-small", "1 / 8");
        assert_eq!(super::download(200_000, 7_974_664), small);
        let large = scoregen_core::message::Message::with("step.download", "0.20 / 2.99");
        assert_eq!(super::download(200_000_000, 2_990_000_000), large);
    }

    #[test]
    fn a_failure_to_find_the_bars_does_not_stop_the_conversion_but_the_user_does() {
        let task = scoregen_listen::task::Task::default();
        let failed = || Err(super::Halt::Failed("error.no-answer".into()));
        assert!(super::or_without(failed(), &task).unwrap().is_none());
        assert!(super::or_without(Err(super::Halt::Unagreed), &task).unwrap().is_none());
        task.stop();
        assert_eq!(super::or_without(failed(), &task).unwrap_err(), "song.cancelled".into());
    }
}
