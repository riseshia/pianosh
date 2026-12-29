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
    /// Shipped with the app: the runtime library and all networks but the weights of one.
    shipped: std::path::PathBuf,
    /// Where the rest is downloaded to.
    fetched: std::path::PathBuf,
    models: std::sync::OnceLock<Result<scoregen_listen::model::Models, String>>,
}

/// Why an analysis did not come to an end.
pub enum Halt {
    /// The user has to agree to the download first.
    Unagreed,
    Failed(String),
}

impl From<String> for Halt {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

impl From<&str> for Halt {
    fn from(error: &str) -> Self {
        Self::Failed(error.to_string())
    }
}

pub struct Request<'a> {
    /// The recording, in the folder of the song.
    pub audio: &'a std::path::Path,
    pub kind: Option<scoregen_listen::Kind>,
    pub vocal: bool,
}

const RUNTIME: &str = if cfg!(windows) {
    "onnxruntime.dll"
} else if cfg!(target_os = "macos") {
    "libonnxruntime.dylib"
} else {
    "libonnxruntime.so"
};

fn song_graphs() -> impl Iterator<Item = String> {
    let decoders = ["song_decoder.onnx", "song_decoder_card.onnx"].map(str::to_string);
    let part = |i| [format!("song_encoder_{i}.onnx"), format!("song_encoder_card_{i}.onnx")];
    decoders
        .into_iter()
        .chain((0..scoregen_listen::song::ENCODER_PARTS).flat_map(part))
}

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

    /// Whether a song needs a download first.
    pub fn incomplete(&self) -> bool {
        crate::weights::missing(&self.fetched)
    }

    /// Where the downloaded model is or will be.
    pub fn folder(&self) -> Result<&std::path::Path, String> {
        crate::weights::folder(&self.fetched)
    }

    pub fn bytes(&self) -> u64 {
        crate::weights::bytes(&self.fetched)
    }

    pub fn delete(&self) -> Result<(), String> {
        crate::weights::delete(&self.fetched)
    }

    pub fn agree(&self) -> Result<(), String> {
        crate::weights::agree(&self.fetched)
    }

    pub fn agreed(&self) -> bool {
        crate::weights::agreed(&self.fetched)
    }

    fn models(&self) -> Result<&scoregen_listen::model::Models, String> {
        let folders = vec![self.shipped.clone(), self.fetched.clone()];
        let open = || scoregen_listen::model::Models::new(&self.shipped.join(RUNTIME), folders, true);
        self.models.get_or_init(open).as_ref().map_err(Clone::clone)
    }

    fn lead(
        &self,
        sound: &scoregen_listen::audio::Sound,
        report: &impl Fn(&str),
    ) -> Result<scoregen_core::lead::Lead<f32>, Halt> {
        if self.incomplete() && !self.agreed() {
            return Err(Halt::Unagreed);
        }
        crate::weights::fetch(&self.fetched, |share| {
            report(&format!(
                "노래를 듣는 모델을 받는 중 {:.0}% (2.8GB, 처음 한 번만)",
                share * 100.0
            ));
        })?;
        for graph in song_graphs() {
            // A graph finds its weights only in its own folder. Copied each time, for the app may have been updated.
            std::fs::copy(self.shipped.join("song").join(&graph), self.fetched.join(&graph))
                .map_err(|e| format!("분석 모델을 준비하지 못했어요: {e}"))?;
        }
        report("원곡에서 멜로디와 화음을 뽑는 중");
        let lead = scoregen_listen::lead(self.models()?, sound, |share| {
            report(&format!("원곡에서 멜로디와 화음을 뽑는 중 {:.0}%", share * 100.0));
        })?;
        Ok(lead)
    }

    /// `report` is told, in words for the user, what is being worked on.
    pub fn analyse(&self, request: &Request, report: impl Fn(&str)) -> Result<Analysis, Halt> {
        let sound = || scoregen_listen::audio::read(request.audio);
        let kind = match request.kind {
            Some(kind) => kind,
            None => {
                report("피아노곡인지 밴드곡인지 알아보는 중");
                let mut separator = scoregen_listen::instruments::Separator::new(self.models()?)?;
                scoregen_listen::instruments::kind(&mut separator, &scoregen_listen::instruments::ready(&sound()?))?
            }
        };
        let title = request.audio.file_stem().unwrap_or_default().to_string_lossy();
        let shapeless = "박자를 찾지 못한 곡이에요.";
        if kind == scoregen_listen::Kind::Piano {
            let heard = once(&request.audio.with_file_name("heard-piano.json"), || {
                report("피아노 소리를 받아 적는 중");
                Ok(scoregen_listen::transcribe(self.models()?, &sound()?)?)
            })?;
            report("박자와 마디를 맞추는 중");
            return Ok(Analysis {
                kind: name(kind).to_string(),
                full: scoregen_core::build::from_transcription(&title, &heard).ok_or(shapeless)?,
                short: None,
            });
        }
        let mut lead = once(&request.audio.with_file_name("heard-song.json"), || {
            self.lead(&sound()?, &report)
        })?;
        report("피아노곡으로 편곡하는 중");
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

pub fn read(path: &std::path::Path) -> Result<Analysis, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("분석 결과를 읽지 못했어요: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("분석 결과를 읽지 못했어요: {e}"))
}
