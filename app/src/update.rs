//! Tell the user of a newer version of the app, which they download and unpack themselves.

/// GitHub documents what this answers, unlike where the page of the latest release leads to. Drafts and pre-releases are
/// left out there.
const LATEST: &str = "https://api.github.com/repos/riseshia/pianosh/releases/latest";
const PAGES: &str = "https://github.com/riseshia/pianosh/releases/tag";
/// For the whole request, from the name of the server to the end of the answer.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);
const DAY: u64 = 24 * 60 * 60;

/// How far a version is from the finished one, with a number if there are several such versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Alpha(Option<u32>),
    Beta(Option<u32>),
    Candidate(Option<u32>),
    Finished,
}

/// The number of a version. `release/version.sh` lets no other form be released. The order of the fields and of the stages
/// is the order of the versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize, serde::Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Number {
    major: u32,
    minor: u32,
    patch: u32,
    stage: Stage,
}

const NO_NUMBER: &str = "not the number of a version";

impl std::str::FromStr for Number {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (numbers, stage) = text.split_once('-').map_or((text, None), |(n, s)| (n, Some(s)));
        let parts: Vec<u32> = numbers.split('.').filter_map(|part| part.parse().ok()).collect();
        let &[major, minor, patch] = parts.as_slice() else {
            return Err(NO_NUMBER);
        };
        let stage = match stage {
            None => Stage::Finished,
            Some(stage) => {
                let (name, count) = stage.split_once('.').map_or((stage, None), |(n, c)| (n, Some(c)));
                let count = count.map(str::parse).transpose().map_err(|_| NO_NUMBER)?;
                match name {
                    "alpha" => Stage::Alpha(count),
                    "beta" => Stage::Beta(count),
                    "rc" => Stage::Candidate(count),
                    _ => return Err(NO_NUMBER),
                }
            }
        };
        let number = Self {
            major,
            minor,
            patch,
            stage,
        };
        // Signs, leading zeros and whatever else was passed over.
        if number.to_string() == text {
            Ok(number)
        } else {
            Err(NO_NUMBER)
        }
    }
}

impl std::fmt::Display for Number {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        let (name, count) = match self.stage {
            Stage::Alpha(count) => ("alpha", count),
            Stage::Beta(count) => ("beta", count),
            Stage::Candidate(count) => ("rc", count),
            Stage::Finished => return Ok(()),
        };
        write!(f, "-{name}")?;
        count.map_or(Ok(()), |count| write!(f, ".{count}"))
    }
}

impl TryFrom<String> for Number {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Number> for String {
    fn from(number: Number) -> Self {
        number.to_string()
    }
}

impl Number {
    /// Made here and not taken from the answer, which could lead anywhere.
    pub fn page(self) -> String {
        format!("{PAGES}/v{self}")
    }
}

#[derive(Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
struct Kept {
    /// Whether the user does not want the app to look by itself.
    off: bool,
    /// Seconds since 1970, also if there was no answer.
    looked: u64,
    /// The latest version, as far as is known.
    found: Option<Number>,
    /// The version of which the user does not want to be told any more.
    closed: Option<Number>,
}

pub struct Updates {
    file: std::path::PathBuf,
    current: Number,
    kept: std::sync::Mutex<Kept>,
}

impl Updates {
    pub fn open(file: std::path::PathBuf, current: Number) -> Self {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let kept: Kept = serde_json::from_str(&text).unwrap_or_default();
        Self {
            file,
            current,
            kept: kept.into(),
        }
    }

    pub fn current(&self) -> Number {
        self.current
    }

    pub fn is_on(&self) -> bool {
        !crate::library::lock(&self.kept).off
    }

    pub fn turn(&self, on: bool) -> Result<(), scoregen_core::message::Message> {
        self.change(|kept| kept.off = !on)
    }

    pub fn close(&self, number: Number) -> Result<(), scoregen_core::message::Message> {
        self.change(|kept| kept.closed = Some(number))
    }

    /// The newer version that the song list tells of.
    pub fn news(&self) -> Option<Number> {
        let kept = crate::library::lock(&self.kept);
        let wanted = !kept.off && kept.found != kept.closed;
        kept.found.filter(|found| wanted && *found > self.current)
    }

