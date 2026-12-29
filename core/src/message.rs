/// Something to tell the player. The app has the words for each `key` in every language, with `{detail}` where the
/// detail goes.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Message {
    key: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<Detail>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
enum Detail {
    /// The same in all languages, such as what the system says of an error.
    Plain(String),
    Message(Box<Message>),
}

impl Message {
    pub fn with(key: &'static str, detail: impl std::fmt::Display) -> Self {
        Self {
            key,
            detail: Some(Detail::Plain(detail.to_string())),
        }
    }

    pub fn because(key: &'static str, reason: Self) -> Self {
        Self {
            key,
            detail: Some(Detail::Message(Box::new(reason))),
        }
    }
}

impl From<&'static str> for Message {
    fn from(key: &'static str) -> Self {
        Self { key, detail: None }
    }
}

/// For whoever reads it without the app.
impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.detail {
            None => f.write_str(self.key),
            Some(Detail::Plain(detail)) => write!(f, "{}: {detail}", self.key),
            Some(Detail::Message(reason)) => write!(f, "{}: {reason}", self.key),
        }
    }
}

impl std::error::Error for Message {}
