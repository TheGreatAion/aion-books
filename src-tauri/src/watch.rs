//! The watched folder: books copied into it are added by themselves.
use crate::app::App;
use crate::formats::is_book;
use crate::library;
use crate::store::text;
use notify::{RecursiveMode, Watcher};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_millis(1500);

/// Starts watching the folder chosen in Settings, if there is one.
pub fn start(app: &App) {
    stop(app);
    let folder = PathBuf::from(text(&app.store().data["settings"], "watchFolder"));
    if folder.as_os_str().is_empty() || !folder.exists() {
        return;
    }
    let (tx, rx) = channel::<PathBuf>();
    let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        for p in event.into_iter().flat_map(|e| e.paths) {
            if is_book(&p) {
                let _ = tx.send(p);
            }
        }
    });
    if let Ok(mut w) = watcher {
        if w.watch(&folder, RecursiveMode::Recursive).is_ok() {
            *app.watcher.lock().unwrap() = Some(w);
        }
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // Pick up anything already there that isn't in the library yet.
        import_quietly(&app, &folder);
        let mut waiting: HashMap<PathBuf, Instant> = HashMap::new();
        loop {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(p) => {
                    waiting.insert(p, Instant::now());
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return, // no longer watching
            }
            let ready: Vec<PathBuf> = waiting.iter().filter(|(_, at)| at.elapsed() > SETTLE).map(|(p, _)| p.clone()).collect();
            for p in ready {
                waiting.remove(&p);
                if copied(&p) {
                    import_quietly(&app, &p);
                }
            }
        }
    });
}

pub fn stop(app: &App) {
    app.watcher.lock().unwrap().take();
}

/// Waits for a file to stop growing, so a book isn't read half copied.
fn copied(file: &Path) -> bool {
    let mut last = None;
    for _ in 0..10 {
        let Ok(size) = std::fs::metadata(file).map(|m| m.len()) else { return false };
        if size > 0 && last == Some(size) {
            return true;
        }
        last = Some(size);
        std::thread::sleep(Duration::from_millis(700));
    }
    true
}

fn import_quietly(app: &App, path: &Path) {
    let added = library::import(app, &[path.to_path_buf()], true)["added"].clone();
    if added != 0 {
        app.notify();
        app.emit("import:auto", json!({ "added": added }));
    }
}