    /// Looks by itself, at most once a day.
    pub fn look_daily(&self, now: u64, ask: impl FnOnce() -> Result<Option<String>, String>) {
        let is_due = {
            let kept = crate::library::lock(&self.kept);
            // A clock that was wrong may have left a time that is still to come.
            !kept.off && now.abs_diff(kept.looked) >= DAY
        };
        if is_due {
            let _ = self.look(now, ask);
        }
    }

    /// Returns the latest version if it is newer. `ask` returns what GitHub answers, or None if nothing was released.
    pub fn look(
        &self,
        now: u64,
        ask: impl FnOnce() -> Result<Option<String>, String>,
    ) -> Result<Option<Number>, scoregen_core::message::Message> {
        // First, for without it the app would ask each time it starts.
        self.change(|kept| kept.looked = now)?;
        let found = ask()
            .and_then(|answer| answer.map(|text| released(&text)).transpose())
            .map_err(|e| scoregen_core::message::Message::with("error.look-for-update", e))?;
        self.change(|kept| kept.found = found)?;
        Ok(found.filter(|found| *found > self.current))
    }

    fn change(&self, change: impl FnOnce(&mut Kept)) -> Result<(), scoregen_core::message::Message> {
        let mut kept = crate::library::lock(&self.kept);
        let mut changed = kept.clone();
        change(&mut changed);
        crate::library::write(&self.file, &changed)?;
        *kept = changed;
        Ok(())
    }
}

/// The version that an answer of GitHub is about.
fn released(answer: &str) -> Result<Number, String> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
        draft: bool,
        prerelease: bool,
    }
    let release: Release = serde_json::from_str(answer).map_err(|e| e.to_string())?;
    let number = release.tag_name.strip_prefix('v').and_then(|n| n.parse().ok());
    number
        .filter(|_| !release.draft && !release.prerelease)
        .ok_or_else(|| format!("{:.40}", release.tag_name))
}

/// Tells GitHub no more than any program that asks for this address.
pub fn ask() -> Result<Option<String>, String> {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .timeout_global(Some(PATIENCE))
        .user_agent("pianosh")
        .http_status_as_error(false)
        .build()
        .new_agent();
    let request = agent.get(LATEST).header("Accept", "application/vnd.github+json");
    let mut response = request.call().map_err(|e| e.to_string())?;
    match response.status().as_u16() {
        200 => response
            .body_mut()
            .read_to_string()
            .map(Some)
            .map_err(|e| e.to_string()),
        404 => Ok(None),
        status => Err(format!("HTTP {status}")),
    }
}

#[cfg(test)]
mod tests {
    const NOON: u64 = 1_800_000_000;

    fn number(text: &str) -> super::Number {
        text.parse().unwrap()
    }

    fn file(name: &str) -> std::path::PathBuf {
        let file = std::env::temp_dir().join(format!("pianosh-{}-{name}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        file
    }

    fn open(file: &std::path::Path) -> super::Updates {
        super::Updates::open(file.to_path_buf(), number("0.9.0"))
    }

    fn answer(tag: &str) -> Result<Option<String>, String> {
        Ok(Some(format!(
            r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"html_url":"https://example.com/"}}"#
        )))
    }

    /// The same list as for the script that lets versions be released, so that the app starts with each of them.
    #[test]
    fn versions_are_read_and_put_in_order() {
        let mut good: Vec<super::Number> = vec![];
        for line in include_str!("../../release/versions.txt").lines() {
            match line.split_once(' ').unwrap() {
                ("good", text) => {
                    assert_eq!(number(text).to_string(), text);
                    good.push(number(text));
                }
                ("bad", text) => assert!(text.parse::<super::Number>().is_err(), "{text}"),
                (mark, _) => assert_eq!(mark, "#"),
            }
        }
        assert!(good.len() > 10 && good.is_sorted_by(|a, b| a < b), "{good:?}");
        for text in ["", " 1.2.3", "1.2.3 ", "1.2.3\n", "-alpha", "1.2.3-alpha "] {
            assert!(text.parse::<super::Number>().is_err(), "{text}");
        }
    }

    #[test]
    fn whoever_has_a_test_version_is_told_of_the_finished_one() {
        let updates = super::Updates::open(file("alpha"), number("0.9.0-alpha"));
        assert_eq!(updates.current().to_string(), "0.9.0-alpha");
        assert_eq!(updates.look(NOON, || answer("v0.8.0")), Ok(None));
        assert_eq!(updates.look(NOON, || answer("v0.9.0")), Ok(Some(number("0.9.0"))));
        assert_eq!(updates.news(), Some(number("0.9.0")));
    }

