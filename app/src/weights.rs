//! Fetch the files of the song model that cannot be passed on with the app.
//!
//! Their licence, CC BY-NC 4.0, is for use without profit, so each user gets them from the authors.

struct File {
    name: &'static str,
    source: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const FILES: [File; 2] = [
    File {
        name: "sheetsage2.safetensors",
        source: "https://huggingface.co/m-a-p/SheetSage2/resolve/fc5537d158e6045d5f45b3410c831fce638ca4c1/model.safetensors",
        bytes: 228_738_564,
        sha256: "b235f68091a5f5b644000f2b5acb57d1e70432aca2b34ab1b9cf27236e1f4274",
    },
    File {
        name: "mert2.safetensors",
        source: "https://huggingface.co/m-a-p/MERT-v2-FullSong/resolve/ef3b0e441d17b9f6ecd3b031d8d6d2d8f25fc683/model.safetensors",
        bytes: 2_529_812_848,
        sha256: "e6dd2ab187d6dd62b6521cd7d8f932e237acf0c5757745a7232082e28391350d",
    },
];
const PIECE: usize = 1 << 20;
/// Lies beside the files, so that whoever deletes them is asked again.
const AGREEMENT: &str = "agreed";

fn prepare(folder: &std::path::Path) -> Result<(), scoregen_core::message::Message> {
    std::fs::create_dir_all(folder).map_err(|e| scoregen_core::message::Message::with("error.model-folder", e))
}

pub fn agree(folder: &std::path::Path) -> Result<(), scoregen_core::message::Message> {
    prepare(folder)?;
    std::fs::write(folder.join(AGREEMENT), "").map_err(|e| scoregen_core::message::Message::with("error.save", e))
}

pub fn agreed(folder: &std::path::Path) -> bool {
    folder.join(AGREEMENT).exists()
}

pub fn missing(folder: &std::path::Path) -> bool {
    FILES.iter().any(|f| !folder.join(f.name).exists())
}

pub fn folder(folder: &std::path::Path) -> Result<&std::path::Path, scoregen_core::message::Message> {
    prepare(folder).map(|()| folder)
}

fn partial(folder: &std::path::Path, name: &str) -> std::path::PathBuf {
    folder.join(format!("{name}.part"))
}

/// How much has been downloaded so far.
pub fn bytes(folder: &std::path::Path) -> u64 {
    let size = |path: std::path::PathBuf| std::fs::metadata(path).map_or(0, |m| m.len());
    FILES
        .iter()
        .map(|f| size(folder.join(f.name)) + size(partial(folder, f.name)))
        .sum()
}

/// Also takes back the agreement.
pub fn delete(folder: &std::path::Path) -> Result<(), scoregen_core::message::Message> {
    let files = FILES
        .iter()
        .flat_map(|f| [folder.join(f.name), partial(folder, f.name)]);
    for path in files.chain([folder.join(AGREEMENT)]) {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(scoregen_core::message::Message::with("error.delete", e));
            }
            _ => {}
        }
    }
    Ok(())
}

/// `report` gets the share that is there.
pub fn fetch(folder: &std::path::Path, mut report: impl FnMut(f64)) -> Result<(), scoregen_core::message::Message> {
    prepare(folder)?;
    let all: u64 = FILES.iter().map(|f| f.bytes).sum();
    let mut before = 0;
    for file in &FILES {
        if !folder.join(file.name).exists() {
            file.fetch(folder, |bytes| report((before + bytes) as f64 / all as f64))?;
        }
        before += file.bytes;
    }
    Ok(())
}

impl File {
    fn fetch(
        &self,
        folder: &std::path::Path,
        mut report: impl FnMut(u64),
    ) -> Result<(), scoregen_core::message::Message> {
        use sha2::Digest;
        use std::io::{Read, Write};

        let failed = |e: String| scoregen_core::message::Message::with("error.download", e);
        let broken = |reason: &'static str| scoregen_core::message::Message::because("error.download", reason.into());
        let unwritable = |e: std::io::Error| scoregen_core::message::Message::with("error.save-model", e);
        // Kept when the download breaks off, to go on from there the next time.
        let partial = partial(folder, self.name);
        let mut hash = sha2::Sha256::new();
        let mut done = 0;
        let mut piece = vec![0; PIECE];
        if let Ok(mut earlier) = std::fs::File::open(&partial) {
            loop {
                let count = earlier.read(&mut piece).map_err(unwritable)?;
                if count == 0 {
                    break;
                }
                hash.update(&piece[..count]);
                done += count as u64;
            }
        }
        if done < self.bytes {
            let tls = ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build();
            let agent = ureq::Agent::config_builder().tls_config(tls).build().new_agent();
            let request = agent.get(self.source).header("Range", format!("bytes={done}-"));
            let mut response = request.call().map_err(|e| failed(e.to_string()))?;
            // A server that ignores the range starts over.
            let goes_on = response.status() == 206;
            if !goes_on {
                hash = sha2::Sha256::new();
                done = 0;
            }
            let mut output = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(goes_on)
                .truncate(!goes_on)
                .open(&partial)
                .map_err(unwritable)?;
            let mut body = response.body_mut().as_reader();
            loop {
                let count = body.read(&mut piece).map_err(|e| failed(e.to_string()))?;
                if count == 0 {
                    break;
                }
                output.write_all(&piece[..count]).map_err(unwritable)?;
                hash.update(&piece[..count]);
                done += count as u64;
                report(done);
            }
        }
        if done < self.bytes {
            return Err(broken("error.download-broken"));
        }
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != self.sha256 {
            let _ = std::fs::remove_file(&partial);
            return Err(broken("error.download-different"));
        }
        std::fs::rename(&partial, folder.join(self.name)).map_err(unwritable)
    }
}
