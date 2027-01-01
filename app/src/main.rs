#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod awake;
mod library;
mod pdf;
mod place;
mod sound;
mod update;
mod weights;

type Library<'a> = tauri::State<'a, std::sync::Arc<crate::library::Library>>;
type Updates<'a> = tauri::State<'a, std::sync::Arc<crate::update::Updates>>;
type Changed = Result<crate::library::Opened, scoregen_core::message::Message>;

/// Which score a command is about.
#[derive(serde::Deserialize)]
struct Open {
    id: String,
    version: crate::library::Version,
}

#[derive(serde::Deserialize)]
struct Passage {
    first: usize,
    count: usize,
    preview: Option<scoregen_core::session::Preview>,
}

#[derive(serde::Serialize)]
struct Written {
    musicxml: String,
    /// Beats to put white space in front of.
    gaps: Vec<f64>,
}

const NO_STAGE: &str = "error.no-such-arrangement";

impl Passage {
    fn check(&self, session: &scoregen_core::session::Session) -> Result<(), scoregen_core::message::Message> {
        let known = self.preview.is_none_or(|p| session.has(p.section, p.stage));
        if known { Ok(()) } else { Err(NO_STAGE.into()) }
    }
}

#[tauri::command(async)]
fn songs(library: Library) -> Vec<crate::library::Listed> {
    library.listing()
}

#[tauri::command(async)]
fn agree_to_download(library: Library) -> Result<(), scoregen_core::message::Message> {
    library.agree()
}

#[tauri::command(async)]
fn model(library: Library) -> crate::library::Model {
    library.model()
}

#[tauri::command(async)]
fn device(library: Library) -> crate::library::Device {
    library.device()
}

#[tauri::command]
fn hand(library: Library) -> scoregen_core::hand::Size {
    library.hand()
}

#[tauri::command(async)]
fn set_hand(library: Library, size: scoregen_core::hand::Size) -> Result<(), scoregen_core::message::Message> {
    if !scoregen_core::hand::Size::SPANS.contains(&size.span) {
        return Err("error.no-such-hand".into());
    }
    library.set_hand(size)
}

#[tauri::command]
fn extras(library: Library) -> scoregen_core::session::Extras {
    library.extras()
}

#[tauri::command(async)]
fn show_extra(
    library: Library,
    extra: crate::library::Extra,
    shown: bool,
) -> Result<(), scoregen_core::message::Message> {
    library.show_extra(extra, shown)
}

#[tauri::command(async)]
fn open_model_folder(library: Library) -> Result<(), scoregen_core::message::Message> {
    tauri_plugin_opener::open_path(library.model_folder()?, None::<&str>)
        .map_err(|e| scoregen_core::message::Message::with("error.open-model-folder", e))
}

#[tauri::command(async)]
fn delete_model(library: Library) -> Result<(), scoregen_core::message::Message> {
    library.delete_model()
}

/// The version in use, and whether the app looks for a newer one by itself.
#[derive(serde::Serialize)]
struct InUse {
    number: crate::update::Number,
    looks: bool,
}

#[tauri::command]
fn app_version(updates: Updates) -> InUse {
    InUse {
        number: updates.current(),
        looks: updates.is_on(),
    }
}

#[tauri::command(async)]
fn set_update_looks(updates: Updates, on: bool) -> Result<(), scoregen_core::message::Message> {
    updates.turn(on)
}

#[tauri::command]
fn update_news(updates: Updates) -> Option<crate::update::Number> {
    updates.news()
}

#[tauri::command(async)]
fn close_update_news(updates: Updates, number: crate::update::Number) -> Result<(), scoregen_core::message::Message> {
    updates.close(number)
}

#[tauri::command(async)]
fn look_for_update(updates: Updates) -> Result<Option<crate::update::Number>, scoregen_core::message::Message> {
    updates.look(crate::library::now(), crate::update::ask)
}

#[tauri::command(async)]
fn open_update_page(number: crate::update::Number) -> Result<(), scoregen_core::message::Message> {
    tauri_plugin_opener::open_url(number.page(), None::<&str>)
        .map_err(|e| scoregen_core::message::Message::with("error.open-page", e))
}

