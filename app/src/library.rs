//! Songs the user has added, each in a folder of its own.

#[derive(Clone, serde::Deserialize, serde::Serialize)]
struct Entry {
    title: String,
    audio: String,
    /// Not known before the analysis.
    kind: Option<String>,
    /// Whether the singer's tune is in the score.
    vocal: bool,
    /// Seconds since 1970.
    added: u64,
    ready: bool,
    short: bool,
    /// Whether the user stopped the analysis, which then does not begin again by itself.
    #[serde(default)]
    cancelled: bool,
    /// The version of the app that made the score. None for those before 0.1.3.
    #[serde(default)]
    made_by: Option<String>,
    /// The number of the way in which the score was written, as in `analysis::way`.
    #[serde(default)]
    written: u32,
    /// The number of the way in which the user did not want the song to be written anew.
    #[serde(default)]
    declined: u32,
}

#[derive(Clone, serde::Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Status {
    Ready,
    Waiting,
    Working {
        step: scoregen_core::message::Message,
        since: u64,
        #[serde(serialize_with = "progress")]
        task: std::sync::Arc<scoregen_listen::task::Task>,
    },
    Cancelled,
    /// Until the user agrees to the download.
    Unagreed,
    Failed {
        error: scoregen_core::message::Message,
    },
}

fn progress<S: serde::Serializer>(
    task: &std::sync::Arc<scoregen_listen::task::Task>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(serde::Serialize)]
    struct Progress {
        stopping: bool,
        on_processor: bool,
    }
    let progress = Progress {
        stopping: task.is_stopped(),
        on_processor: task.is_on_processor(),
    };
    serde::Serialize::serialize(&progress, serializer)
}

#[derive(serde::Serialize)]
pub struct Listed {
    id: String,
    title: String,
    kind: Option<String>,
    vocal: bool,
    short: bool,
    /// Whether it has a score, also if it could not be written anew.
    ready: bool,
    /// Whether to offer to write it anew.
    outdated: bool,
    earlier: Vec<Earlier>,
    #[serde(flatten)]
    status: Status,
}

/// What the editor shows.
#[derive(serde::Serialize)]
pub struct Opened {
    #[serde(flatten)]
    state: scoregen_core::session::State,
    arrangements: scoregen_core::session::Arrangements,
    /// To write the song anew, if its score was written in an old way.
    offer: Option<Offer>,
    lacking: Lacking,
}

/// Why this score cannot show some of the `Extras`, as the key of a text, or None for those that it can.
#[derive(Debug, PartialEq, serde::Serialize)]
struct Lacking {
    chord_names: Option<&'static str>,
    section_letters: Option<&'static str>,
}

#[derive(Debug, PartialEq, serde::Serialize)]
struct Offer {
    /// Whether the recording has to be heard again, which takes minutes instead of seconds.
    hears: bool,
    /// Whether there are choices that are not saved.
    unsaved: bool,
    /// What the scores get after their names if they are kept.
    label: String,
}

/// How many bytes of the models have been downloaded, and how many are still to come.
#[derive(serde::Serialize)]
pub struct Model {
    done: u64,
    left: u64,
    /// Whether an analysis can be made without the rest.
    ready: bool,
    /// Whether to offer the model for the bars of piano recordings.
    lacks_bars: bool,
}

/// What an analysis would run on.
#[derive(serde::Serialize)]
pub struct Device {
    /// The name of the graphics card, if one would be used and it is known.
    card: Option<String>,
    /// Why no graphics card would be used, if so.
    reason: Option<scoregen_core::message::Message>,
    /// Whether the last analysis had to do with the processor what it wanted to do with a graphics card.
    fell_back: bool,
}

/// The full or the short score of a song, as it is now or as it was before the song was written anew.
#[derive(Clone, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct Version {
    is_short: bool,
    /// What an earlier one has after its name, such as `old` or `v0.1.3`.
    label: Option<String>,
}

impl TryFrom<String> for Version {
    type Error = &'static str;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        let (kind, label) = name.split_once('-').map_or((&*name, None), |(k, l)| (k, Some(l)));
        // It is the name of a folder.
        let is_plain = |l: &str| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if !["full", "short"].contains(&kind) || !label.is_none_or(is_plain) {
            return Err(GONE);
        }
        Ok(Self {
            is_short: kind == "short",
            label: label.map(str::to_string),
        })
    }
}

impl Version {
    const FULL: Self = Self {
        is_short: false,
        label: None,
    };
    const SHORT: Self = Self {
        is_short: true,
        label: None,
    };

    fn file(&self) -> &'static str {
        if self.is_short { "short.json" } else { "full.json" }
    }

    fn with_label(&self, label: &str) -> Self {
        Self {
            label: Some(label.to_string()),
            ..self.clone()
        }
    }

    /// Where its score and the choices made for it are.
    fn folder(&self, song: &std::path::Path) -> std::path::PathBuf {
        let kind = if self.is_short { "short" } else { "full" };
        match &self.label {
            Some(label) => song.join(format!("{kind}-{label}")),
            None => song.to_path_buf(),
        }
    }

    fn saved(&self, song: &std::path::Path) -> Option<scoregen_core::session::Saved> {
        let text = std::fs::read_to_string(self.folder(song).join(self.file())).ok()?;
        serde_json::from_str(&text).ok()
    }
}

/// A score that the song had before it was written anew.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
struct Earlier {
    /// As of a `Version`.
    name: String,
    /// Whether it is only there for the arrangements that the user made of it.
    hidden: bool,
}

/// The latest first.
fn earlier(song: &std::path::Path) -> Vec<Earlier> {
    let folders = std::fs::read_dir(song).into_iter().flatten().flatten();
    let mut found: Vec<_> = folders
        .filter(|f| f.path().join(ANALYSIS).exists())
        .map(|f| Earlier {
            name: f.file_name().to_string_lossy().into_owned(),
            hidden: f.path().join(HIDDEN).exists(),
        })
        .filter(|e| !e.name.ends_with(PART) && !e.name.ends_with(REMOVED))
        .collect();
    let numbers = |e: &Earlier| -> Vec<u32> {
        let parts = e.name.split(|c: char| !c.is_ascii_digit());
        parts.filter_map(|part| part.parse().ok()).collect()
    };
    found.sort_by(|a, b| numbers(b).cmp(&numbers(a)).then_with(|| a.name.cmp(&b.name)));
    found
}

/// A conversion that has ended, until its score is in the place of the earlier one.
#[derive(serde::Deserialize, serde::Serialize)]
struct Next {
    entry: Entry,
    /// For the earlier scores.
    label: String,
    had_short: bool,
    /// Whether the user wants to keep them. Otherwise they stay only for the arrangements made of them.
    keep: bool,
}

impl Next {
    /// All can be done again, for the app may be ended at any place.
    fn take_over(&self, song: &std::path::Path) -> std::io::Result<()> {
        if song.join(NEXT_ANALYSIS).exists() {
            self.exchange(song).inspect_err(|_| {
                // As before, without the copies of what is still in its place.
                let _ = std::fs::remove_file(song.join(NEXT));
                for version in [Version::FULL, Version::SHORT] {
                    let _ = std::fs::remove_dir_all(version.with_label(&self.label).folder(song));
                }
            })?;
        } else if entry(song).is_some_and(|e| e.written == self.entry.written) {
            // Only the file was left. The choices are those for the new score.
            let _ = std::fs::remove_file(song.join(NEXT));
            return Ok(());
        }
        for version in [Version::FULL, Version::SHORT] {
            let _ = std::fs::remove_file(song.join(version.file()));
        }
        if write(&song.join("song.json"), &self.entry).is_ok() {
            let _ = std::fs::remove_file(song.join(NEXT));
        }
        Ok(())
    }

    fn exchange(&self, song: &std::path::Path) -> std::io::Result<()> {
        self.put_aside(song, &Version::FULL)?;
        if self.had_short {
            self.put_aside(song, &Version::SHORT)?;
        }
        std::fs::rename(song.join(NEXT_ANALYSIS), song.join(ANALYSIS))
    }

