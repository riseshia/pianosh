//! Fetch what the networks have learned, from the addresses where their authors publish it.
//!
//! The graphs in the app refer to places in exactly these files.

struct File {
    name: &'static str,
    source: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const FILES: [File; 5] = [
    File {
        name: "transkun.pt",
        source: "https://raw.githubusercontent.com/Yujia-Yan/Transkun/c5cb8370e17b4a1650b5971ba87ee4b0d208e5b6/transkun/pretrained/2.0.pt",
        bytes: 56_408_978,
        sha256: "50a80010effc2a59ffcd068a95cd2b29bd7f23a27a3515bc3ccd209c89a3d44c",
    },
    // The authors give no address with a version.
    File {
        name: "beat_this.ckpt",
        source: "https://cloud.cp.jku.at/public.php/dav/files/7ik4RrBKTS273gp/final0.ckpt",
        bytes: 81_058_141,
        sha256: "8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331",
    },
    File {
        name: "htdemucs.th",
        source: "https://dl.fbaipublicfiles.com/demucs/hybrid_transformer/955717e8-8726e21a.th",
        bytes: 84_141_911,
        sha256: "8726e21a993978c7ba086d3872e7608d7d5bfca646ca4aca459ffda844faa8b4",
    },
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
/// Only the bars of piano recordings need it, and they can be guessed without.
const BARS: File = File {
    name: "bars.safetensors",
    source: "https://huggingface.co/anime-song/SheetSage2-Refined/resolve/5e9c494941b8c0bb322d9f17f365a6f886d5e562/heads/beat-v7u.safetensors",
    bytes: 7_974_664,
    sha256: "52e60b821924a3100ffd523c12d5851dd445f1f92356da4ed6c969daf5f3ab07",
};
const PIECE: usize = 1 << 20;
/// Lies beside the files, so that whoever deletes them is asked again.
const AGREEMENT: &str = "agreed";
/// What is written in it. Agreements from before `BARS` are empty and do not hold for that.
const TERMS: &str = "m-a-p, anime-song";
/// Held while files are fetched or deleted, for the app may be open twice.
const LOCK: &str = "lock";
/// A server that says nothing for so long is given up.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);
/// How often somebody who waits looks whether to stop.
const GLANCE: std::time::Duration = std::time::Duration::from_millis(100);

enum Sent {
    Start {
        /// Whether it goes on where the earlier download ended.
        goes_on: bool,
        length: Option<u64>,
    },
    Piece(Vec<u8>),
}

/// Asks for a file from this byte on. A thread of its own listens to the server, so that a silent one keeps nobody from
/// stopping. The thread ends when nobody wants the pieces any more.
fn ask(source: &'static str, from: u64) -> Result<std::sync::mpsc::Receiver<Result<Sent, String>>, std::io::Error> {
    use std::io::Read;

    let (sender, sent) = std::sync::mpsc::sync_channel(4);
    let listen = move |sender: &std::sync::mpsc::SyncSender<Result<Sent, String>>| {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_connect(Some(PATIENCE))
            .timeout_per_read(Some(PATIENCE))
            .build()
            .new_agent();
        let request = agent.get(source).header("Range", format!("bytes={from}-"));
        let mut response = request.call().map_err(|e| e.to_string())?;
        let start = Sent::Start {
            goes_on: response.status() == 206,
            length: response.body().content_length(),
        };
        let mut wanted = sender.send(Ok(start)).is_ok();
        let mut body = response.body_mut().as_reader();
        let mut piece = vec![0; PIECE];
        while wanted {
            let count = body.read(&mut piece).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            wanted = sender.send(Ok(Sent::Piece(piece[..count].to_vec()))).is_ok();
        }
        Ok(())
    };
    std::thread::Builder::new().spawn(move || {
        if let Err(error) = listen(&sender) {
            let _ = sender.send(Err(error));
        }
    })?;
    Ok(sent)
}

fn prepare(folder: &std::path::Path) -> Result<(), scoregen_core::message::Message> {
    std::fs::create_dir_all(folder).map_err(|e| scoregen_core::message::Message::with("error.model-folder", e))
}

pub fn agree(folder: &std::path::Path) -> Result<(), scoregen_core::message::Message> {
    prepare(folder)?;
    std::fs::write(folder.join(AGREEMENT), TERMS).map_err(|e| scoregen_core::message::Message::with("error.save", e))
}

pub fn agreed(folder: &std::path::Path) -> bool {
    folder.join(AGREEMENT).exists()
}

/// Whether the user has also accepted the terms of the author of `BARS`.
pub fn agreed_to_bars(folder: &std::path::Path) -> bool {
    std::fs::read_to_string(folder.join(AGREEMENT)).is_ok_and(|terms| terms == TERMS)
}

pub fn folder(folder: &std::path::Path) -> Result<&std::path::Path, scoregen_core::message::Message> {
    prepare(folder).map(|()| folder)
}

fn lock_file(folder: &std::path::Path) -> Result<std::fs::File, scoregen_core::message::Message> {
    prepare(folder)?;
    std::fs::File::create(folder.join(LOCK)).map_err(|e| scoregen_core::message::Message::with("error.save-model", e))
}

fn size(path: &std::path::Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

fn all() -> impl Iterator<Item = &'static File> {
    FILES.iter().chain([&BARS])
}

/// How much has been downloaded so far, and how much is still to come.
pub fn amounts(folder: &std::path::Path) -> (u64, u64) {
    let there: u64 = all().map(|f| f.there(folder)).sum();
    (there, all().map(|f| f.bytes).sum::<u64>() - there)
}

/// Whether anything is missing that an analysis cannot do without.
pub fn missing(folder: &std::path::Path) -> bool {
    FILES.iter().any(|f| !f.complete(folder))
}

pub fn missing_bars(folder: &std::path::Path) -> bool {
    !BARS.complete(folder)
}

/// Also takes back the agreement.
pub fn delete(folder: &std::path::Path) -> Result<(), scoregen_core::message::Message> {
    let lock = lock_file(folder)?;
    if lock.try_lock().is_err() {
        return Err("error.busy".into());
    }
    let files = all().flat_map(|f| [folder.join(f.name), f.partial(folder)]);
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

/// Fetches what is missing, if the user has agreed and unless the task is stopped. `report` gets how many bytes of how many are there.
pub fn fetch(
    folder: &std::path::Path,
    task: &scoregen_listen::task::Task,
    report: impl FnMut(u64, u64),
) -> Result<(), crate::analysis::Halt> {
    fetch_all(&FILES, agreed, folder, task, report)
}

/// The same for what hears the bars.
pub fn fetch_bars(
    folder: &std::path::Path,
    task: &scoregen_listen::task::Task,
    report: impl FnMut(u64, u64),
) -> Result<(), crate::analysis::Halt> {
    fetch_all(std::slice::from_ref(&BARS), agreed_to_bars, folder, task, report)
}

fn fetch_all(
    files: &[File],
    agreed: fn(&std::path::Path) -> bool,
    folder: &std::path::Path,
    task: &scoregen_listen::task::Task,
    mut report: impl FnMut(u64, u64),
) -> Result<(), crate::analysis::Halt> {
    if files.iter().all(|f| f.complete(folder)) {
        return Ok(());
    }
    if !agreed(folder) {
        return Err(crate::analysis::Halt::Unagreed);
    }
    let lock = lock_file(folder)?;
    while let Err(error) = lock.try_lock() {
        if let std::fs::TryLockError::Error(e) = error {
            return Err(scoregen_core::message::Message::with("error.save-model", e).into());
        }
        task.check()?;
        std::thread::sleep(GLANCE);
    }
    // The agreement goes with the models, which may have been deleted in the meantime.
    if !agreed(folder) {
        return Err(crate::analysis::Halt::Unagreed);
    }
    let all = files.iter().map(|f| f.bytes).sum();
    for file in files {
        if !file.complete(folder) {
            let others: u64 = files
                .iter()
                .filter(|f| f.name != file.name)
                .map(|f| f.there(folder))
                .sum();
            file.fetch(folder, task, |bytes| report(others + bytes, all))?;
        }
    }
    Ok(())
}

impl File {
    fn partial(&self, folder: &std::path::Path) -> std::path::PathBuf {
        folder.join(format!("{}.part", self.name))
    }

    /// Only a file whose contents were checked gets its name.
    fn complete(&self, folder: &std::path::Path) -> bool {
        size(&folder.join(self.name)) == self.bytes
    }

    fn there(&self, folder: &std::path::Path) -> u64 {
        if self.complete(folder) {
            self.bytes
        } else {
            size(&self.partial(folder)).min(self.bytes)
        }
    }

    fn fetch(
        &self,
        folder: &std::path::Path,
        task: &scoregen_listen::task::Task,
        mut report: impl FnMut(u64),
    ) -> Result<(), scoregen_core::message::Message> {
        use sha2::Digest;
        use std::io::{Read, Write};

        let failed = |e: String| scoregen_core::message::Message::with("error.download", e);
        let broken = |reason: &'static str| scoregen_core::message::Message::because("error.download", reason.into());
        let unwritable = |e: std::io::Error| scoregen_core::message::Message::with("error.save-model", e);
        // Kept when the download breaks off, to go on from there the next time.
        let partial = self.partial(folder);
        let mut output = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&partial)
            .map_err(unwritable)?;
        let mut hash = sha2::Sha256::new();
        let mut done = 0;
        let mut piece = vec![0; PIECE];
        loop {
            task.check()?;
            let count = output.read(&mut piece).map_err(unwritable)?;
            if count == 0 {
                break;
            }
            hash.update(&piece[..count]);
            done += count as u64;
            report(done.min(self.bytes));
        }
        if done < self.bytes {
            let sent = ask(self.source, done).map_err(|e| failed(e.to_string()))?;
            let next = || {
                loop {
                    task.check()?;
                    match sent.recv_timeout(GLANCE) {
                        Ok(sent) => {
                            // A server that starts over would cost what is there, just before the end.
                            task.check()?;
                            return sent.map(Some).map_err(failed);
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
                    }
                }
            };
            let Some(Sent::Start { goes_on, length }) = next()? else {
                return Err(broken("error.download-broken"));
            };
            let begin = if goes_on { done } else { 0 };
            // It may be a page that says the file has moved, or the login of a network, which must not take the place of what
            // is there.
            if length != Some(self.bytes - begin) {
                return Err(broken("error.download-different"));
            }
            // A server that ignores the range starts over.
            if !goes_on {
                hash = sha2::Sha256::new();
                done = 0;
                output
                    .set_len(0)
                    .and_then(|()| std::io::Seek::rewind(&mut output))
                    .map_err(unwritable)?;
            }
            while let Some(Sent::Piece(piece)) = next()? {
                output.write_all(&piece).map_err(unwritable)?;
                hash.update(&piece);
                done += piece.len() as u64;
                report(done);
            }
        }
        if done < self.bytes {
            return Err(broken("error.download-broken"));
        }
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != self.sha256 {
            drop(output);
            let _ = std::fs::remove_file(&partial);
            return Err(broken("error.download-different"));
        }
        // Without this, a power failure could leave the name on a file with holes.
        output.sync_all().map_err(unwritable)?;
        drop(output);
        std::fs::rename(&partial, folder.join(self.name)).map_err(unwritable)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    const CONTENTS: &[u8] = b"what a network has learned";
    const SHA256: &str = "849a0eccf5788488079a81fba84a37ca0ce8048ddec7a4b349194498b5e0c9d3";

    /// A folder of its own for each test.
    fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("pianosh-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Answers one request with these bytes and returns what was asked.
    fn server(answer: Vec<u8>) -> (&'static str, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/file", listener.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = vec![];
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            // The other side may have hung up already.
            let _ = stream.write_all(&answer);
            String::from_utf8(request).unwrap().to_lowercase()
        });
        (address.leak(), asked)
    }

    fn file(source: &'static str) -> super::File {
        super::File {
            name: "file",
            source,
            bytes: CONTENTS.len() as u64,
            sha256: SHA256,
        }
    }

    fn answer(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        [
            format!("HTTP/1.1 {status}\r\nConnection: close\r\n{headers}\r\n").as_bytes(),
            body,
        ]
        .concat()
    }

    #[test]
    fn a_whole_file_gets_its_name() {
        let folder = folder("whole");
        let (source, asked) = server(answer("200 OK", "Content-Length: 26\r\n", CONTENTS));
        let mut last = 0;
        file(source).fetch(&folder, &Default::default(), |b| last = b).unwrap();
        assert!(asked.join().unwrap().contains("range: bytes=0-"));
        assert_eq!(last, 26);
        assert_eq!(std::fs::read(folder.join("file")).unwrap(), CONTENTS);
        assert!(!folder.join("file.part").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_broken_download_goes_on() {
        let folder = folder("goes-on");
        let (source, asked) = server(answer("200 OK", "Content-Length: 26\r\n", &CONTENTS[..10]));
        assert!(file(source).fetch(&folder, &Default::default(), |_| ()).is_err());
        asked.join().unwrap();
        assert!(!file(source).complete(&folder));
        assert_eq!(file(source).there(&folder), 10);

        let headers = "Content-Length: 16\r\nContent-Range: bytes 10-25/26\r\n";
        let (source, asked) = server(answer("206 Partial Content", headers, &CONTENTS[10..]));
        file(source).fetch(&folder, &Default::default(), |_| ()).unwrap();
        assert!(asked.join().unwrap().contains("range: bytes=10-"));
        assert_eq!(std::fs::read(folder.join("file")).unwrap(), CONTENTS);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_server_may_start_over() {
        let folder = folder("starts-over");
        std::fs::write(folder.join("file.part"), &CONTENTS[..10]).unwrap();
        let (source, asked) = server(answer("200 OK", "Content-Length: 26\r\n", CONTENTS));
        file(source).fetch(&folder, &Default::default(), |_| ()).unwrap();
        asked.join().unwrap();
        assert_eq!(std::fs::read(folder.join("file")).unwrap(), CONTENTS);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_crash_before_the_name_needs_no_download() {
        let folder = folder("crash");
        std::fs::write(folder.join("file.part"), CONTENTS).unwrap();
        file("http://127.0.0.1:1/")
            .fetch(&folder, &Default::default(), |_| ())
            .unwrap();
        assert!(file("").complete(&folder));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn other_contents_are_refused() {
        let folder = folder("others");
        let endless = [CONTENTS, CONTENTS, CONTENTS].concat();
        let page = b"<p>moved</p>";
        for (headers, body) in [
            ("Content-Length: 26\r\n", b"What a network has learned".as_slice()),
            ("Content-Length: 12\r\n", page.as_slice()),
            ("", endless.as_slice()),
        ] {
            let (source, asked) = server(answer("200 OK", headers, body));
            let error = file(source).fetch(&folder, &Default::default(), |_| ()).unwrap_err();
            assert_eq!(error.to_string(), "error.download: error.download-different");
            asked.join().unwrap();
            assert!(!folder.join("file").exists());
            assert_eq!(file("").there(&folder), 0);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_page_in_between_keeps_what_is_there() {
        let folder = folder("page");
        std::fs::write(folder.join("file.part"), &CONTENTS[..10]).unwrap();
        for headers in ["Content-Length: 12\r\n", ""] {
            let (source, asked) = server(answer("200 OK", headers, b"<p>login</p>"));
            assert!(file(source).fetch(&folder, &Default::default(), |_| ()).is_err());
            asked.join().unwrap();
            assert_eq!(file("").there(&folder), 10);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn nothing_is_deleted_during_a_download() {
        let folder = folder("lock");
        std::fs::write(folder.join("transkun.pt.part"), CONTENTS).unwrap();
        let lock = super::lock_file(&folder).unwrap();
        lock.lock().unwrap();
        assert!(super::delete(&folder).is_err());
        drop(lock);
        assert_eq!(super::amounts(&folder).0, 26);
        super::delete(&folder).unwrap();
        assert_eq!(super::amounts(&folder).0, 0);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_error_of_the_server_keeps_what_is_there() {
        let folder = folder("error");
        std::fs::write(folder.join("file.part"), &CONTENTS[..10]).unwrap();
        let (source, asked) = server(answer("503 Busy", "Content-Length: 0\r\n", b""));
        assert!(file(source).fetch(&folder, &Default::default(), |_| ()).is_err());
        asked.join().unwrap();
        assert_eq!(file("").there(&folder), 10);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_stopped_download_goes_on_the_next_time() {
        let folder = folder("stopped");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/file", listener.local_addr().unwrap());
        // Sends a part and then says nothing until the other side has hung up.
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let begin = answer("200 OK", "Content-Length: 26\r\n", &CONTENTS[..10]);
            stream.write_all(&begin).unwrap();
            stream
        });
        let task = scoregen_listen::task::Task::default();
        let start = std::time::Instant::now();
        let stopped = file(address.leak()).fetch(&folder, &task, |bytes| {
            assert_eq!(bytes, 10);
            task.stop();
        });
        assert_eq!(stopped, Err("song.cancelled".into()));
        assert!(start.elapsed() < super::PATIENCE / 10);
        drop(server.join().unwrap());
        assert_eq!(file("").there(&folder), 10);

        let headers = "Content-Length: 16\r\nContent-Range: bytes 10-25/26\r\n";
        let (source, asked) = super::tests::server(answer("206 Partial Content", headers, &CONTENTS[10..]));
        file(source).fetch(&folder, &Default::default(), |_| ()).unwrap();
        assert!(asked.join().unwrap().contains("range: bytes=10-"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn whoever_waits_for_another_download_can_stop() {
        let folder = folder("waits");
        let lock = super::lock_file(&folder).unwrap();
        lock.lock().unwrap();
        super::agree(&folder).unwrap();
        let task = scoregen_listen::task::Task::default();
        std::thread::scope(|threads| {
            let waiting = threads.spawn(|| super::fetch(&folder, &task, |_, _| ()));
            std::thread::sleep(2 * super::GLANCE);
            assert!(!waiting.is_finished());
            task.stop();
            let halt = waiting.join().unwrap().unwrap_err();
            assert!(matches!(halt, crate::analysis::Halt::Failed(m) if m == "song.cancelled".into()));
        });
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_older_agreement_does_not_hold_for_the_bars() {
        let folder = folder("terms");
        assert!(!super::agreed(&folder));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(super::AGREEMENT), "").unwrap();
        assert!(super::agreed(&folder) && !super::agreed_to_bars(&folder));
        let result = super::fetch_bars(&folder, &Default::default(), |_, _| ());
        assert!(matches!(result, Err(crate::analysis::Halt::Unagreed)));
        super::agree(&folder).unwrap();
        assert!(super::agreed(&folder) && super::agreed_to_bars(&folder));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn models_deleted_in_the_meantime_are_not_fetched() {
        let folder = folder("revoked");
        super::agree(&folder).unwrap();
        let lock = super::lock_file(&folder).unwrap();
        lock.lock().unwrap();
        std::thread::scope(|threads| {
            let waiting = threads.spawn(|| super::fetch(&folder, &Default::default(), |_, _| ()));
            std::thread::sleep(2 * super::GLANCE);
            assert!(!waiting.is_finished());
            std::fs::remove_file(folder.join(super::AGREEMENT)).unwrap();
            drop(lock);
            assert!(matches!(waiting.join().unwrap(), Err(crate::analysis::Halt::Unagreed)));
        });
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_answer_after_the_stop_costs_nothing() {
        let folder = folder("late");
        std::fs::write(folder.join("file.part"), &CONTENTS[..10]).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/file", listener.local_addr().unwrap());
        let task = scoregen_listen::task::Task::default();
        std::thread::scope(|threads| {
            threads.spawn(|| {
                let (mut stream, _) = listener.accept().unwrap();
                task.stop();
                let _ = stream.write_all(&answer("200 OK", "Content-Length: 26\r\n", CONTENTS));
                // Hanging up before the request is read could take the answer back.
                let _ = stream.read(&mut [0; 1024]);
            });
            assert!(file(address.leak()).fetch(&folder, &task, |_| ()).is_err());
        });
        assert_eq!(file("").there(&folder), 10);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