    #[test]
    fn the_version_of_the_app_has_a_page() {
        let page = number(env!("CARGO_PKG_VERSION")).page();
        assert_eq!(
            page,
            concat!(
                "https://github.com/riseshia/pianosh/releases/tag/v",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[test]
    fn a_newer_version_is_told_until_it_is_closed() {
        let file = file("closed");
        let updates = open(&file);
        updates.look_daily(NOON, || answer("v0.10.0"));
        assert_eq!(updates.news(), Some(number("0.10.0")));
        updates.close(number("0.10.0")).unwrap();
        assert_eq!(updates.news(), None);
        // Whoever asks is told all the same.
        assert_eq!(updates.look(NOON, || answer("v0.10.0")), Ok(Some(number("0.10.0"))));
        assert_eq!(open(&file).news(), None);
        updates.look_daily(NOON + super::DAY, || answer("v0.10.1"));
        assert_eq!(open(&file).news(), Some(number("0.10.1")));
    }

    #[test]
    fn nothing_is_told_of_versions_that_are_not_newer() {
        let updates = open(&file("older"));
        for tag in ["v0.9.0", "v0.8.12"] {
            assert_eq!(updates.look(NOON, || answer(tag)), Ok(None));
            assert_eq!(updates.news(), None);
        }
        assert_eq!(updates.look(NOON, || Ok(None)), Ok(None));
    }

    #[test]
    fn a_version_is_not_new_any_more_once_it_runs() {
        let file = file("updated");
        open(&file).look(NOON, || answer("v0.10.0")).unwrap();
        let updates = super::Updates::open(file, number("0.10.0"));
        assert_eq!(updates.news(), None);
    }

    #[test]
    fn wrong_answers_change_nothing() {
        let updates = open(&file("wrong"));
        updates.look(NOON, || answer("v0.10.0")).unwrap();
        for text in [
            "",
            "<!doctype html>",
            "[]",
            "{}",
            r#"{"tag_name":7,"draft":false,"prerelease":false}"#,
            r#"{"tag_name":"v1.0.0","draft":true,"prerelease":false}"#,
            r#"{"tag_name":"v1.0.0","draft":false,"prerelease":true}"#,
            r#"{"tag_name":"v1.0.0-nightly","draft":false,"prerelease":false}"#,
            r#"{"tag_name":"1.0.0","draft":false,"prerelease":false}"#,
        ] {
            assert!(updates.look(NOON, || Ok(Some(text.into()))).is_err(), "{text}");
        }
        assert!(updates.look(NOON, || Err("HTTP 403".into())).is_err());
        assert_eq!(updates.news(), Some(number("0.10.0")));
    }

    #[test]
    fn it_looks_once_a_day() {
        let file = file("daily");
        let asks = |now| {
            let mut asked = false;
            open(&file).look_daily(now, || {
                asked = true;
                Err("no connection".into())
            });
            asked
        };
        assert!(asks(NOON));
        assert!(!asks(NOON));
        assert!(!asks(NOON + super::DAY - 1));
        assert!(asks(NOON + super::DAY));
        // The clock was a year ahead and is right again.
        assert!(asks(NOON - 365 * super::DAY));
    }

    #[test]
    fn it_does_not_look_when_turned_off() {
        let file = file("off");
        let updates = open(&file);
        assert!(updates.is_on());
        updates.look(NOON, || answer("v0.10.0")).unwrap();
        updates.turn(false).unwrap();
        let updates = open(&file);
        assert!(!updates.is_on());
        assert_eq!(updates.news(), None);
        updates.look_daily(NOON + super::DAY, || panic!("it asks"));
        assert!(updates.look(NOON, || answer("v0.10.0")).is_ok_and(|n| n.is_some()));
    }

    #[test]
    fn it_does_not_ask_if_it_cannot_remember_that() {
        let updates = super::Updates::open(file("nowhere").join("x.json"), number("0.9.0"));
        updates.look_daily(NOON, || panic!("it asks"));
    }

    /// The only one that needs a network: `cargo test -p pianosh github -- --ignored --nocapture`.
    #[test]
    #[ignore = "asks GitHub"]
    fn github_answers() {
        let answer = super::ask().unwrap();
        println!("{:?}", answer.as_deref().map(super::released));
    }
}
