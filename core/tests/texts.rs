//! Every language has words for all that the app says.

type Texts = std::collections::BTreeMap<String, String>;

const LANGUAGES: [&str; 3] = ["ko", "en", "ja"];

fn project() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn texts(language: &str) -> Texts {
    let path = project().join(format!("app/ui/locales/{language}.json"));
    let text = std::fs::read_to_string(path).unwrap();
    let texts: Texts = serde_json::from_str(&text).unwrap();
    let lines = text.lines().filter(|l| l.contains("\": \"")).count();
    assert_eq!(texts.len(), lines, "{language} has a key twice");
    texts
}

/// Places for values, such as `{detail}`.
fn places(text: &str) -> Vec<&str> {
    let mut found: Vec<_> = text
        .split('{')
        .skip(1)
        .map(|rest| rest.split('}').next().unwrap())
        .collect();
    found.sort_unstable();
    found
}

fn sources() -> Vec<(String, String)> {
    let folders = [
        ("app/ui", "js"),
        ("app/ui", "html"),
        ("app/src", "rs"),
        ("core/src", "rs"),
        ("listen/src", "rs"),
    ];
    let mut found = vec![];
    for (folder, kind) in folders {
        for item in std::fs::read_dir(project().join(folder)).unwrap().flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if name.ends_with(&format!(".{kind}")) && !name.starts_with("verovio") {
                found.push((
                    format!("{folder}/{name}"),
                    std::fs::read_to_string(item.path()).unwrap(),
                ));
            }
        }
    }
    found
}

#[test]
fn all_languages_say_the_same() {
    let first = texts(LANGUAGES[0]);
    for language in &LANGUAGES[1..] {
        let other = texts(language);
        assert!(first.keys().eq(other.keys()), "{language} has other keys");
        for (key, text) in &first {
            assert_eq!(places(text), places(&other[key]), "{key} in {language}");
        }
    }
}

#[test]
fn every_text_is_known_and_used() {
    let texts = texts(LANGUAGES[0]);
    let groups: std::collections::BTreeSet<_> = texts.keys().map(|k| k.split('.').next().unwrap()).collect();
    let mut used = std::collections::BTreeSet::new();
    for (name, source) in sources() {
        for word in source.split(['"', '\'']) {
            let Some((group, rest)) = word.split_once('.') else {
                continue;
            };
            let plain = !rest.is_empty() && rest.chars().all(|c| c.is_ascii_lowercase() || c == '-');
            if groups.contains(group) && plain && !["css", "html", "js", "json", "onnx", "safetensors"].contains(&rest)
            {
                assert!(texts.contains_key(word), "{word} in {name} has no text");
                used.insert(word.to_string());
            }
        }
    }
    let unused: Vec<_> = texts.keys().filter(|k| !used.contains(*k)).collect();
    assert!(unused.is_empty(), "nothing says {unused:?}");
}

#[test]
fn no_words_are_left_in_the_code() {
    for (name, source) in sources() {
        for (i, line) in source.lines().enumerate() {
            // The languages are listed by their own names.
            let foreign =
                |c: char| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}');
            assert!(
                line.starts_with("export const LOCALES") || !line.contains(foreign),
                "{name}:{}: {line}",
                i + 1
            );
        }
    }
}