    fn put_aside(&self, song: &std::path::Path, version: &Version) -> std::io::Result<()> {
        let to = version.with_label(&self.label).folder(song);
        let saved = version
            .saved(song)
            .and_then(scoregen_core::session::Saved::without_original);
        if to.exists() || !self.keep && saved.is_none() {
            return Ok(());
        }
        let mut part = to.clone().into_os_string();
        part.push(PART);
        let part = std::path::PathBuf::from(part);
        let _ = std::fs::remove_dir_all(&part);
        std::fs::create_dir(&part)?;
        share(&song.join(ANALYSIS), &part.join(ANALYSIS))?;
        if !self.keep {
            let failed = |_| std::io::Error::other("the arrangements cannot be written");
            write(&part.join(version.file()), &saved).map_err(failed)?;
            std::fs::write(part.join(HIDDEN), "")?;
        } else if song.join(version.file()).exists() {
            share(&song.join(version.file()), &part.join(version.file()))?;
        }
        std::fs::rename(part, to)
    }
}

/// A link takes no space. Some file systems, such as those of memory cards, have none.
fn share(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to).or_else(|_| std::fs::copy(from, to).map(|_| ()))
}

fn entry(song: &std::path::Path) -> Option<Entry> {
    let text = std::fs::read_to_string(song.join("song.json")).ok()?;
    serde_json::from_str(&text).ok()
}

type Session = std::sync::Arc<std::sync::Mutex<scoregen_core::session::Session>>;

#[derive(Default)]
struct Sessions {
    open: std::collections::HashMap<(String, crate::library::Version), Session>,
    /// How often any were closed or renamed, by which one that was being opened at that time knows that it is out of date.
    closed: u64,
}

impl Sessions {
    fn close(&mut self, which: impl Fn(&str) -> bool) {
        self.closed += 1;
        self.open.retain(|(song, _), _| !which(song));
    }

    /// Those of a song that gets another name.
    fn renamed(&mut self, id: &str) -> Vec<Session> {
        self.closed += 1;
        let of_song = self.open.iter().filter(|((song, _), _)| song == id);
        of_song.map(|(_, session)| session.clone()).collect()
    }

    /// Unless it is out of date. Somebody else may have opened it in the meantime, and then theirs is the one.
    fn keep(&mut self, key: (String, crate::library::Version), session: Session, closed: u64) -> Option<Session> {
        (self.closed == closed).then(|| self.open.entry(key).or_insert(session).clone())
    }
}

struct Song {
    entry: Entry,
    status: Status,
    earlier: Vec<Earlier>,
    /// While it is written anew: whether the user wants to keep the score that it has. Forgotten with the app, and then
    /// the song is as it was.
    anew: Option<bool>,
}

impl Song {
    fn is_outdated(&self) -> bool {
        let Entry { written, declined, .. } = self.entry;
        self.entry.ready
            && self.anew.is_none()
            && written.max(declined) < crate::analysis::way(self.entry.kind.as_deref())
    }

    fn label(&self) -> String {
        let made_by = self
            .entry
            .made_by
            .as_ref()
            .map_or("old".to_string(), |v| format!("v{v}"));
        let is_taken = |label: &String| {
            self.earlier
                .iter()
                .any(|e| e.name.split_once('-').is_some_and(|n| n.1 == label))
        };
        let numbered = (2..).map(|n| format!("{made_by}-{n}"));
        std::iter::once(made_by.clone())
            .chain(numbered)
            .find(|l| !is_taken(l))
            .unwrap_or_default()
    }
}

#[derive(Default)]
struct Songs {
    all: std::collections::HashMap<String, Song>,
    /// Those that are `Waiting`, and only those.
    queue: std::collections::VecDeque<String>,
}

pub struct Library {
    folder: std::path::PathBuf,
    /// Two apps would write over what the other has saved.
    _only: std::fs::File,
    songs: std::sync::Mutex<Songs>,
    /// Told when a song begins to wait and when an analysis has ended.
    changed: std::sync::Condvar,
    sessions: std::sync::Mutex<Sessions>,
    listener: crate::analysis::Listener,
    hand: std::sync::Mutex<scoregen_core::hand::Size>,
    extras: std::sync::Mutex<scoregen_core::session::Extras>,
}

/// One of `Extras`.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extra {
    FingerNumbers,
    ChordNames,
    SectionLetters,
}

impl Extra {
    const ALL: [Self; 3] = [Self::FingerNumbers, Self::ChordNames, Self::SectionLetters];

    fn file(self) -> &'static str {
        match self {
            Self::FingerNumbers => "finger-numbers.json",
            Self::ChordNames => "chord-names.json",
            Self::SectionLetters => "section-letters.json",
        }
    }

    fn of(self, extras: &mut scoregen_core::session::Extras) -> &mut bool {
        match self {
            Self::FingerNumbers => &mut extras.finger_numbers,
            Self::ChordNames => &mut extras.chord_names,
            Self::SectionLetters => &mut extras.section_letters,
        }
    }
}

const HAND: &str = "hand.json";
const FELL_BACK: &str = "fell-back.json";
/// At the end of the name of a folder that is being deleted, for the app may be closed before that is done.
const REMOVED: &str = ".removed";
/// In the folder of a song that is being analysed: how many times in a row that has begun without coming to an end.
const RUNNING: &str = "running.json";
/// Once can be a power cut. More often, it is likely the analysis that ends the app.
const CRASHES: u32 = 2;
const ANALYSIS: &str = "analysis.json";
/// Until the conversion can no longer be stopped.
const NEXT_ANALYSIS: &str = "analysis-next.json";
const NEXT: &str = "next.json";
/// In the folder of an earlier score, as `Earlier::hidden`.
const HIDDEN: &str = "hidden";
/// At the end of the name of a folder that is not complete yet.
const PART: &str = ".part";
const GONE: &str = "error.no-such-song";
const BUSY: &str = "error.busy";

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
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

fn running(song: &std::path::Path) -> u32 {
    let text = std::fs::read_to_string(song.join(RUNNING)).ok();
    text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(0)
}

impl Library {
    pub fn open(
        folder: std::path::PathBuf,
        listener: crate::analysis::Listener,
    ) -> Result<std::sync::Arc<Self>, scoregen_core::message::Message> {
        std::fs::create_dir_all(&folder)
            .map_err(|e| scoregen_core::message::Message::with("error.other", format!("{}: {e}", folder.display())))?;
        let unlocked = |e| scoregen_core::message::Message::with("error.other", format!("{}: {e}", folder.display()));
        let only = std::fs::File::create(folder.join("lock")).map_err(|e| unlocked(e.to_string()))?;
        only.try_lock().map_err(|e| unlocked(e.to_string()))?;
        let mut songs = Songs::default();
        let mut removed = vec![];
        for item in std::fs::read_dir(&folder)
            .map_err(|e| scoregen_core::message::Message::with("error.other", e))?
            .flatten()
        {
            let id = item.file_name().to_string_lossy().into_owned();
            if id.ends_with(REMOVED) {
                removed.push(item.path());
                continue;
            }
            let next = std::fs::read_to_string(item.path().join(NEXT)).unwrap_or_default();
            if let Ok(next) = serde_json::from_str::<Next>(&next) {
                let _ = next.take_over(&item.path());
            }
            if let Some(entry) = entry(&item.path()) {
                let status = match (entry.ready, entry.cancelled) {
                    (true, _) => Status::Ready,
                    (false, true) => Status::Cancelled,
                    (false, false) if running(&item.path()) >= CRASHES => Status::Failed {
                        error: "error.crashed".into(),
                    },
                    (false, false) => {
                        songs.queue.push_back(id.clone());
                        Status::Waiting
                    }
                };
                let song = Song {
                    entry,
                    status,
                    earlier: earlier(&item.path()),
                    anew: None,
                };
                songs.all.insert(id, song);
            }
        }
        let hand: scoregen_core::hand::Size = std::fs::read_to_string(folder.join(HAND))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let mut extras = scoregen_core::session::Extras::default();
        for extra in Extra::ALL {
            if let Some(shown) = std::fs::read_to_string(folder.join(extra.file()))
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
            {
                *extra.of(&mut extras) = shown;
            }
        }
        let library = std::sync::Arc::new(Self {
            folder,
            _only: only,
            songs: songs.into(),
            changed: std::sync::Condvar::new(),
            sessions: std::sync::Mutex::default(),
            listener,
            hand: hand.into(),
            extras: extras.into(),
        });
        // One worker, because two analyses at once would not fit on a graphics card.
        let worker = library.clone();
        std::thread::spawn(move || {
            loop {
                worker.analyse_next();
            }
        });
        std::thread::spawn(move || {
            for folder in removed {
                let _ = std::fs::remove_dir_all(folder);
            }
        });
        Ok(library)
    }

    pub fn model(&self) -> Model {
        let (done, left) = self.listener.amounts();
        Model {
            done,
            left,
            ready: self.listener.is_ready(),
            lacks_bars: self.listener.lacks_bars(),
        }
    }