#[tauri::command(async)]
fn add_song(library: Library, path: std::path::PathBuf, vocal: bool) -> Result<(), scoregen_core::message::Message> {
    library.add(&path, vocal)
}

#[tauri::command(async)]
fn analyse_as(library: Library, id: &str, kind: &str, vocal: bool) -> Result<(), scoregen_core::message::Message> {
    library.analyse_as(id, kind, vocal)
}

#[tauri::command(async)]
fn write_anew(library: Library, id: &str, keep: bool) -> Result<(), scoregen_core::message::Message> {
    library.write_anew(id, keep)
}

#[tauri::command(async)]
fn decline_offer(library: Library, id: &str) -> Result<(), scoregen_core::message::Message> {
    library.decline(id)
}

#[tauri::command(async)]
fn delete_earlier(library: Library, open: Open) -> Result<(), scoregen_core::message::Message> {
    library.delete_earlier(&open.id, &open.version)
}

#[tauri::command(async)]
fn set_title(library: Library, id: &str, title: String) -> Result<(), scoregen_core::message::Message> {
    library.set_title(id, title)
}

#[tauri::command(async)]
fn cancel(library: Library, id: &str) -> Result<(), scoregen_core::message::Message> {
    library.cancel(id)
}

#[tauri::command(async)]
fn retry(library: Library, id: &str) -> Result<(), scoregen_core::message::Message> {
    library.retry(id)
}

#[tauri::command(async)]
fn remove_song(library: Library, id: &str) -> Result<(), scoregen_core::message::Message> {
    library.remove(id)
}

#[tauri::command(async)]
fn state(library: Library, open: Open) -> Changed {
    // Kept at once, because the first proposals were made just now.
    library.change(&open.id, &open.version, |_| Ok(()))
}

#[tauri::command(async)]
fn set_stage(library: Library, open: Open, stage: usize, section: Option<usize>, everywhere: bool) -> Changed {
    library.change(&open.id, &open.version, |session| {
        if !session.has(section, stage) {
            return Err(NO_STAGE.into());
        }
        session.set_stage(stage, section, everywhere);
        Ok(())
    })
}

#[tauri::command(async)]
fn propose(library: Library, open: Open, section: usize, wanted: Option<usize>) -> Changed {
    library.change(&open.id, &open.version, |session| {
        if !session.has(Some(section), 0) || wanted.is_some_and(|w| w > 2) {
            return Err(NO_STAGE.into());
        }
        session
            .propose(section, wanted)
            .map_err(|_| "error.no-more-ideas".into())
    })
}

#[tauri::command(async)]
fn match_others(library: Library, open: Open) -> Changed {
    library.change(&open.id, &open.version, |session| {
        session.match_others();
        Ok(())
    })
}

#[tauri::command(async)]
fn undo(library: Library, open: Open) -> Changed {
    library.change(&open.id, &open.version, |session| {
        session.undo();
        Ok(())
    })
}

#[tauri::command(async)]
fn redo(library: Library, open: Open) -> Changed {
    library.change(&open.id, &open.version, |session| {
        session.redo();
        Ok(())
    })
}

#[tauri::command(async)]
fn arrangements(
    library: Library,
    open: Open,
) -> Result<scoregen_core::session::Arrangements, scoregen_core::message::Message> {
    library.with(&open.id, &open.version, |session| Ok(session.arrangements()))
}

#[tauri::command(async)]
fn open_arrangement(library: Library, open: Open, index: Option<usize>) -> Changed {
    library.change(&open.id, &open.version, |session| {
        session.open(index);
        Ok(())
    })
}

#[tauri::command(async)]
fn save_arrangement(library: Library, open: Open) -> Changed {
    library.change(&open.id, &open.version, |session| {
        session.save();
        Ok(())
    })
}

#[tauri::command(async)]
fn save_new_arrangement(library: Library, open: Open, name: Option<String>) -> Changed {
    library.change(&open.id, &open.version, |session| {
        session.save_as_new(name);
        Ok(())
    })
}

#[tauri::command(async)]
fn rename_arrangement(library: Library, open: Open, name: Option<String>) -> Changed {
    library.change(&open.id, &open.version, |session| {
        session.rename(name);
        Ok(())
    })
}

