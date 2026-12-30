//! Tells whether an analysis was made by the `listen` that is here now. The example `hear` uses this file as well.

/// By file, a number that changes with its contents.
pub type Stamp = std::collections::BTreeMap<String, String>;

/// What a file is recognised by. Comments, blank lines, indentation and tests do not change what is heard.
pub fn mark(name: &str, contents: &[u8]) -> String {
    let code = std::str::from_utf8(contents).ok().filter(|_| name.ends_with(".rs"));
    let plain = code.map(|text| {
        let lines = text.lines().map(str::trim).take_while(|l| *l != "#[cfg(test)]");
        lines
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .collect::<String>()
    });
    // FNV-1a, because the hashes of the standard library may change with its version.
    let bytes = plain.as_ref().map_or(contents, |text| text.as_bytes());
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}