    pub fn device(&self) -> Device {
        let fell_back = std::fs::read_to_string(self.folder.join(FELL_BACK)).is_ok_and(|text| text == "true");
        let (card, reason) = match self.listener.card() {
            Ok(card) => (card, None),
            Err(reason) => (None, Some(reason)),
        };
        Device {
            card,
            reason,
            fell_back,
        }
    }

    pub fn model_folder(&self) -> Result<&std::path::Path, scoregen_core::message::Message> {
        self.listener.folder()
    }

    pub fn delete_model(&self) -> Result<(), scoregen_core::message::Message> {
        // Held to the end, so that no analysis begins in the meantime.
        let songs = lock(&self.songs);
        if songs.all.values().any(|s| matches!(s.status, Status::Working { .. })) {
            return Err(BUSY.into());
        }
        self.listener.delete()
    }

    /// Lets the download begin, and goes on with the songs that need it.
    pub fn agree(&self) -> Result<(), scoregen_core::message::Message> {
        let mut songs = lock(&self.songs);
        self.listener.agree()?;
        let held = songs.all.iter().filter(|(_, s)| matches!(s.status, Status::Unagreed));
        let held: Vec<_> = held.map(|(id, _)| id.clone()).collect();
        for id in held {
            self.enqueue(&mut songs, &id);
        }
        Ok(())
    }

