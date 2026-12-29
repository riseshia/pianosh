//! Songs the user has added, each in a folder of its own.

#[derive(Clone, serde::Deserialize, serde::Serialize)]
struct Entry {
    title: String,
    #[serde(default)]
    composer: String,
    /// None for the name in the settings.
    #[serde(default)]
    arranger: Option<String>,
    audio: String,
    /// Not known before the analysis.
    kind: Option<String>,
    /// Whether the singer's tune is in the score.
    vocal: bool,
    /// Seconds since 1970.
    added: u64,
    ready: bool,
    short: bool,
}

#[derive(Clone, serde::Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Status {
    Ready,
    Waiting,
    Working {
        step: scoregen_core::message::Message,
        since: u64,
    },
    /// Until the user agrees to the download.
    Unagreed,
    Failed {
        error: scoregen_core::message::Message,
    },
}

#[derive(serde::Serialize)]
pub struct Listed {
    id: String,
    title: String,
    composer: String,
    arranger: Option<String>,
    kind: Option<String>,
    vocal: bool,
    short: bool,
    #[serde(flatten)]
    status: Status,
}

/// What the editor shows.
#[derive(serde::Serialize)]
pub struct Opened {
    #[serde(flatten)]
    state: scoregen_core::session::State,
    arrangements: scoregen_core::session::Arrangements,
}

/// How much of the model for songs has been downloaded.
#[derive(serde::Serialize)]
pub struct Model {
    bytes: u64,
    complete: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Version {
    Full,
    Short,
}

impl Version {
    fn file(self) -> &'static str {
        match self {
            Self::Full => "full.json",
            Self::Short => "short.json",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Full => Self::Short,
            Self::Short => Self::Full,
        }
    }
}

type Sessions = std::collections::HashMap<
    (String, crate::library::Version),
    std::sync::Arc<std::sync::Mutex<scoregen_core::session::Session>>,
>;

struct Song {
    entry: Entry,
    status: Status,
}

pub struct Library {
    folder: std::path::PathBuf,
    songs: std::sync::Mutex<std::collections::HashMap<String, Song>>,
    sessions: std::sync::Mutex<Sessions>,
    waiting: std::sync::mpsc::Sender<String>,
    listener: crate::analysis::Listener,
    reach: std::sync::Mutex<scoregen_core::hand::Reach>,
}

/// How far the player's hand reaches.
const HAND: &str = "hand.json";
const GONE: &str = "error.no-such-song";
const BUSY: &str = "error.busy";

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Replace a file in one step, so that a crash cannot leave half of it.
pub fn write(path: &std::path::Path, value: &impl serde::Serialize) -> Result<(), scoregen_core::message::Message> {
    let text = serde_json::to_string(value).map_err(|e| scoregen_core::message::Message::with("error.other", e))?;
    let half = path.with_extension("part");
    std::fs::write(&half, text)
        .and_then(|()| std::fs::rename(&half, path))
        .map_err(|e| scoregen_core::message::Message::with("error.save", e))
}

impl Library {
    pub fn open(
        folder: std::path::PathBuf,
        listener: crate::analysis::Listener,
    ) -> Result<std::sync::Arc<Self>, scoregen_core::message::Message> {
        std::fs::create_dir_all(&folder)
            .map_err(|e| scoregen_core::message::Message::with("error.other", format!("{}: {e}", folder.display())))?;
        let mut songs = std::collections::HashMap::new();
        for item in std::fs::read_dir(&folder)
            .map_err(|e| scoregen_core::message::Message::with("error.other", e))?
            .flatten()
        {
            let text = std::fs::read_to_string(item.path().join("song.json")).unwrap_or_default();
            if let Ok(entry) = serde_json::from_str::<Entry>(&text) {
                let status = if entry.ready { Status::Ready } else { Status::Waiting };
                songs.insert(item.file_name().to_string_lossy().into_owned(), Song { entry, status });
            }
        }
        let unfinished: Vec<_> = songs
            .iter()
            .filter(|(_, s)| !s.entry.ready)
            .map(|(id, _)| id.clone())
            .collect();
        let reach: scoregen_core::hand::Reach = std::fs::read_to_string(folder.join(HAND))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let (waiting, queue) = std::sync::mpsc::channel();
        let library = std::sync::Arc::new(Self {
            folder,
            songs: songs.into(),
            sessions: std::sync::Mutex::default(),
            waiting,
            listener,
            reach: reach.into(),
        });
        for id in unfinished {
            library.enqueue(&id);
        }
        // One worker, because two analyses at once would not fit on a graphics card.
        let worker = library.clone();
        std::thread::spawn(move || queue.iter().for_each(|id| worker.analyse(&id)));
        Ok(library)
    }

    /// Whether the first song of a band will have to wait for a download.
    pub fn incomplete(&self) -> bool {
        self.listener.incomplete()
    }

    pub fn model(&self) -> Model {
        Model {
            bytes: self.listener.bytes(),
            complete: !self.incomplete(),
        }
    }

    pub fn model_folder(&self) -> Result<&std::path::Path, scoregen_core::message::Message> {
        self.listener.folder()
    }

