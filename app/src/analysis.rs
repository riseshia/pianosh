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
        if (self.agreed() || self.amounts().1 == 0)
            && let Ok(models) = self.opened()
        {
            task.look_for_card(|| scoregen_listen::device::card(models).is_ok());
        }
        crate::weights::fetch(&self.fetched, task, |done, all| {
            let gigabytes = |bytes: u64| bytes as f64 / 1e9;
            report(scoregen_core::message::Message::with(
                "step.download",
                format!("{:.2} / {:.2}", gigabytes(done), gigabytes(all)),
            ));
        })?;
        Ok(self.opened()?.during(task))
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
            let heard = once(&request.audio.with_file_name("heard-piano.json"), || {
                let models = self.models(request.task, &report)?;
                report("step.transcribing".into());
                Ok(scoregen_listen::transcribe(&models, &sound()?)?)
            })?;
            report("step.bars".into());
            return Ok(Analysis {
                kind: name(kind).to_string(),
                full: scoregen_core::build::from_transcription(&title, &heard).ok_or(shapeless)?,
                short: None,
            });
        }
        // Not kept in a file, for they are large and only needed again if the analysis stops before the next step ends.
        let mut parts = None;
        let mut lead: scoregen_core::lead::Lead<f32> = once(&request.audio.with_file_name("heard-song.json"), || {
            let (lead, found) = self.lead(&sound()?, request.task, &report)?;
            parts = Some(found);
            Ok(lead)
        })?;
        // Kept apart from the song, for songs that were heard before the parts were.
        let band: scoregen_core::lead::Band = once(&request.audio.with_file_name("heard-band.json"), || {
            let models = self.models(request.task, &report)?;
            report("step.band".into());
            let parts = match parts {
                Some(parts) => parts,
                None => scoregen_listen::take_apart(&models, &sound()?)?.0,
            };
            Ok(scoregen_listen::band(&models, &parts)?)
        })?;
        lead.fills = once(&request.audio.with_file_name("heard-rests.json"), || {
            Ok(scoregen_listen::passages(
                &self.models(request.task, &report)?,
                &sound()?,
                &band.others,
                &lead.rests(),
            )?)
        })?;
        lead.band = band;
        report("step.arranging".into());
        let mut lead = lead.with_steady_start().with_played_fifths();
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