    pub fn listing(&self) -> Vec<Listed> {
        let songs = lock(&self.songs);
        let mut all: Vec<_> = songs.all.iter().collect();
        all.sort_by_key(|(id, song)| (std::cmp::Reverse(song.entry.added), (*id).clone()));
        let listed = |(id, song @ Song { entry, status, .. }): (&String, &Song)| Listed {
            id: id.clone(),
            title: entry.title.clone(),
            kind: entry.kind.clone(),
            vocal: entry.vocal,
            short: entry.short,
            ready: entry.ready,
            outdated: song.is_outdated(),
            earlier: song.earlier.clone(),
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
            audio,
            kind: None,
            vocal,
            added: now(),
            ready: false,
            short: false,
            cancelled: false,
            made_by: None,
            written: 0,
            declined: 0,
        };
        write(&self.folder.join(&id).join("song.json"), &entry)?;
        let song = Song {
            entry,
            status: Status::Waiting,
            earlier: vec![],
            anew: None,
        };
        let mut songs = lock(&self.songs);
        songs.all.insert(id.clone(), song);
        self.enqueue(&mut songs, &id);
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

    fn enqueue(&self, songs: &mut Songs, id: &str) {
        if let Some(song) = songs.all.get_mut(id) {
            self.ended(id);
            song.status = Status::Waiting;
            songs.queue.push_back(id.to_string());
            self.changed.notify_all();
        }
    }

    /// Analyse again, as another kind or with or without the singer. Choices made so far belong to a score that will no
    /// longer exist.
    pub fn analyse_as(&self, id: &str, kind: &str, vocal: bool) -> Result<(), scoregen_core::message::Message> {
        if crate::analysis::kind(kind).is_none() {
            return Err("error.no-such-kind".into());
        }
        let mut songs = lock(&self.songs);
        let song = songs.all.get_mut(id).ok_or(GONE)?;
        if matches!(song.status, Status::Waiting | Status::Working { .. }) {
            return Err(BUSY.into());
        }
        let entry = Entry {
            kind: Some(kind.to_string()),
            vocal,
            ready: false,
            short: false,
            cancelled: false,
            ..song.entry.clone()
        };
        write(&self.folder.join(id).join("song.json"), &entry)?;
        song.entry = entry;
        song.anew = None;
        self.forget(id);
        for version in [Version::FULL, Version::SHORT] {
            let _ = std::fs::remove_file(self.folder.join(id).join(version.file()));
        }
        self.enqueue(&mut songs, id);
        Ok(())
    }

    /// Makes the scores as new songs have them. Until they are there, the song stays as it is. Then the user's arrangements
    /// stay, and the earlier scores if the user wants to `keep` them.
    pub fn write_anew(&self, id: &str, keep: bool) -> Result<(), scoregen_core::message::Message> {
        let mut songs = lock(&self.songs);
        let song = songs.all.get_mut(id).ok_or(GONE)?;
        if !song.is_outdated() {
            return Err(BUSY.into());
        }
        song.anew = Some(keep);
        self.enqueue(&mut songs, id);
        Ok(())
    }

    /// Does not offer to write a song anew until scores are written in yet another way.
    pub fn decline(&self, id: &str) -> Result<(), scoregen_core::message::Message> {
        let mut songs = lock(&self.songs);
        let song = songs.all.get_mut(id).ok_or(GONE)?;
        // An analysis writes the entry when it ends.
        if !song.is_outdated() {
            return Err(BUSY.into());
        }
        let entry = Entry {
            declined: crate::analysis::way(song.entry.kind.as_deref()),
            ..song.entry.clone()
        };
        write(&self.folder.join(id).join("song.json"), &entry)?;
        song.entry = entry;
        Ok(())
    }

    /// Deletes an earlier score. If the user made arrangements of it, it is only hidden, until they are deleted too.
    pub fn delete_earlier(&self, id: &str, version: &Version) -> Result<(), scoregen_core::message::Message> {
        let failed = |e: std::io::Error| scoregen_core::message::Message::with("error.delete", e);
        let mut songs = lock(&self.songs);
        let song = songs.all.get_mut(id).filter(|_| version.label.is_some()).ok_or(GONE)?;
        let all = self.folder.join(id);
        let folder = version.folder(&all);
        if let Some(saved) = version
            .saved(&all)
            .and_then(scoregen_core::session::Saved::without_original)
        {
            write(&folder.join(version.file()), &saved)?;
            std::fs::write(folder.join(HIDDEN), "").map_err(failed)?;
        } else {
            // Gone at once, whatever happens to the files.
            let mut removed = folder.clone().into_os_string();
            removed.push(REMOVED);
            std::fs::rename(&folder, &removed).map_err(failed)?;
            let _ = std::fs::remove_dir_all(removed);
        }
        song.earlier = earlier(&all);
        self.forget(id);
        Ok(())
    }

    pub fn delete_arrangement(&self, id: &str, version: &Version) -> Result<Opened, scoregen_core::message::Message> {
        let opened = self.change(id, version, |session| {
            session.delete();
            Ok(())
        })?;
        if version.folder(&self.folder.join(id)).join(HIDDEN).exists() {
            self.delete_earlier(id, version)?;
        }
        Ok(opened)
    }

    /// What is open stays open, with the choices that can still be taken back.
    pub fn set_title(&self, id: &str, title: String) -> Result<(), scoregen_core::message::Message> {
        let mut songs = lock(&self.songs);
        let song = songs.all.get_mut(id).ok_or(GONE)?;
        // An analysis writes the entry when it ends.
        if !song.entry.ready || song.anew.is_some() {
            return Err(BUSY.into());
        }
        let entry = Entry {
            title: title.clone(),
            ..song.entry.clone()
        };
        write(&self.folder.join(id).join("song.json"), &entry)?;
        song.entry = entry;
        let sessions = lock(&self.sessions).renamed(id);
        // A change holds its session while it waits for the songs.
        drop(songs);
        for session in sessions {
            lock(&session).rename_song(title.clone());
        }
        Ok(())
    }

    /// Ends the analysis of a song. What was found out or downloaded until then is used the next time.
    pub fn cancel(&self, id: &str) -> Result<(), scoregen_core::message::Message> {
        let mut songs = lock(&self.songs);
        let song = songs.all.get_mut(id).ok_or(GONE)?;
        match &song.status {
            Status::Waiting | Status::Unagreed if song.anew.is_some() => {
                song.anew = None;
                song.status = Status::Ready;
                songs.queue.retain(|waiting| waiting != id);
            }
            Status::Waiting => {
                self.rest(id, song);
                songs.queue.retain(|waiting| waiting != id);
            }
            Status::Working { task, .. } => {
                task.stop();
                // Not left to the end of the analysis, for the app may be closed before that.
                if song.anew.is_none() {
                    song.entry = self.save_cancelled(id, &song.entry)?;
                }
            }
            // It ended just now.
            _ => {}
        }
        Ok(())
    }

    /// Puts a song aside until the user wants it again. If that cannot be saved it would begin again with the app, so it
    /// is not called cancelled then.
    fn rest(&self, id: &str, song: &mut Song) {
        song.status = match self.save_cancelled(id, &song.entry) {
            Ok(entry) => {
                song.entry = entry;
                Status::Cancelled
            }
            Err(error) => Status::Failed { error },
        };
    }

    fn save_cancelled(&self, id: &str, entry: &Entry) -> Result<Entry, scoregen_core::message::Message> {
        let entry = Entry {
            cancelled: true,
            ..entry.clone()
        };
        write(&self.folder.join(id).join("song.json"), &entry)?;
        Ok(entry)
    }

    pub fn retry(&self, id: &str) -> Result<(), scoregen_core::message::Message> {
        let mut songs = lock(&self.songs);
        let song = songs.all.get_mut(id).ok_or(GONE)?;
        if song.entry.ready || !matches!(song.status, Status::Failed { .. } | Status::Cancelled) {
            return Err(BUSY.into());
        }
        let entry = Entry {
            cancelled: false,
            ..song.entry.clone()
        };
        write(&self.folder.join(id).join("song.json"), &entry)?;
        song.entry = entry;
        self.enqueue(&mut songs, id);
        Ok(())
    }

    /// Ends the analysis first, for a folder whose files are in use cannot be renamed on Windows.
    pub fn remove(&self, id: &str) -> Result<(), scoregen_core::message::Message> {
        // On a full disk this cannot be saved, but the song can be deleted.
        let _ = self.cancel(id);
        // Stopped here as well, for it may have begun again in the meantime.
        let is_working = |songs: &mut Songs| match songs.all.get(id).map(|s| &s.status) {
            Some(Status::Working { task, .. }) => {
                task.stop();
                true
            }
            _ => false,
        };
        let songs = self.changed.wait_while(lock(&self.songs), is_working);
        let mut songs = songs.unwrap_or_else(std::sync::PoisonError::into_inner);
        if !songs.all.contains_key(id) {
            return Err(GONE.into());
        }
        // The song is there before this and gone after it, whatever happens to the files.
        let removed = self.folder.join(format!("{id}{REMOVED}"));
        std::fs::rename(self.folder.join(id), &removed)
            .map_err(|e| scoregen_core::message::Message::with("error.delete", e))?;
        songs.all.remove(id);
        songs.queue.retain(|waiting| waiting != id);
        self.forget(id);
        drop(songs);
        let _ = std::fs::remove_dir_all(removed);
        Ok(())
    }

    fn forget(&self, id: &str) {
        lock(&self.sessions).close(|song| song == id);
    }

    /// An analysis came to an end of any kind that is not a crash.
    fn ended(&self, id: &str) {
        let _ = std::fs::remove_file(self.folder.join(id).join(RUNNING));
    }

    /// The app is closed. An analysis goes on the next time, and no other begins now.
    pub fn leave(&self) {
        let mut songs = lock(&self.songs);
        songs.queue.clear();
        for (id, song) in &songs.all {
            if matches!(song.status, Status::Working { .. }) {
                self.ended(id);
            }
        }
    }

    /// The song whose turn it is, once there is one.
    fn next(&self) -> (String, Entry, std::sync::Arc<scoregen_listen::task::Task>) {
        let songs = self.changed.wait_while(lock(&self.songs), |s| s.queue.is_empty());
        let mut songs = songs.unwrap_or_else(std::sync::PoisonError::into_inner);
        let id = songs.queue.pop_front().expect("this was waited for");
        let song = songs.all.get_mut(&id).expect("a song leaves the queue with the list");
        let task = std::sync::Arc::new(scoregen_listen::task::Task::default());
        let folder = self.folder.join(&id);
        let _ = write(&folder.join(RUNNING), &(running(&folder) + 1));
        song.status = Status::Working {
            step: "step.preparing".into(),
            since: now(),
            task: task.clone(),
        };
        (id, song.entry.clone(), task)
    }

    fn analyse_next(&self) {
        let (id, entry, task) = self.next();
        let id = id.as_str();
        let folder = self.folder.join(id);
        let report = |now: scoregen_core::message::Message| {
            if let Some(Song {
                status: Status::Working { step, .. },
                ..
            }) = lock(&self.songs).all.get_mut(id)
            {
                *step = now;
            }
        };
        let request = crate::analysis::Request {
            audio: &folder.join(&entry.audio),
            kind: entry.kind.as_deref().and_then(crate::analysis::kind),
            vocal: entry.vocal,
            task: &task,
        };
        let _awake = crate::awake::Awake::begin();
        // A panic would end the only worker, and with it the analysis of all other songs.
        let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.listener.analyse(&request, report)));
        let found = found.unwrap_or_else(|_| Err("error.analysis".into()));
        let result = found.and_then(|found| {
            write(&folder.join(NEXT_ANALYSIS), &found)?;
            Ok(Entry {
                made_by: Some(env!("CARGO_PKG_VERSION").to_string()),
                written: crate::analysis::way(Some(&found.kind)),
                kind: Some(found.kind),
                ready: true,
                short: found.short.is_some(),
                ..entry
            })
        });
        // Whoever stops a slow analysis on the processor wants to know why it was slow.
        if task.fell_back() || (result.is_ok() && task.has_run()) {
            let _ = write(&self.folder.join(FELL_BACK), &task.fell_back());
        }
        self.finish(id, &task, result);
    }

    /// Under one lock with `cancel`, so that a song that was cancelled at the last moment is not ready.
    fn finish(&self, id: &str, task: &scoregen_listen::task::Task, result: Result<Entry, crate::analysis::Halt>) {
        let mut songs = lock(&self.songs);
        let song = songs
            .all
            .get_mut(id)
            .expect("a song stays in the list while it is worked on");
        self.changed.notify_all();
        self.ended(id);
        let anew = song.anew.take();
        if task.is_stopped() {
            if anew.is_some() {
                song.status = Status::Ready;
            } else if song.entry.cancelled {
                song.status = Status::Cancelled;
            } else {
                self.rest(id, song);
            }
            return;
        }
        let folder = self.folder.join(id);
        let kept = result.and_then(|entry| {
            let failed = |e| scoregen_core::message::Message::with("error.save", e);
            if let Some(keep) = anew {
                let next = Next {
                    entry: entry.clone(),
                    label: song.label(),
                    had_short: song.entry.short,
                    keep,
                };
                write(&folder.join(NEXT), &next)?;
                next.take_over(&folder).map_err(failed)?;
                self.forget(id);
            } else {
                std::fs::rename(folder.join(NEXT_ANALYSIS), folder.join(ANALYSIS)).map_err(failed)?;
                write(&folder.join("song.json"), &entry)?;
            }
            Ok(entry)
        });
        match kept {
            Ok(entry) => {
                *song = Song {
                    entry,
                    status: Status::Ready,
                    earlier: earlier(&folder),
                    anew: None,
                }
            }
            // Agreed to while this was on its way here.
            Err(crate::analysis::Halt::Unagreed) if self.listener.agreed() => {
                song.anew = anew;
                self.enqueue(&mut songs, id);
            }
            Err(crate::analysis::Halt::Unagreed) => {
                song.anew = anew;
                song.status = Status::Unagreed;
            }
            Err(crate::analysis::Halt::Failed(error)) => song.status = Status::Failed { error },
        }
    }

    pub fn hand(&self) -> scoregen_core::hand::Size {
        *lock(&self.hand)
    }

    /// Songs are opened anew for the new hand.
    pub fn set_hand(&self, size: scoregen_core::hand::Size) -> Result<(), scoregen_core::message::Message> {
        write(&self.folder.join(HAND), &size)?;
        *lock(&self.hand) = size;
        lock(&self.sessions).close(|_| true);
        Ok(())
    }

    /// What scores show besides the notes.
    pub fn extras(&self) -> scoregen_core::session::Extras {
        *lock(&self.extras)
    }

    pub fn show_extra(&self, extra: Extra, shown: bool) -> Result<(), scoregen_core::message::Message> {
        write(&self.folder.join(extra.file()), &shown)?;
        *extra.of(&mut lock(&self.extras)) = shown;
        Ok(())
    }

    /// Run something on an arrangement, which is opened first if it has to be.
    pub fn with<T>(
        &self,
        id: &str,
        version: &crate::library::Version,
        work: impl FnOnce(&mut scoregen_core::session::Session) -> Result<T, scoregen_core::message::Message>,
    ) -> Result<T, scoregen_core::message::Message> {
        let session = self.session(id, version)?;
        let mut session = lock(&session);
        work(&mut session)
    }

    fn session(&self, id: &str, version: &crate::library::Version) -> Result<Session, scoregen_core::message::Message> {
        let key = (id.to_string(), version.clone());
        loop {
            let closed = {
                let sessions = lock(&self.sessions);
                if let Some(session) = sessions.open.get(&key) {
                    return Ok(session.clone());
                }
                sessions.closed
            };
            let title = match lock(&self.songs).all.get(id) {
                Some(Song { entry, .. }) if entry.ready => entry.title.clone(),
                _ => return Err(GONE.into()),
            };
            let folder = self.folder.join(id);
            let found = crate::analysis::read(&version.folder(&folder).join(ANALYSIS))?;
            let mut song = if version.is_short {
                found.short.ok_or(GONE)?
            } else {
                found.full
            };
            song.name = title;
            let saved = version.saved(&folder);
            let opened = scoregen_core::session::Session::new(song, saved, self.hand());
            let opened = std::sync::Arc::new(std::sync::Mutex::new(opened));
            if let Some(session) = lock(&self.sessions).keep(key.clone(), opened, closed) {
                return Ok(session);
            }
        }
    }

    /// As `with`, and what was changed is kept for the next visit.
    pub fn change(
        &self,
        id: &str,
        version: &crate::library::Version,
        work: impl FnOnce(&mut scoregen_core::session::Session) -> Result<(), scoregen_core::message::Message>,
    ) -> Result<Opened, scoregen_core::message::Message> {
        let folder = self.folder.join(id);
        let earlier = lock(&self.songs).all.get(id).ok_or(GONE)?.earlier.clone();
        let earlier = earlier.into_iter().filter_map(|e| Version::try_from(e.name).ok());
        let all = earlier.chain([Version::FULL, Version::SHORT]).filter(|v| v != version);
        let taken = all.filter_map(|v| v.saved(&folder)).map(|s| s.highest_number()).max();
        let held = self.session(id, version)?;
        let mut session = lock(&held);
        session.number_after(taken.unwrap_or(0));
        work(&mut session)?;
        // Held while this is written, so that it does not appear beside a new analysis. A session that was closed during
        // the work belongs to a score, a title or a hand that is no longer there.
        let songs = lock(&self.songs);
        let open = lock(&self.sessions)
            .open
            .get(&(id.to_string(), version.clone()))
            .cloned();
        if !open.is_some_and(|open| std::sync::Arc::ptr_eq(&open, &held)) {
            return Err(GONE.into());
        }
        write(&version.folder(&folder).join(version.file()), &session.saved())?;
        let offer = songs.all.get(id).filter(|s| s.is_outdated()).map(|song| Offer {
            hears: !crate::analysis::is_heard(&folder, song.entry.kind.as_deref()),
            unsaved: [Version::FULL, Version::SHORT]
                .iter()
                .any(|v| v.saved(&folder).is_some_and(|s| s.is_unsaved())),
            label: song.label(),
        });
        // The song may have been of another kind when it had an earlier score, and a new one leaves that as it is.
        let is_current = version.label.is_none();
        let is_piano = is_current
            && songs
                .all
                .get(id)
                .is_some_and(|s| s.entry.kind.as_deref() == Some("piano"));
        let why = |otherwise| Some(if is_piano { "view.piano" } else { otherwise });
        let lacking = Lacking {
            chord_names: if session.has_heard_chords() {
                None
            } else if is_current && offer.is_some() && crate::analysis::has_chords(&folder) {
                why("chords.anew")
            } else {
                why("chords.none")
            },
            section_letters: if session.has_heard_sections() {
                None
            } else {
                why("letters.none")
            },
        };
        Ok(Opened {
            offer,
            lacking,
            state: session.state(),
            arrangements: session.arrangements(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Status;

    /// A folder for each test, with the lock of the models held, so that an analysis waits for them without an end.
    fn begin(name: &str) -> (std::path::PathBuf, std::fs::File) {
        let folder = std::env::temp_dir().join(format!("pianosh-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let models = folder.join("models");
        crate::weights::agree(&models).unwrap();
        let held = std::fs::File::create(models.join("lock")).unwrap();
        held.lock().unwrap();
        (folder, held)
    }

    fn open(folder: &std::path::Path) -> std::sync::Arc<super::Library> {
        let listener = crate::analysis::Listener::new(folder.join("shipped"), folder.join("models"));
        super::Library::open(folder.join("songs"), listener).unwrap()
    }

    fn add(library: &super::Library, folder: &std::path::Path, title: &str) -> String {
        let sound = folder.join(format!("{title}.wav"));
        std::fs::write(&sound, "").unwrap();
        library.add(&sound, true).unwrap();
        let listing = library.listing();
        listing.into_iter().find(|s| s.title == title).unwrap().id
    }

    fn wait(library: &super::Library, id: &str, is_there: impl Fn(Option<&Status>) -> bool) {
        for _ in 0..200 {
            if is_there(super::lock(&library.songs).all.get(id).map(|s| &s.status)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the state is not reached");
    }

    fn is_working(status: Option<&Status>) -> bool {
        matches!(status, Some(Status::Working { .. }))
    }

    fn is_cancelled(status: Option<&Status>) -> bool {
        matches!(status, Some(Status::Cancelled))
    }

    #[test]
    fn a_cancelled_song_makes_way_and_can_begin_again() {
        let (folder, _held) = begin("cancel");
        let library = open(&folder);
        let [first, second, third] = ["first", "second", "third"].map(|title| add(&library, &folder, title));
        wait(&library, &first, is_working);
        let heard = folder.join("songs").join(&first).join("heard-song.json");
        std::fs::write(&heard, "{}").unwrap();

        library.cancel(&second).unwrap();
        wait(&library, &second, is_cancelled);
        library.cancel(&first).unwrap();
        wait(&library, &first, is_cancelled);
        wait(&library, &third, is_working);
        assert!(heard.exists());

        library.retry(&second).unwrap();
        library.retry(&first).unwrap();
        assert!(library.retry(&second).is_err());
        library.cancel(&third).unwrap();
        wait(&library, &second, is_working);
        assert!(library.retry(&second).is_err());
        library.cancel(&second).unwrap();
        wait(&library, &first, is_working);

        library.cancel(&first).unwrap();
        wait(&library, &first, is_cancelled);

        // As another start of the app finds them.
        for id in [&first, &second, &third] {
            let text = std::fs::read_to_string(folder.join("songs").join(id).join("song.json")).unwrap();
            let again = folder.join("again/songs").join(id);
            std::fs::create_dir_all(&again).unwrap();
            std::fs::write(again.join("song.json"), text).unwrap();
        }
        let again = open(&folder.join("again"));
        assert!(again.listing().iter().all(|s| is_cancelled(Some(&s.status))));
        assert_eq!(again.listing().len(), 3);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_song_can_be_deleted_during_its_analysis() {
        let (folder, _held) = begin("remove");
        let library = open(&folder);
        let id = add(&library, &folder, "song");
        wait(&library, &id, is_working);
        library.remove(&id).unwrap();
        assert!(library.listing().is_empty());
        assert!(!folder.join("songs").join(&id).exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_deletion_is_finished_the_next_time() {
        let (folder, _held) = begin("removed");
        let song = folder.join("songs").join(format!("song{}", super::REMOVED));
        std::fs::create_dir_all(&song).unwrap();
        std::fs::write(song.join("audio.wav"), "").unwrap();
        assert!(open(&folder).listing().is_empty());
        for _ in 0..200 {
            if !song.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!song.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_song_that_cannot_be_deleted_stays() {
        let (folder, _held) = begin("stays");
        let library = open(&folder);
        let id = add(&library, &folder, "song");
        wait(&library, &id, is_working);
        let in_the_way = folder.join("songs").join(format!("{id}{}", super::REMOVED));
        std::fs::create_dir(&in_the_way).unwrap();
        std::fs::write(in_the_way.join("file"), "").unwrap();
        assert!(library.remove(&id).is_err());
        assert!(is_cancelled(library.listing().first().map(|s| &s.status)));
        assert!(folder.join("songs").join(&id).join("audio.wav").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_cancellation_is_saved_before_the_analysis_has_ended() {
        let (folder, _held) = begin("early");
        let library = open(&folder);
        let id = add(&library, &folder, "song");
        wait(&library, &id, is_working);
        library.cancel(&id).unwrap();
        let text = std::fs::read_to_string(folder.join("songs").join(&id).join("song.json")).unwrap();
        assert!(serde_json::from_str::<super::Entry>(&text).unwrap().cancelled);
        wait(&library, &id, is_cancelled);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_cancellation_that_cannot_be_saved_is_an_error() {
        let (folder, _held) = begin("unsaved");
        let library = open(&folder);
        let ids = ["working", "waiting"].map(|title| add(&library, &folder, title));
        wait(&library, &ids[0], is_working);
        for id in ids.iter().rev() {
            // A file cannot take the place of a folder.
            let kept = folder.join("songs").join(id).join("song.json");
            std::fs::remove_file(&kept).unwrap();
            std::fs::create_dir(&kept).unwrap();
            std::fs::write(kept.join("file"), "").unwrap();
            let _ = library.cancel(id);
            wait(&library, id, |status| matches!(status, Some(Status::Failed { .. })));
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_one_app_opens_the_songs() {
        let (folder, _held) = begin("only");
        let _library = open(&folder);
        let listener = crate::analysis::Listener::new(folder.join("shipped"), folder.join("models"));
        assert!(super::Library::open(folder.join("songs"), listener).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_song_cancelled_at_the_last_moment_is_not_ready() {
        let (folder, _held) = begin("last");
        let library = open(&folder);
        let id = add(&library, &folder, "song");
        wait(&library, &id, is_working);
        library.cancel(&id).unwrap();
        let task = scoregen_listen::task::Task::default();
        task.stop();
        let done = super::Entry {
            ready: true,
            ..super::lock(&library.songs).all[&id].entry.clone()
        };
        library.finish(&id, &task, Ok(done));
        wait(&library, &id, is_cancelled);
        let kept = std::fs::read_to_string(folder.join("songs").join(&id).join("song.json")).unwrap();
        let kept: super::Entry = serde_json::from_str(&kept).unwrap();
        assert!(!kept.ready && kept.cancelled);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// As another start of the app finds the songs after this one has ended without a word.
    fn after_crash(folder: &std::path::Path, id: &str, name: &str) -> (std::path::PathBuf, std::fs::File) {
        let (next, held) = begin(name);
        let [from, to] = [folder, &next].map(|f| f.join("songs").join(id));
        std::fs::create_dir_all(&to).unwrap();
        for file in std::fs::read_dir(from).unwrap().flatten() {
            std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
        (next, held)
    }

    fn is_crashed(status: Option<&Status>) -> bool {
        matches!(status, Some(Status::Failed { error }) if *error == "error.crashed".into())
    }

    #[test]
    fn an_analysis_that_ends_the_app_does_not_begin_for_ever() {
        let (first, _held) = begin("crash-1");
        let library = open(&first);
        let id = add(&library, &first, "song");
        wait(&library, &id, is_working);

        let (second, _held) = after_crash(&first, &id, "crash-2");
        let library = open(&second);
        wait(&library, &id, is_working);

        let (third, _held) = after_crash(&second, &id, "crash-3");
        let library = open(&third);
        assert!(is_crashed(library.listing().first().map(|s| &s.status)));
        library.retry(&id).unwrap();
        wait(&library, &id, is_working);

        // That was the first time again.
        let (fourth, _held) = after_crash(&third, &id, "crash-4");
        let library = open(&fourth);
        wait(&library, &id, is_working);
        for folder in [first, second, third, fourth] {
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn closing_the_app_is_no_crash() {
        let mut folders = vec![begin("close-0")];
        let library = open(&folders[0].0);
        let id = add(&library, &folders[0].0, "song");
        wait(&library, &id, is_working);
        library.leave();
        for i in 1..5 {
            let next = after_crash(&folders[i - 1].0, &id, &format!("close-{i}"));
            let library = open(&next.0);
            wait(&library, &id, is_working);
            library.leave();
            folders.push(next);
        }
        for (folder, _) in folders {
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn a_cancelled_analysis_does_not_count() {
        let (folder, _held) = begin("counted");
        let library = open(&folder);
        let id = add(&library, &folder, "song");
        wait(&library, &id, is_working);
        let running = folder.join("songs").join(&id).join(super::RUNNING);
        assert!(running.exists());
        library.cancel(&id).unwrap();
        wait(&library, &id, is_cancelled);
        assert!(!running.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn scores_show_only_the_extras_that_are_wanted() {
        let (folder, _held) = begin("extras");
        let library = open(&folder);
        let mut wanted = scoregen_core::session::Extras::default();
        assert_eq!(library.extras(), wanted);
        let again = folder.join("again/songs");
        std::fs::create_dir_all(&again).unwrap();
        for extra in super::Extra::ALL {
            let shown = !*extra.of(&mut wanted);
            library.show_extra(extra, shown).unwrap();
            *extra.of(&mut wanted) = shown;
            assert_eq!(library.extras(), wanted);
            std::fs::copy(folder.join("songs").join(extra.file()), again.join(extra.file())).unwrap();
        }
        // Another start of the app finds them.
        assert_eq!(open(&folder.join("again")).extras(), wanted);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A song whose analysis is there.
    fn ready(library: &super::Library, folder: &std::path::Path) -> String {
        let id = add(library, folder, "song");
        wait(library, &id, is_working);
        library.cancel(&id).unwrap();
        wait(library, &id, is_cancelled);
        let bars = [0, 16, 32].map(|start| serde_json::json!({ "start": start, "beats": 4 }));
        let analysis = serde_json::json!({ "kind": "piano", "full": {
            "name": "", "notes": [], "bars": bars, "seconds_per_beat": 0.5, "duration": 4.0, "tune": null,
            "sections": [], "slowing": [],
        }, "short": null });
        std::fs::write(
            folder.join("songs").join(&id).join("analysis.json"),
            analysis.to_string(),
        )
        .unwrap();
        let mut songs = super::lock(&library.songs);
        let song = songs.all.get_mut(&id).unwrap();
        song.status = Status::Ready;
        song.entry.ready = true;
        song.entry.cancelled = false;
        song.entry.kind = Some("piano".into());
        drop(songs);
        id
    }

    #[test]
    fn a_piano_recording_is_converted_again_from_what_was_heard() {
        let (folder, _held) = begin("piano");
        let library = open(&folder);
        let id = ready(&library, &folder);
        let song = folder.join("songs").join(&id);
        let beats = |every: usize| -> Vec<f64> { (0..1000).map(|i| if i % every == 0 { 5.0 } else { -5.0 }).collect() };
        let notes = (0..40).map(|i| f64::from(i) / 2.0);
        let notes = notes.map(|at| serde_json::json!({ "onset": at, "offset": at + 0.4, "pitch": 60, "velocity": 80 }));
        let heard = serde_json::json!({
            "notes": notes.collect::<Vec<_>>(), "beat_logits": beats(25), "downbeat_logits": beats(100),
        });
        std::fs::write(song.join("heard-piano.json"), heard.to_string()).unwrap();
        library.change(&id, &super::Version::FULL, |_| Ok(())).unwrap();
        assert!(song.join(super::Version::FULL.file()).exists());

        // The models cannot be used here, so hearing it anew would not come to an end.
        library.analyse_as(&id, "piano", true).unwrap();
        wait(&library, &id, |status| matches!(status, Some(Status::Ready)));
        assert!(!song.join(super::Version::FULL.file()).exists());
        let count = |session: &mut scoregen_core::session::Session| Ok(session.song().notes.len());
        assert_eq!(library.with(&id, &super::Version::FULL, count).unwrap(), 40);

        // Without the model for the bars, they are sought again the next time.
        assert!(!song.join("heard-bars.json").exists());
        let beats: Vec<_> = (0..44).map(|i| f64::from(i) / 2.0).collect();
        let downbeats: Vec<_> = beats.iter().step_by(3).collect();
        let counted = serde_json::json!({ "beats": beats, "downbeats": downbeats });
        std::fs::write(song.join("heard-bars.json"), counted.to_string()).unwrap();
        library.analyse_as(&id, "piano", true).unwrap();
        wait(&library, &id, |status| matches!(status, Some(Status::Ready)));
        let meter = |session: &mut scoregen_core::session::Session| Ok(session.song().bars[0].beats);
        assert_eq!(library.with(&id, &super::Version::FULL, meter).unwrap(), 3);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_change_to_the_old_score_is_not_kept_for_the_new() {
        let (folder, _held) = begin("stale");
        let library = open(&folder);
        let id = ready(&library, &folder);
        let kept = folder.join("songs").join(&id).join(super::Version::FULL.file());
        library.change(&id, &super::Version::FULL, |_| Ok(())).unwrap();
        assert!(kept.exists());
        let changed = library.change(&id, &super::Version::FULL, |_| library.analyse_as(&id, "piano", true));
        assert!(changed.is_err());
        assert!(!kept.exists());
        assert!(super::lock(&library.sessions).open.is_empty());
        library.cancel(&id).unwrap();
        wait(&library, &id, is_cancelled);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_session_that_was_closed_while_it_opened_is_not_kept() {
        let (folder, _held) = begin("outdated");
        let library = open(&folder);
        let id = ready(&library, &folder);
        let key = (id.clone(), super::Version::FULL);
        let session = library.session(&id, &super::Version::FULL).unwrap();
        let closed = super::lock(&library.sessions).closed;
        library.set_title(&id, "other".into()).unwrap();
        assert!(super::lock(&library.sessions).keep(key, session, closed).is_none());
        library.with(&id, &super::Version::FULL, |_| Ok(())).unwrap();
        assert_eq!(super::lock(&library.sessions).open.len(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn another_title_leaves_unsaved_choices_as_they_are() {
        let (folder, _held) = begin("title");
        let library = open(&folder);
        let id = ready(&library, &folder);
        let version = super::Version::FULL;
        let choose = |session: &mut scoregen_core::session::Session| {
            session.set_stage(scoregen_core::restyle::EASY, None, true);
            Ok(())
        };
        library.change(&id, &version, choose).unwrap();
        library.set_title(&id, "A & B".into()).unwrap();
        let look = |session: &mut scoregen_core::session::Session| {
            let xml = session.musicxml(0, 1, None, None, Default::default()).0;
            assert!(xml.contains("<work-title>A &amp; B</work-title>"));
            let shelf = session.arrangements();
            Ok((session.state().sections[0].stage, shelf.unsaved, shelf.undoable))
        };
        let easy = scoregen_core::restyle::EASY;
        assert_eq!(library.with(&id, &version, look).unwrap(), (easy, true, true));
        // As another start of the app finds them.
        library.forget(&id);
        assert_eq!(library.with(&id, &version, look).unwrap(), (easy, true, false));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_song_with_a_composer_opens_and_its_file_stays() {
        let (folder, _held) = begin("composer");
        let song = folder.join("songs/old");
        std::fs::create_dir_all(&song).unwrap();
        let text = r#"{"title":"song","composer":"somebody","audio":"audio.wav","kind":"piano","vocal":true,"added":1,"ready":true,"short":false}"#;
        std::fs::write(song.join("song.json"), text).unwrap();
        std::fs::write(song.join("analysis.json"), "{}").unwrap();
        assert_eq!(open(&folder).listing()[0].title, "song");
        assert_eq!(std::fs::read_to_string(song.join("song.json")).unwrap(), text);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A song of a released version, with a full and a short score, an arrangement of the short one and choices for the
    /// full one that are not saved.
    fn old_song(library: &super::Library, folder: &std::path::Path) -> (String, std::path::PathBuf) {
        let id = ready(library, folder);
        let song = folder.join("songs").join(&id);
        std::fs::write(song.join("analysis.json"), analysis(3)).unwrap();
        {
            let mut songs = super::lock(&library.songs);
            let entry = &mut songs.all.get_mut(&id).unwrap().entry;
            entry.kind = Some("song".into());
            entry.short = true;
            super::write(&song.join("song.json"), entry).unwrap();
        }
        library.change(&id, &super::Version::SHORT, choose).unwrap();
        library.change(&id, &super::Version::SHORT, save).unwrap();
        library.change(&id, &super::Version::FULL, choose).unwrap();
        (id, song)
    }

    fn analysis(bars: i32) -> String {
        let bars: Vec<_> = (0..bars)
            .map(|i| serde_json::json!({ "start": i * 16, "beats": 4 }))
            .collect();
        let score = serde_json::json!({
            "name": "", "notes": [], "bars": bars, "seconds_per_beat": 0.5, "duration": 4.0, "tune": null,
            "sections": [], "slowing": [],
        });
        serde_json::json!({ "kind": "song", "full": score, "short": score }).to_string()
    }

    fn choose(session: &mut scoregen_core::session::Session) -> Result<(), scoregen_core::message::Message> {
        session.set_stage(scoregen_core::restyle::EASY, None, true);
        Ok(())
    }

    fn save(session: &mut scoregen_core::session::Session) -> Result<(), scoregen_core::message::Message> {
        session.save_as_new(None);
        Ok(())
    }

    /// As the thread that works on the songs does when it has heard one, here with a score of five bars.
    fn end_anew(library: &super::Library, id: &str, keep: bool, task: &scoregen_listen::task::Task) {
        std::fs::write(library.folder.join(id).join(super::NEXT_ANALYSIS), analysis(5)).unwrap();
        let entry = {
            let mut songs = super::lock(&library.songs);
            let song = songs.all.get_mut(id).unwrap();
            song.anew = Some(keep);
            song.entry.clone()
        };
        library.finish(id, task, Ok(written_now(entry)));
    }

    fn written_now(entry: super::Entry) -> super::Entry {
        super::Entry {
            made_by: Some("0.1.3".into()),
            written: crate::analysis::way(Some("song")),
            ..entry
        }
    }

    fn write_anew(library: &super::Library, id: &str, keep: bool) {
        end_anew(library, id, keep, &scoregen_listen::task::Task::default());
    }

    fn files(folder: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        let files = std::fs::read_dir(folder)
            .unwrap()
            .flatten()
            .filter(|f| f.path().is_file());
        let name = |f: &std::fs::DirEntry| f.file_name().to_string_lossy().into_owned();
        files.map(|f| (name(&f), std::fs::read(f.path()).unwrap())).collect()
    }

    fn names(library: &super::Library) -> Vec<(String, bool)> {
        let earlier = &library.listing()[0].earlier;
        earlier.iter().map(|e| (e.name.clone(), e.hidden)).collect()
    }

    fn version(name: &str) -> super::Version {
        super::Version::try_from(name.to_string()).unwrap()
    }

    fn bars(library: &super::Library, id: &str, name: &str) -> usize {
        library.with(id, &version(name), |s| Ok(s.song().bars.len())).unwrap()
    }

    fn arrangements(library: &super::Library, id: &str, name: &str) -> usize {
        library
            .with(id, &version(name), |s| Ok(s.arrangements().all.len()))
            .unwrap()
    }

    #[test]
    fn earlier_scores_that_are_kept_are_not_changed() {
        let (folder, _held) = begin("anew-keep");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        let before = files(&song);
        write_anew(&library, &id, true);
        assert_eq!(
            names(&library),
            [("full-old".into(), false), ("short-old".into(), false)]
        );
        for name in ["full", "short"] {
            let after = files(&song.join(format!("{name}-old")));
            let file = format!("{name}.json");
            assert_eq!(after.keys().collect::<Vec<_>>(), ["analysis.json", &file]);
            assert!(after.iter().all(|(name, bytes)| before[name] == *bytes));
            assert!(!song.join(file).exists());
            assert_eq!(bars(&library, &id, name), 5);
            assert_eq!(bars(&library, &id, &format!("{name}-old")), 3);
        }
        assert_eq!(arrangements(&library, &id, "short-old"), 1);
        assert_eq!(arrangements(&library, &id, "short"), 0);
        assert!(!library.listing()[0].outdated);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn of_overwritten_scores_only_those_with_arrangements_stay_until_these_are_deleted() {
        let (folder, _held) = begin("anew-overwrite");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        write_anew(&library, &id, false);
        assert_eq!(names(&library), [("short-old".into(), true)]);
        assert_eq!(bars(&library, &id, "short-old"), 3);
        assert_eq!(arrangements(&library, &id, "short-old"), 1);
        library.delete_arrangement(&id, &version("short-old")).unwrap();
        assert!(names(&library).is_empty());
        assert!(!song.join("short-old").exists());
        assert_eq!(bars(&library, &id, "short"), 5);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_earlier_score_can_be_deleted_but_not_its_arrangements_nor_the_present_one() {
        let (folder, _held) = begin("anew-delete");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        write_anew(&library, &id, true);
        library.delete_earlier(&id, &version("full-old")).unwrap();
        library.delete_earlier(&id, &version("short-old")).unwrap();
        assert!(!song.join("full-old").exists());
        assert_eq!(names(&library), [("short-old".into(), true)]);
        assert_eq!(arrangements(&library, &id, "short-old"), 1);
        assert!(library.delete_earlier(&id, &super::Version::FULL).is_err());
        assert_eq!(bars(&library, &id, "full"), 5);
        library.remove(&id).unwrap();
        assert!(!song.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn earlier_scores_are_named_after_the_app_that_made_them() {
        let (folder, _held) = begin("anew-names");
        let library = open(&folder);
        let (id, _) = old_song(&library, &folder);
        for _ in 0..3 {
            write_anew(&library, &id, true);
        }
        let names: Vec<_> = names(&library)
            .into_iter()
            .map(|n| n.0)
            .filter(|n| n.starts_with("full"))
            .collect();
        assert_eq!(names, ["full-v0.1.3-2", "full-v0.1.3", "full-old"]);
        assert_eq!(bars(&library, &id, "full-v0.1.3-2"), 5);
        assert_eq!(bars(&library, &id, "full-old"), 3);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn arrangements_are_numbered_through_all_scores() {
        let (folder, _held) = begin("anew-numbers");
        let library = open(&folder);
        let (id, _) = old_song(&library, &folder);
        write_anew(&library, &id, false);
        library.change(&id, &super::Version::FULL, choose).unwrap();
        library.change(&id, &super::Version::FULL, save).unwrap();
        let number = |s: &mut scoregen_core::session::Session| Ok(s.saved().highest_number());
        assert_eq!(library.with(&id, &super::Version::FULL, number).unwrap(), 2);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_song_stays_as_it_is_if_it_is_not_written_anew_to_the_end() {
        let (folder, _held) = begin("anew-stopped");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        let before = files(&song);
        let is_as_before = || {
            let mut after = files(&song);
            after.remove(super::NEXT_ANALYSIS);
            after == before && library.listing()[0].outdated && names(&library).is_empty()
        };
        let task = scoregen_listen::task::Task::default();
        task.stop();
        end_anew(&library, &id, true, &task);
        assert!(matches!(library.listing()[0].status, Status::Ready));
        assert!(is_as_before());

        // A file is in the way of the second of the two folders.
        std::fs::write(song.join("short-old.part"), "").unwrap();
        write_anew(&library, &id, true);
        assert!(matches!(library.listing()[0].status, Status::Failed { .. }));
        std::fs::remove_file(song.join("short-old.part")).unwrap();
        assert!(is_as_before());
        assert!(!song.join("full-old").exists());
        assert_eq!(bars(&library, &id, "full"), 3);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_app_that_ends_while_the_scores_are_exchanged_goes_on_the_next_time() {
        let (folder, _held) = begin("anew-crash");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        let entry = super::entry(&song).unwrap();
        let next = super::Next {
            entry: written_now(entry),
            label: "old".into(),
            had_short: true,
            keep: true,
        };
        super::write(&song.join(super::NEXT), &next).unwrap();
        std::fs::write(song.join(super::NEXT_ANALYSIS), analysis(5)).unwrap();
        let steps: [&dyn Fn(&std::path::Path); 6] = [
            &|_| {},
            &|song| std::fs::create_dir(song.join("full-old.part")).unwrap(),
            &|song| next.put_aside(song, &super::Version::FULL).unwrap(),
            &|song| next.exchange(song).unwrap(),
            &|song| std::fs::remove_file(song.join("full.json")).unwrap(),
            &|song| super::write(&song.join("song.json"), &next.entry).unwrap(),
        ];
        for ended_after in 1..=steps.len() {
            let (again, _held) = after_crash(&folder, &id, &format!("anew-crash-{ended_after}"));
            let song = again.join("songs").join(&id);
            steps[..ended_after].iter().for_each(|step| step(&song));
            let library = open(&again);
            assert_eq!(
                names(&library),
                [("full-old".into(), false), ("short-old".into(), false)]
            );
            assert_eq!((bars(&library, &id, "full"), bars(&library, &id, "full-old")), (5, 3));
            assert_eq!(arrangements(&library, &id, "short-old"), 1);
            assert!(!library.listing()[0].outdated && !song.join(super::NEXT).exists());
            std::fs::remove_dir_all(again).unwrap();
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_is_chosen_for_the_new_score_is_not_lost_if_the_exchange_looks_unfinished() {
        let (folder, _held) = begin("anew-left");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        write_anew(&library, &id, true);
        library.change(&id, &super::Version::FULL, choose).unwrap();
        let next = super::Next {
            entry: super::entry(&song).unwrap(),
            label: "old".into(),
            had_short: true,
            keep: true,
        };
        super::write(&song.join(super::NEXT), &next).unwrap();
        let chosen = std::fs::read(song.join("full.json")).unwrap();
        next.take_over(&song).unwrap();
        assert_eq!(std::fs::read(song.join("full.json")).unwrap(), chosen);
        assert!(!song.join(super::NEXT).exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_old_song_is_offered_anew_until_the_user_declines() {
        let (folder, _held) = begin("anew-offer");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        let offer = || library.change(&id, &super::Version::FULL, |_| Ok(())).unwrap().offer;
        let expected = |hears| super::Offer {
            hears,
            unsaved: true,
            label: "old".into(),
        };
        assert_eq!(offer(), Some(expected(true)));
        for file in ["heard-song.json", "heard-band.json", "heard-rests.json"] {
            std::fs::write(song.join(file), "").unwrap();
        }
        assert_eq!(offer(), Some(expected(false)));
        library.decline(&id).unwrap();
        assert_eq!(offer(), None);
        assert!(library.write_anew(&id, true).is_err());
        assert_eq!(
            super::entry(&song).unwrap().declined,
            crate::analysis::way(Some("song"))
        );
        // Piano recordings are written as they were.
        super::lock(&library.songs).all.get_mut(&id).unwrap().entry = super::Entry {
            kind: Some("piano".into()),
            declined: 0,
            ..super::entry(&song).unwrap()
        };
        assert_eq!(offer(), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_score_says_why_it_has_no_chord_names_or_letters() {
        let (folder, _held) = begin("lacking");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        let lacking = |name: &str| {
            let opened = library.change(&id, &version(name), |_| Ok(())).unwrap();
            (opened.lacking.chord_names, opened.lacking.section_letters)
        };
        let none = (Some("chords.none"), Some("letters.none"));
        // A new score is offered, but it is not known that it will have chords.
        assert_eq!(lacking("full"), none);
        let heard = |chords: serde_json::Value| {
            let heard = serde_json::json!({ "vocal": [], "chords": chords });
            std::fs::write(song.join("heard-song.json"), heard.to_string()).unwrap();
        };
        heard(serde_json::json!([]));
        assert_eq!(lacking("full"), none);
        heard(serde_json::json!([{ "start": 0.0, "end": 2.0, "tones": [0, 4, 7], "bass": 0 }]));
        for name in ["full", "short"] {
            assert_eq!(lacking(name), (Some("chords.anew"), Some("letters.none")));
        }
        library.decline(&id).unwrap();
        assert_eq!(lacking("full"), none);

        write_anew(&library, &id, true);
        super::lock(&library.songs).all.get_mut(&id).unwrap().entry.kind = Some("piano".into());
        assert_eq!(lacking("full"), (Some("view.piano"), Some("view.piano")));
        // That one was made when the song was of another kind.
        assert_eq!(lacking("full-old"), none);

        let mut whole: serde_json::Value = serde_json::from_str(&analysis(3)).unwrap();
        whole["full"]["sections"] = serde_json::json!([{ "first": 0, "stop": 3 }]);
        whole["full"]["harmony"] = serde_json::json!([{ "start": 0, "end": 96, "bass": 0, "chord": [0, 4, 7] }]);
        std::fs::write(song.join("analysis.json"), whole.to_string()).unwrap();
        library.forget(&id);
        assert_eq!(lacking("full"), (None, None));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_waiting_song_that_has_a_score_can_be_opened_and_cancelled() {
        let (folder, _held) = begin("anew-wait");
        let library = open(&folder);
        let (id, song) = old_song(&library, &folder);
        let before = files(&song);
        let first = add(&library, &folder, "first");
        wait(&library, &first, is_working);
        library.write_anew(&id, true).unwrap();
        wait(&library, &id, |status| matches!(status, Some(Status::Waiting)));
        assert_eq!(bars(&library, &id, "full"), 3);
        library.cancel(&id).unwrap();
        wait(&library, &id, |status| matches!(status, Some(Status::Ready)));
        assert_eq!(files(&song), before);
        library.cancel(&first).unwrap();
        wait(&library, &first, is_cancelled);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_cannot_be_linked_is_copied() {
        let (folder, _held) = begin("share");
        let [from, to] = ["from", "to"].map(|name| folder.join(name));
        std::fs::write(&from, "new").unwrap();
        // No link can be made where there is a file.
        std::fs::write(&to, "").unwrap();
        assert!(std::fs::hard_link(&from, &to).is_err());
        super::share(&from, &to).unwrap();
        assert_eq!(std::fs::read_to_string(to).unwrap(), "new");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