    pub fn delete_model(&self) -> Result<(), scoregen_core::message::Message> {
        // Held to the end, so that no analysis begins in the meantime.
        let songs = lock(&self.songs);
        if songs.values().any(|s| matches!(s.status, Status::Working { .. })) {
            return Err(BUSY.into());
        }
        self.listener.delete()
    }

    /// Lets the download begin, and goes on with the songs that need it.
    pub fn agree(&self) -> Result<(), scoregen_core::message::Message> {
        self.listener.agree()?;
        let songs = lock(&self.songs);
        let held = songs.iter().filter(|(_, s)| matches!(s.status, Status::Unagreed));
        let held: Vec<_> = held.map(|(id, _)| id.clone()).collect();
        drop(songs);
        for id in held {
            self.enqueue(&id);
        }
        Ok(())
    }

    pub fn listing(&self) -> Vec<Listed> {
        let songs = lock(&self.songs);
        let mut all: Vec<_> = songs.iter().collect();
        all.sort_by_key(|(id, song)| (std::cmp::Reverse(song.entry.added), (*id).clone()));
        let listed = |(id, Song { entry, status }): (&String, &Song)| Listed {
            id: id.clone(),
            title: entry.title.clone(),
            composer: entry.composer.clone(),
            arranger: entry.arranger.clone(),
            kind: entry.kind.clone(),
            vocal: entry.vocal,
            short: entry.short,
            status: status.clone(),
        };
        all.into_iter().map(listed).collect()
    }

    pub fn add(&self, source: &std::path::Path, vocal: bool) -> Result<(), scoregen_core::message::Message> {
        let extension = source
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !["mp3", "wav", "flac", "m4a", "ogg"].contains(&extension.as_str()) {
            return Err("error.file-type".into());
        }
        let title = source
            .file_stem()
            .map(|s| s.to_string_lossy().chars().take(150).collect())
            .unwrap_or_default();
        let audio = format!("audio.{extension}");
        let id = self.new_folder()?;
        std::fs::copy(source, self.folder.join(&id).join(&audio))
            .map_err(|e| scoregen_core::message::Message::with("error.import", e))?;
        let entry = Entry {
            title,
            composer: String::new(),
            arranger: None,
            audio,
            kind: None,
            vocal,
            added: now(),
            ready: false,
            short: false,
        };
        write(&self.folder.join(&id).join("song.json"), &entry)?;
        lock(&self.songs).insert(
            id.clone(),
            Song {
                entry,
                status: Status::Waiting,
            },
        );
        self.enqueue(&id);
        Ok(())
    }

