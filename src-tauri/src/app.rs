//! What the rest of the backend shares: where things are kept, the library in
//! memory, and saving it.
use crate::book_files::BookFiles;
use crate::formats::file_name;
use crate::store::{text, Store};
use crate::updates::Updates;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// The library's folders. Everything in it belongs to the reader, so nothing
/// here is ever cleared out.
pub struct Dirs {
    pub root: PathBuf,
    pub books: PathBuf,
    pub covers: PathBuf,
    pub locations: PathBuf,
    pub fonts: PathBuf,
    pub thumbs: PathBuf,
}

/// The parts of the library that are backed up, restored and moved. Thumbnails
/// aren't: they're made again from the covers.
pub const DATA_DIRS: &[&str] = &["books", "covers", "locations", "fonts"];

impl Dirs {
    pub fn new(root: PathBuf) -> std::io::Result<Dirs> {
        let at = |name: &str| root.join(name);
        let dirs = Dirs { books: at("books"), covers: at("covers"), locations: at("locations"), fonts: at("fonts"), thumbs: at("thumbs"), root };
        for d in [&dirs.root, &dirs.books, &dirs.covers, &dirs.locations, &dirs.fonts, &dirs.thumbs] {
            fs::create_dir_all(d)?;
        }
        Ok(dirs)
    }

    /// Where a book's file lives in the library (older books are all EPUBs).
    pub fn book(&self, book: &Value) -> PathBuf {
        let format = Some(text(book, "format")).filter(|f| !f.is_empty()).unwrap_or("epub");
        self.books.join(format!("{}.{format}", text(book, "id")))
    }

    pub fn thumb(&self, cover: &str) -> PathBuf {
        self.thumbs.join(thumb_name(cover))
    }
}

pub fn thumb_name(cover: &str) -> String {
    format!("{}.jpg", Path::new(cover).file_stem().unwrap_or_default().to_string_lossy())
}

pub struct Shared {
    pub handle: AppHandle,
    /// This PC's own folder: settings that aren't part of the library (config.json).
    pub user_data: PathBuf,
    pub dirs: Dirs,
    store: Mutex<Store>,
    /// Counts changes, so only the last of a quick run of them writes the file.
    changes: AtomicU64,
    /// Set once the files on disk have been replaced: nothing in memory may be written over them.
    pub frozen: AtomicBool,
    pub files: BookFiles,
    /// One import at a time: the watched folder and the window can both start one.
    pub importing: Mutex<()>,
    pub pending_open: Mutex<Vec<PathBuf>>,
    pub system_dark: AtomicBool,
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
    pub updates: Updates,
    pub drops: crate::drops::Drops,
    #[cfg(feature = "test-hooks")]
    pub test_answer: Mutex<Option<Vec<PathBuf>>>,
}

pub type App = Arc<Shared>;

impl Shared {
    pub fn new(handle: AppHandle, user_data: PathBuf, dirs: Dirs) -> App {
        Arc::new(Shared {
            store: Mutex::new(Store::open(&dirs.root)),
            handle,
            user_data,
            dirs,
            changes: AtomicU64::new(0),
            frozen: AtomicBool::new(false),
            files: BookFiles::default(),
            importing: Mutex::new(()),
            pending_open: Mutex::default(),
            system_dark: AtomicBool::new(false),
            watcher: Mutex::new(None),
            updates: Updates::default(),
            drops: Default::default(),
            #[cfg(feature = "test-hooks")]
            test_answer: Mutex::new(None),
        })
    }

    pub fn store(&self) -> MutexGuard<'_, Store> {
        // A command that failed halfway doesn't lock everyone else out.
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes the library to disk a moment from now, once a run of changes is over.
    pub fn save(self: &Arc<Self>) {
        let mine = self.changes.fetch_add(1, Ordering::SeqCst) + 1;
        let app = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio_sleep(250).await;
            if app.changes.load(Ordering::SeqCst) == mine {
                app.flush();
            }
        });
    }

    /// Writes the library to disk now.
    pub fn flush(&self) {
        if self.frozen.load(Ordering::SeqCst) {
            return;
        }
        if let Err(e) = self.store().flush() {
            eprintln!("couldn't save the library: {e}");
        }
    }

    pub fn window(&self) -> Option<WebviewWindow> {
        self.handle.get_webview_window("main")
    }

    pub fn emit(&self, event: &str, payload: impl serde::Serialize + Clone) {
        let _ = self.handle.emit(event, payload);
    }

    /// Tells the window the library changed by itself (a watched folder, another PC).
    pub fn notify(&self) {
        let snap = self.snapshot();
        self.emit("library:changed", snap);
    }

    /// Everything the window shows, in one piece.
    pub fn snapshot(&self) -> Value {
        self.snapshot_of(&self.store())
    }

    pub fn snapshot_of(&self, store: &Store) -> Value {
        json!({
            "books": store.books().iter().map(|b| self.book_view(b)).collect::<Vec<_>>(),
            "shelves": store.data["shelves"],
            "settings": store.data["settings"],
            "orders": store.data["orders"],
            "fonts": crate::custom_fonts::families(store),
        })
    }

    /// A book as the window sees it. The grid shows small thumbnails; the
    /// original cover stands in until there is one.
    pub fn book_view(&self, book: &Value) -> Value {
        let mut view = book.clone();
        let cover = text(book, "cover");
        view["coverUrl"] = if cover.is_empty() {
            Value::Null
        } else {
            let thumb = self.dirs.thumb(cover);
            let (kind, name) = if thumb.exists() { ("thumb", file_name(&thumb)) } else { ("cover", cover.to_string()) };
            format!("{}/{kind}/{}", crate::fonts::ASSETS, crate::text::encode_uri(&name)).into()
        };
        view
    }

    // ---------- this PC's own settings (config.json) ----------

    pub fn config(&self) -> Value {
        read_config(&self.user_data)
    }

    pub fn write_config(&self, cfg: &Value) {
        if let Ok(s) = serde_json::to_string_pretty(cfg) {
            let _ = fs::write(self.user_data.join("config.json"), s);
        }
    }

    /// Starts the app again, a moment from now, so the window can say so first.
    pub fn restart_soon(self: &Arc<Self>, ms: u64) {
        let app = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio_sleep(ms).await;
            app.handle.request_restart();
        });
    }
}

pub fn read_config(user_data: &Path) -> Value {
    let cfg = fs::read(user_data.join("config.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    cfg.filter(Value::is_object).unwrap_or_else(|| json!({}))
}

pub async fn tokio_sleep(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(Duration::from_millis(ms))).await;
}

/// Today, as the reading stats name it: "2026-12-24"
pub fn day_key() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Now, in milliseconds, as JavaScript counts time.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