#[tauri::command(async)]
fn delete_arrangement(library: Library, open: Open) -> Changed {
    library.delete_arrangement(&open.id, &open.version)
}

#[tauri::command(async)]
fn score(
    library: Library,
    open: Open,
    passage: Passage,
    against: Option<scoregen_core::session::Against>,
) -> Result<Written, scoregen_core::message::Message> {
    library.with(&open.id, &open.version, |session| {
        passage.check(session)?;
        if against.as_ref().is_some_and(|a| !session.has_all(a)) {
            return Err(NO_STAGE.into());
        }
        let (musicxml, gaps) = session.musicxml(
            passage.first,
            passage.count,
            passage.preview,
            against.as_ref(),
            library.extras(),
        );
        Ok(Written { musicxml, gaps })
    })
}

#[tauri::command(async)]
fn sound(
    library: Library,
    open: Open,
    passage: Passage,
) -> Result<tauri::ipc::Response, scoregen_core::message::Message> {
    let notes = library.with(&open.id, &open.version, |session| {
        passage.check(session)?;
        Ok(session.sounding(&session.excerpt(passage.first, passage.count, passage.preview)))
    })?;
    Ok(tauri::ipc::Response::new(crate::sound::wav(&notes)?))
}

#[tauri::command(async)]
fn file_name(library: Library, open: Open, arrangement: &str) -> Result<String, scoregen_core::message::Message> {
    library.with(&open.id, &open.version, |session| Ok(session.file_name(arrangement)))
}

fn write(path: &std::path::Path, bytes: &[u8]) -> Result<(), scoregen_core::message::Message> {
    std::fs::write(path, bytes).map_err(|e| scoregen_core::message::Message::with("error.save", e))
}

#[tauri::command(async)]
fn save_musicxml(
    library: Library,
    open: Open,
    path: std::path::PathBuf,
) -> Result<(), scoregen_core::message::Message> {
    let text = library.with(&open.id, &open.version, |session| {
        let bars = session.song().bars.len();
        Ok(session.musicxml(0, bars, None, None, library.extras()).0)
    })?;
    write(&path, text.as_bytes())
}

#[tauri::command(async)]
fn save_pdf(pages: Vec<String>, title: &str, path: std::path::PathBuf) -> Result<(), scoregen_core::message::Message> {
    write(&path, &crate::pdf::from_pages(&pages, title)?)
}

fn main() {
    use tauri::Manager;
    let result = tauri::Builder::default()
        // The first of the plugins, so that a second app ends before it does anything.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            if let Some(window) = app.get_webview_window("main") {
                crate::place::open(&window, folder.join("window.json"))?;
            }
            // Beside the executable, but on macOS in the folder of the bundle that is signed as data.
            let shipped = app.path().resource_dir()?.join("models");
            let listener = crate::analysis::Listener::new(shipped, folder.join("models"));
            app.manage(crate::library::Library::open(folder.join("songs"), listener)?);
            let current = env!("CARGO_PKG_VERSION").parse()?;
            let updates = std::sync::Arc::new(crate::update::Updates::open(folder.join("update.json"), current));
            app.manage(updates.clone());
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                updates.look_daily(crate::library::now(), crate::update::ask);
                // The song list may have been shown before the answer came.
                let _ = tauri::Emitter::emit(&handle, "update-news", ());
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            songs,
            agree_to_download,
            model,
            device,
            hand,
            set_hand,
            extras,
            show_extra,
            open_model_folder,
            delete_model,
            app_version,
            set_update_looks,
            update_news,
            close_update_news,
            look_for_update,
            open_update_page,
            add_song,
            analyse_as,
            write_anew,
            decline_offer,
            delete_earlier,
            set_title,
            cancel,
            retry,
            remove_song,
            state,
            set_stage,
            propose,
            match_others,
            undo,
            redo,
            arrangements,
            open_arrangement,
            save_arrangement,
            save_new_arrangement,
            rename_arrangement,
            delete_arrangement,
            score,
            sound,
            file_name,
            save_musicxml,
            save_pdf
        ])
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|app, event| {
            if let tauri::RunEvent::Exit = event
                && let Some(library) = app.try_state::<std::sync::Arc<crate::library::Library>>()
            {
                library.leave();
            }
        }),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