    fn new_folder(&self) -> Result<String, scoregen_core::message::Message> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        for i in 0..100 {
            let id = format!("{:x}", nanos + i);
            match std::fs::create_dir(self.folder.join(&id)) {
                Ok(()) => return Ok(id),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(scoregen_core::message::Message::with("error.new-folder-detail", e)),
            }
        }
        Err("error.new-folder".into())
    }

    fn enqueue(&self, id: &str) {
        if let Some(song) = lock(&self.songs).get_mut(id) {
            song.status = Status::Waiting;
        }
        // The worker lives as long as the app.
        let _ = self.waiting.send(id.to_string());
    }

    /// Analyse again, as another kind or with or without the singer. Choices made so far belong to a score that will no
    /// longer exist.
    pub fn analyse_as(&self, id: &str, kind: &str, vocal: bool) -> Result<(), scoregen_core::message::Message> {
        if crate::analysis::kind(kind).is_none() {
            return Err("error.no-such-kind".into());
        }
        {
            let mut songs = lock(&self.songs);
            let song = songs.get_mut(id).ok_or(GONE)?;
            if !matches!(song.status, Status::Ready | Status::Failed { .. } | Status::Unagreed) {
                return Err(BUSY.into());
            }
            let entry = Entry {
                kind: Some(kind.to_string()),
                vocal,
                ready: false,
                short: false,
                ..song.entry.clone()
            };
            write(&self.folder.join(id).join("song.json"), &entry)?;
            song.entry = entry;
            self.forget(id);
            for version in [Version::Full, Version::Short] {
                let _ = std::fs::remove_file(self.folder.join(id).join(version.file()));
            }
        }
        self.enqueue(id);
        Ok(())
    }

    pub fn set_credits(
        &self,
        id: &str,
        title: String,
        composer: String,
        arranger: Option<String>,
    ) -> Result<(), scoregen_core::message::Message> {
        let mut songs = lock(&self.songs);
        let song = songs.get_mut(id).ok_or(GONE)?;
        // An analysis writes the entry when it ends.
        if !matches!(song.status, Status::Ready) {
            return Err(BUSY.into());
        }
        let entry = Entry {
            title,
            composer,
            arranger,
            ..song.entry.clone()
        };
        write(&self.folder.join(id).join("song.json"), &entry)?;
        song.entry = entry;
        self.forget(id);
        Ok(())
    }

    pub fn retry(&self, id: &str) -> Result<(), scoregen_core::message::Message> {
        if !lock(&self.songs)
            .get(id)
            .is_some_and(|s| matches!(s.status, Status::Failed { .. }))
        {
            return Err(BUSY.into());
        }
        self.enqueue(id);
        Ok(())
    }

    pub fn remove(&self, id: &str) -> Result<(), scoregen_core::message::Message> {
        let mut songs = lock(&self.songs);
        match songs.get(id).ok_or(GONE)?.status {
            Status::Working { .. } => return Err(BUSY.into()),
            _ => songs.remove(id),
        };
        self.forget(id);
        std::fs::remove_dir_all(self.folder.join(id))
            .map_err(|e| scoregen_core::message::Message::with("error.delete", e))
    }

    fn forget(&self, id: &str) {
        lock(&self.sessions).retain(|(song, _), _| song != id);
    }

    fn analyse(&self, id: &str) {
        let entry = {
            let mut songs = lock(&self.songs);
            // It may have been removed while it was waiting.
            let Some(song) = songs.get_mut(id) else { return };
            song.status = Status::Working {
                step: "step.preparing".into(),
                since: now(),
            };
            song.entry.clone()
        };
        let folder = self.folder.join(id);
        let report = |now: scoregen_core::message::Message| {
            if let Some(Song {
                status: Status::Working { step, .. },
                ..
            }) = lock(&self.songs).get_mut(id)
            {
                *step = now;
            }
        };
        let request = crate::analysis::Request {
            audio: &folder.join(&entry.audio),
            kind: entry.kind.as_deref().and_then(crate::analysis::kind),
            vocal: entry.vocal,
        };
        let result = self.listener.analyse(&request, report).and_then(|found| {
            write(&folder.join("analysis.json"), &found)?;
            let done = Entry {
                kind: Some(found.kind),
                ready: true,
                short: found.short.is_some(),
                ..entry
            };
            write(&folder.join("song.json"), &done)?;
            Ok(done)
        });
        if let Some(song) = lock(&self.songs).get_mut(id) {
            match result {
                Ok(entry) => {
                    *song = Song {
                        entry,
                        status: Status::Ready,
                    }
                }
                // Agreed to while this was on its way here.
                Err(crate::analysis::Halt::Unagreed) if self.listener.agreed() => {
                    song.status = Status::Waiting;
                    let _ = self.waiting.send(id.to_string());
                }
                Err(crate::analysis::Halt::Unagreed) => song.status = Status::Unagreed,
                Err(crate::analysis::Halt::Failed(error)) => song.status = Status::Failed { error },
            }
        }
    }

    pub fn reach(&self) -> scoregen_core::hand::Reach {
        *lock(&self.reach)
    }

    /// Songs are opened anew for the new hand.
    pub fn set_reach(&self, reach: scoregen_core::hand::Reach) -> Result<(), scoregen_core::message::Message> {
        write(&self.folder.join(HAND), &reach)?;
        *lock(&self.reach) = reach;
        lock(&self.sessions).clear();
        Ok(())
    }

    /// Run something on an arrangement, which is opened first if it has to be.
    pub fn with<T>(
        &self,
        id: &str,
        version: crate::library::Version,
        work: impl FnOnce(&mut scoregen_core::session::Session) -> Result<T, scoregen_core::message::Message>,
    ) -> Result<T, scoregen_core::message::Message> {
        let key = (id.to_string(), version);
        let known = lock(&self.sessions).get(&key).cloned();
        let session = match known {
            Some(session) => session,
            None => {
                let title = match lock(&self.songs).get(id) {
                    Some(Song {
                        entry,
                        status: Status::Ready,
                    }) => entry.title.clone(),
                    _ => return Err(GONE.into()),
                };
                let found = crate::analysis::read(&self.folder.join(id).join("analysis.json"))?;
                let mut song = match version {
                    Version::Full => found.full,
                    Version::Short => found.short.ok_or(GONE)?,
                };
                song.name = title;
                let saved = self.saved(id, version);
                let opened = std::sync::Arc::new(std::sync::Mutex::new(scoregen_core::session::Session::new(
                    song,
                    saved,
                    self.reach(),
                )));
                // Somebody may have opened it in the meantime.
                lock(&self.sessions).entry(key).or_insert(opened).clone()
            }
        };
        let mut session = lock(&session);
        work(&mut session)
    }

    fn saved(&self, id: &str, version: crate::library::Version) -> Option<scoregen_core::session::Saved> {
        let text = std::fs::read_to_string(self.folder.join(id).join(version.file())).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// As `with`, and what was changed is kept for the next visit.
    pub fn change(
        &self,
        id: &str,
        version: crate::library::Version,
        work: impl FnOnce(&mut scoregen_core::session::Session) -> Result<(), scoregen_core::message::Message>,
    ) -> Result<Opened, scoregen_core::message::Message> {
        let taken = self.saved(id, version.other()).map_or(0, |s| s.highest_number());
        self.with(id, version, |session| {
            session.number_after(taken);
            work(session)?;
            write(&self.folder.join(id).join(version.file()), &session.saved())?;
            Ok(Opened {
                state: session.state(),
                arrangements: session.arrangements(),
            })
        })
    }
}
