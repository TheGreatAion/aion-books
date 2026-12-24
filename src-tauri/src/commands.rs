//! What the window can ask for. src/bridge.js gives these the names the
//! interface uses (window.aion.updateBook and so on).
use crate::app::{day_key, now_ms, App};
use crate::authors::natural_author;
use crate::store::{add_to, default_settings, num, number, remove, text, READING_KEYS};
use crate::{backup, covers, custom_fonts, fonts, library, lookup, page_picture, theme, titles, updates, watch, window};
use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{absolute, Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::ipc::Response;
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

type Shared<'a> = State<'a, App>;
type Answer = Result<Value, String>;

// ---------- file dialogs ----------

enum Pick<'a> {
    File,
    Files,
    Folder,
    Save(&'a str),
}

/// Shows a file dialog over the window. None if it's cancelled.
fn pick(app: &App, win: &WebviewWindow, title: &str, what: Pick, filters: &[(&str, &[&str])]) -> Option<Vec<PathBuf>> {
    #[cfg(feature = "test-hooks")]
    if let Some(answer) = app.test_answer.lock().unwrap().clone() {
        return Some(answer);
    }
    let mut dialog = app.handle.dialog().file().set_parent(win).set_title(title);
    for (name, extensions) in filters {
        dialog = dialog.add_filter(*name, extensions);
    }
    let chosen = match what {
        Pick::File => dialog.blocking_pick_file().map(|f| vec![f]),
        Pick::Files => dialog.blocking_pick_files(),
        Pick::Folder => dialog.blocking_pick_folder().map(|f| vec![f]),
        Pick::Save(name) => {
            if let Some(documents) = dirs::document_dir() {
                dialog = dialog.set_directory(documents);
            }
            dialog.set_file_name(name).blocking_save_file().map(|f| vec![f])
        }
    };
    Some(chosen?.into_iter().filter_map(|f| f.into_path().ok()).collect::<Vec<_>>()).filter(|paths| !paths.is_empty())
}

fn pick_one(app: &App, win: &WebviewWindow, title: &str, what: Pick, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    pick(app, win, title, what, filters)?.into_iter().next()
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| fs::canonicalize(p).or_else(|_| absolute(p)).unwrap_or_else(|_| p.to_path_buf());
    plain(a) == plain(b)
}

/// Shows a file in Explorer.
fn reveal(path: &Path) {
    if cfg!(feature = "test-hooks") {
        return;
    }
    let _ = tauri_plugin_opener::reveal_item_in_dir(path);
}

// ---------- the library ----------

#[tauri::command(async)]
pub fn library_get(app: Shared) -> Value {
    app.snapshot()
}

#[tauri::command(async)]
pub fn library_import_dialog(app: Shared, window: WebviewWindow) -> Value {
    let filters: &[(&str, &[&str])] = &[
        ("Books", crate::formats::BOOK_EXTENSIONS),
        ("EPUB", &["epub"]),
        ("Kindle (MOBI, AZW3)", &["mobi", "azw", "azw3", "prc"]),
        ("PDF", &["pdf"]),
        ("Comics (CBZ)", &["cbz"]),
        ("FictionBook (FB2)", &["fb2", "fbz"]),
    ];
    pick(&app, &window, "Add books to your library", Pick::Files, filters).map_or(Value::Null, |paths| library::import(&app, &paths, false))
}

#[tauri::command(async)]
pub fn library_import_folder_dialog(app: Shared, window: WebviewWindow) -> Value {
    pick(&app, &window, "Add a folder of books", Pick::Folder, &[]).map_or(Value::Null, |paths| library::import(&app, &paths, false))
}

/// Files dropped on the window (see drops.rs).
#[tauri::command(async)]
pub fn library_import_drop(app: Shared, id: u64) -> Value {
    library::import(&app, &app.drops.take(id), false)
}

/// A new order for one shelf.
#[tauri::command(async)]
pub fn library_set_order(app: Shared, key: String, ids: Vec<String>) -> Value {
    let mut store = app.store();
    let known: HashSet<&str> = store.books().iter().map(|b| text(b, "id")).collect();
    let ids: Vec<&String> = ids.iter().filter(|id| known.contains(id.as_str())).collect();
    let ids = json!(ids);
    store.data["orders"][&key] = ids;
    app.save();
    store.data["orders"].clone()
}

#[tauri::command]
pub fn app_ready(app: Shared) {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || library::open_queued(&app));
}

// ---------- books ----------

const EDITABLE: &[&str] = &[
    "title", "author", "progress", "location", "finished", "favorite", "shelves", "bookmarks", "highlights", "lastOpenedAt", "chapter",
    "rating", "series", "seriesIndex", "setAside", "msLeft", "readerPrefs",
];

#[tauri::command(async)]
pub fn book_update(app: Shared, id: String, patch: Map<String, Value>) -> Value {
    let mut store = app.store();
    let Some(book) = store.book_mut(&id) else { return Value::Null };
    update_book(book, patch);
    app.save();
    app.book_view(book)
}

fn update_book(book: &mut Value, mut patch: Map<String, Value>) {
    let truthy = |v: Option<&Value>| v.is_some_and(|v| !matches!(v, Value::Null | Value::Bool(false)) && *v != 0 && *v != "");
    // A series you set yourself is yours (shown even with one book in it).
    if patch.contains_key("series") || patch.contains_key("seriesIndex") {
        if let Some(v) = patch.get_mut("series") {
            *v = v.as_str().unwrap_or("").trim().into();
        }
        if let Some(v) = patch.get_mut("seriesIndex") {
            *v = number(v).filter(|n| *n != 0.0).map_or(Value::Null, num);
        }
        book["seriesSource"] = "you".into();
    }
    // An author written as people write it ("Brandon Sanderson").
    if let Some(Value::String(author)) = patch.get_mut("author") {
        *author = natural_author(author);
    }
    // A title you change yourself is never tidied again.
    if patch.get("title").is_some_and(|t| t.is_string() && *t != book["title"]) {
        book["titleEdited"] = true.into();
    }
    if patch.contains_key("finished") {
        if !truthy(patch.get("finished")) {
            book["finishedAt"] = Value::Null;
        } else if book["finished"] != true {
            book["finishedAt"] = now_ms().into();
        }
    }
    if truthy(patch.get("lastOpenedAt")) {
        // The first time a book is opened is when you began it (for the reading timeline).
        if !truthy(book.get("startedAt")) {
            book["startedAt"] = patch["lastOpenedAt"].clone();
        }
        // A book set aside from Continue reading comes back when you open it again.
        remove(book, "setAside");
    }
    for (k, v) in patch {
        if EDITABLE.contains(&k.as_str()) {
            book[k] = v;
        }
    }
}

#[tauri::command(async)]
pub fn book_remove(app: Shared, id: String) -> Value {
    let mut store = app.store();
    let Some(book) = store.book(&id).cloned() else { return app.snapshot_of(&store) };
    let file = app.dirs.book(&book);
    app.files.close(&file); // Windows won't delete a file that's open
    store.books_mut().retain(|b| b["id"] != *id);
    for order in store.data["orders"].as_object_mut().into_iter().flat_map(|o| o.values_mut()).filter_map(Value::as_array_mut) {
        order.retain(|x| *x != *id);
    }
    let _ = fs::remove_file(file);
    let _ = fs::remove_file(app.dirs.locations.join(format!("{id}.json")));
    let cover = text(&book, "cover");
    if !cover.is_empty() {
        let _ = fs::remove_file(app.dirs.covers.join(cover));
        let _ = fs::remove_file(app.dirs.thumb(cover));
    }
    app.save();
    app.snapshot_of(&store)
}

fn book_file(app: &App, id: &str) -> Option<PathBuf> {
    app.store().book(id).map(|b| app.dirs.book(b))
}

#[tauri::command(async)]
pub fn book_size(app: Shared, id: String) -> Result<u64, String> {
    book_file(&app, &id).map_or(Ok(0), |f| app.files.size(&f).map_err(|e| e.to_string()))
}

/// Part of a book's file, as the reader asks for it (see book_files.rs).
#[tauri::command(async)]
pub fn book_read(app: Shared, id: String, start: u64, end: Option<u64>) -> Result<Response, String> {
    let file = book_file(&app, &id).ok_or("That book isn’t in the library")?;
    app.files.read(&file, start, end).map(Response::new).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn book_show_source(app: Shared, id: String) {
    let Some(book) = app.store().book(&id).cloned() else { return };
    let source = PathBuf::from(text(&book, "sourcePath"));
    reveal(&if source.exists() { source } else { app.dirs.book(&book) });
}

/// Details the reader worked out for a book that isn't an EPUB (see
/// Reader.fillMissingMeta). The cover is { type, data } with the data in base64.
#[tauri::command(async)]
pub fn book_set_meta(app: Shared, id: String, meta: Value, cover: Option<Value>) -> Value {
    let view = {
        let mut store = app.store();
        let Some(book) = store.book_mut(&id) else { return Value::Null };
        let field = |k: &str| Some(text(&meta, k).trim().to_string()).filter(|t| !t.is_empty());
        if let Some(author) = field("author") {
            book["author"] = natural_author(&author).into();
        }
        for k in ["title", "description", "publisher", "language", "published"] {
            if let Some(v) = field(k) {
                book[k] = v.into();
            }
        }
        if let Some(subjects) = meta["subjects"].as_array() {
            book["subjects"] = subjects.iter().filter(|s| s.is_string()).take(12).cloned().collect();
        }
        if let Some(series) = field("series") {
            book["series"] = series.into();
            book["seriesIndex"] = number(&meta["seriesIndex"]).filter(|n| *n != 0.0).map_or(Value::Null, num);
        }
        if let Some(title) = titles::tidy(book) {
            titles::apply(book, title);
        }
        let picture = cover.as_ref().and_then(|c| BASE64_STANDARD.decode(text(c, "data")).ok()).filter(|d| !d.is_empty());
        if let (Some(data), true) = (picture, text(book, "cover").is_empty()) {
            let ext = match cover.as_ref().map_or("", |c| text(c, "type")) {
                "image/png" => ".png",
                "image/webp" => ".webp",
                "image/gif" => ".gif",
                "image/svg+xml" => ".svg",
                _ => ".jpg",
            };
            let name = format!("{id}{ext}");
            if fs::write(app.dirs.covers.join(&name), data).is_ok() {
                set_cover(&app, book, name);
            }
        }
        book["needsMeta"] = false.into();
        app.book_view(book)
    };
    app.save();
    app.notify();
    view
}

fn set_cover(app: &App, book: &mut Value, name: String) {
    match covers::make_thumb(&app.dirs, &name) {
        Some(shape) => book["coverAspect"] = num(shape),
        None => remove(book, "coverAspect"),
    }
    book["cover"] = name.into();
}

#[tauri::command(async)]
pub fn book_set_cover(app: Shared, window: WebviewWindow, id: String) -> Answer {
    let Some(title) = app.store().book(&id).map(|b| text(b, "title").to_string()) else { return Ok(Value::Null) };
    let filters: &[(&str, &[&str])] = &[("Images", &["jpg", "jpeg", "png", "webp", "gif"])];
    let Some(src) = pick_one(&app, &window, &format!("Choose a cover for “{title}”"), Pick::File, filters) else { return Ok(Value::Null) };
    let name = format!("{id}-{:x}{}", now_ms(), crate::formats::dot_ext(&src));
    fs::copy(&src, app.dirs.covers.join(&name)).map_err(|e| e.to_string())?;
    let mut store = app.store();
    if let Some(book) = store.book_mut(&id) {
        let old = text(book, "cover").to_string();
        if !old.is_empty() {
            let _ = fs::remove_file(app.dirs.covers.join(&old));
            let _ = fs::remove_file(app.dirs.thumb(&old));
        }
        set_cover(&app, book, name);
    }
    app.save();
    Ok(app.snapshot_of(&store))
}

// ---------- titles and series ----------

#[tauri::command(async)]
pub fn titles_plan(app: Shared) -> Vec<Value> {
    titles::plan(app.store().books())
}

#[tauri::command(async)]
pub fn titles_apply(app: Shared, ids: Vec<String>) -> Value {
    let mut store = app.store();
    for id in &ids {
        if let Some(book) = store.book_mut(id) {
            if let Some(title) = titles::tidy(book) {
                titles::apply(book, title);
            }
        }
    }
    app.save();
    app.snapshot_of(&store)
}

#[tauri::command(async)]
pub fn book_restore_title(app: Shared, id: String) -> Value {
    let mut store = app.store();
    if let Some(book) = store.book_mut(&id).filter(|b| !text(b, "originalTitle").is_empty()) {
        book["title"] = book["originalTitle"].clone();
        remove(book, "originalTitle");
        book["titleEdited"] = true.into(); // keep it as it was from now on
        app.save();
    }
    app.snapshot_of(&store)
}

/// Renames a series, or takes its books out of it: every book in it at once.
#[tauri::command(async)]
pub fn series_rename(app: Shared, ids: Vec<String>, name: String) -> Value {
    let name = name.trim();
    let mut store = app.store();
    for id in &ids {
        let Some(b) = store.book_mut(id) else { continue };
        b["series"] = name.into();
        if name.is_empty() {
            b["seriesIndex"] = Value::Null;
        }
        b["seriesSource"] = "you".into();
    }
    app.save();
    app.snapshot_of(&store)
}

/// A new order for a series' books: numbered 1, 2, 3… in that order.
#[tauri::command(async)]
pub fn series_order(app: Shared, ids: Vec<String>) -> Value {
    let mut store = app.store();
    for (i, id) in ids.iter().enumerate() {
        let Some(b) = store.book_mut(id) else { continue };
        b["seriesIndex"] = (i + 1).into();
        b["seriesSource"] = "you".into();
    }
    app.save();
    app.snapshot_of(&store)
}

// ---------- shelves ----------

#[tauri::command(async)]
pub fn shelf_create(app: Shared, name: String) -> Value {
    let mut store = app.store();
    let name = crate::text::clip(name.trim(), 60);
    let id = custom_fonts::hex(&<sha1::Sha1 as sha1::Digest>::digest(format!("{name}{}", now_ms())), 8);
    let shelf = json!({ "id": id, "name": if name.is_empty() { "New shelf" } else { &name } });
    if let Some(shelves) = store.data["shelves"].as_array_mut() {
        shelves.push(shelf);
    }
    app.save();
    app.snapshot_of(&store)
}

#[tauri::command(async)]
pub fn shelf_rename(app: Shared, id: String, name: String) -> Value {
    let mut store = app.store();
    let shelf = store.data["shelves"].as_array_mut().into_iter().flatten().find(|s| s["id"] == *id);
    if let Some(shelf) = shelf.filter(|_| !name.trim().is_empty()) {
        shelf["name"] = crate::text::clip(name.trim(), 60).into();
    }
    app.save();
    app.snapshot_of(&store)
}

#[tauri::command(async)]
pub fn shelf_delete(app: Shared, id: String) -> Value {
    let mut store = app.store();
    if let Some(shelves) = store.data["shelves"].as_array_mut() {
        shelves.retain(|s| s["id"] != *id);
    }
    remove(&mut store.data["orders"], &format!("shelf:{id}"));
    for b in store.books_mut() {
        if let Some(on) = b["shelves"].as_array_mut() {
            on.retain(|s| *s != *id);
        }
    }
    app.save();
    app.snapshot_of(&store)
}

// ---------- settings ----------

#[tauri::command(async)]
pub fn settings_set(app: Shared, mut patch: Map<String, Value>) -> Value {
    let recheck = patch.get("followSystem") == Some(&json!(true))
        || patch.get("duskEvening") == Some(&json!(true))
        || patch.contains_key("duskFrom")
        || patch.contains_key("duskTo");
    {
        let mut store = app.store();
        let s = &mut store.data["settings"];
        let theme = patch.get("theme").and_then(Value::as_str).map(str::to_string);
        if let Some(theme) = &theme {
            // Choosing a paper by hand: one that goes against Windows' current
            // mode, or the evening hours, stops following it.
            let dusk = theme == "dusk";
            if s["followSystem"] == true && !patch.contains_key("followSystem") && dusk != app.system_dark.load(Ordering::SeqCst) {
                patch.insert("followSystem".into(), false.into());
            }
            if s["duskEvening"] == true && !patch.contains_key("duskEvening") && dusk != theme::evening_now(s) {
                patch.insert("duskEvening".into(), false.into());
            }
        }
        // One or the other: following Windows, or the evening hours.
        if patch.get("followSystem") == Some(&json!(true)) {
            patch.insert("duskEvening".into(), false.into());
        } else if patch.get("duskEvening") == Some(&json!(true)) {
            patch.insert("followSystem".into(), false.into());
        }
        let known = default_settings();
        for (k, v) in patch.into_iter().filter(|(k, _)| known.contains_key(k)) {
            s[k] = v;
        }
        // A light one becomes the paper for light mode.
        if let Some(theme) = theme.filter(|t| t != "dusk") {
            s["lightTheme"] = theme.into();
        }
    }
    app.save();
    if recheck {
        theme::check(&app); // may change the paper, so the answer is read afterward
    }
    let settings = app.store().data["settings"].clone();
    settings
}

#[tauri::command(async)]
pub fn settings_reset(app: Shared, scope: String) -> Value {
    let mut store = app.store();
    for (k, v) in default_settings() {
        if scope != "reading" || READING_KEYS.contains(&k.as_str()) {
            store.data["settings"][k] = v;
        }
    }
    app.save();
    store.data["settings"].clone()
}

// ---------- reading stats ----------

#[tauri::command(async)]
pub fn stats_log(app: Shared, id: String, ms: Option<f64>, pages: Option<f64>, locs: Option<f64>) {
    let within = |n: Option<f64>, most: f64| n.unwrap_or(0.0).clamp(0.0, most);
    let (ms, pages, locs) = (within(ms, 600_000.0), within(pages, 500.0), within(locs, 200.0));
    if ms == 0.0 && pages == 0.0 {
        return;
    }
    let mut store = app.store();
    let stats = &mut store.data["stats"];
    let day = &mut stats["days"][day_key()];
    if !day.is_object() {
        *day = json!({ "ms": 0, "pages": 0 });
    }
    add_to(day, "ms", ms);
    add_to(day, "pages", pages);
    // Reading speed, in time per "location" (~1,200 characters of text).
    if locs > 0.0 && ms > 0.0 {
        if !stats["speed"].is_object() {
            stats["speed"] = json!({ "ms": 0, "locs": 0 });
        }
        add_to(&mut stats["speed"], "ms", ms);
        add_to(&mut stats["speed"], "locs", locs);
    }
    if let Some(book) = store.book_mut(&id) {
        add_to(book, "readingMs", ms);
        add_to(book, "pagesRead", pages);
    }
    app.save();
}

#[tauri::command(async)]
pub fn stats_get(app: Shared) -> Value {
    let store = app.store();
    let stats = &store.data["stats"];
    json!({ "days": stats["days"], "speed": stats["speed"], "today": day_key() })
}

// ---------- fonts ----------

#[tauri::command(async)]
pub fn fonts_css() -> String {
    fonts::bundled_css()
}

#[tauri::command(async)]
pub fn fonts_custom_css(app: Shared) -> Value {
    custom_fonts::css(&app.store(), &app.dirs)
}

#[tauri::command(async)]
pub fn fonts_add_dialog(app: Shared, window: WebviewWindow) -> Value {
    let filters: &[(&str, &[&str])] = &[("Fonts", &["ttf", "otf", "woff", "woff2"])];
    let Some(files) = pick(&app, &window, "Add a font", Pick::Files, filters) else { return Value::Null };
    let mut result = custom_fonts::add(&app, &files);
    app.save();
    result["library"] = app.snapshot();
    result
}

#[tauri::command(async)]
pub fn fonts_remove(app: Shared, family: String) -> Value {
    let mut store = app.store();
    for f in store.fonts().iter().filter(|f| f["family"] == *family) {
        let _ = fs::remove_file(app.dirs.fonts.join(text(f, "file")));
    }
    if let Some(fonts) = store.data["fonts"].as_array_mut() {
        fonts.retain(|f| f["family"] != *family);
    }
    if store.setting("fontFamily") == &*family {
        store.data["settings"]["fontFamily"] = default_settings()["fontFamily"].clone();
    }
    app.save();
    app.snapshot_of(&store)
}

// ---------- the watched folder ----------

#[tauri::command(async)]
pub fn watch_choose(app: Shared, window: WebviewWindow) -> Value {
    let Some(folder) = pick_one(&app, &window, "Choose a folder to watch for new books", Pick::Folder, &[]) else { return Value::Null };
    app.store().data["settings"]["watchFolder"] = folder.to_string_lossy().into();
    app.save();
    watch::start(&app);
    app.store().data["settings"].clone()
}

#[tauri::command(async)]
pub fn watch_clear(app: Shared) -> Value {
    watch::stop(&app);
    let mut store = app.store();
    store.data["settings"]["watchFolder"] = "".into();
    app.save();
    store.data["settings"].clone()
}

// ---------- backup, restore, and where the library lives ----------

#[tauri::command(async)]
pub fn backup_create(app: Shared, window: WebviewWindow) -> Answer {
    let name = format!("AionBooks backup {}.aionbackup", day_key());
    let filters: &[(&str, &[&str])] = &[("AionBooks backup", &["aionbackup"])];
    let Some(file) = pick_one(&app, &window, "Back up your library", Pick::Save(&name), filters) else { return Ok(Value::Null) };
    let done = backup::create(&app, &file).map_err(|e| e.to_string())?;
    reveal(&file);
    Ok(done)
}

#[tauri::command(async)]
pub fn backup_restore(app: Shared, window: WebviewWindow) -> Value {
    let filters: &[(&str, &[&str])] = &[("AionBooks backup", &["aionbackup", "zip"])];
    let Some(file) = pick_one(&app, &window, "Restore a backup", Pick::File, filters) else { return Value::Null };
    match backup::restore(&app, &file) {
        Ok(done) => {
            app.restart_soon(600);
            done
        }
        Err(e) => json!({ "error": e.to_string() }),
    }
}

#[tauri::command(async)]
pub fn location_pick(app: Shared, window: WebviewWindow) -> Value {
    let Some(folder) = pick_one(&app, &window, "Choose where your library lives", Pick::Folder, &[]) else { return Value::Null };
    if same_folder(&folder, &app.dirs.root) {
        return json!({ "same": true });
    }
    json!({ "folder": folder, "hasLibrary": folder.join("library.json").exists() })
}

#[tauri::command(async)]
pub fn location_set(app: Shared, folder: PathBuf, mode: String) -> Value {
    if !folder.exists() {
        return json!({ "error": "That folder no longer exists" });
    }
    app.flush();
    app.files.close_all();
    if mode == "move" {
        if let Err(e) = backup::copy_library(&app.dirs.root, &folder) {
            return json!({ "error": format!("Couldn’t copy the library: {e}") });
        }
    }
    let default = same_folder(&folder, &app.user_data);
    use_library_in(&app, (!default).then_some(folder));
    json!({ "ok": true })
}

#[tauri::command(async)]
pub fn location_reset(app: Shared) -> Value {
    use_library_in(&app, None);
    json!({ "ok": true })
}

fn use_library_in(app: &App, folder: Option<PathBuf>) {
    let mut cfg = app.config();
    match folder {
        Some(f) => cfg["dataDir"] = f.to_string_lossy().into(),
        None => remove(&mut cfg, "dataDir"),
    }
    app.write_config(&cfg);
    app.restart_soon(500);
}

// ---------- looking things up ----------

#[tauri::command]
pub async fn lookup_define(word: String) -> Value {
    lookup::define(&word).await
}

#[tauri::command]
pub async fn lookup_character(name: String, context: Value) -> Value {
    lookup::character(&name, text(&context, "series"), text(&context, "title")).await
}

#[tauri::command(async)]
pub fn lookup_open_wikipedia(url: String) {
    if lookup::is_wikipedia_url(&url) {
        window::open_link(&url);
    }
}

#[tauri::command(async)]
pub fn lookup_web(word: String) {
    let w = crate::text::clip(word.trim(), 80);
    if !w.is_empty() {
        window::open_link(&format!("https://en.wiktionary.org/wiki/{}", crate::text::encode_uri(&w)));
    }
}

// ---------- updates ----------

#[tauri::command(async)]
pub fn update_get(app: Shared) -> Value {
    updates::status(&app)
}

#[tauri::command]
pub async fn update_check(app: Shared<'_>) -> Result<Value, ()> {
    Ok(updates::check(&app).await)
}

#[tauri::command(async)]
pub fn update_install(app: Shared) {
    updates::install_now(&app);
}

// ---------- the app and its window ----------

#[tauri::command(async)]
pub fn app_info(app: Shared) -> Value {
    json!({
        "version": app.handle.package_info().version.to_string(),
        "dataDir": app.dirs.root,
        "customLocation": !text(&app.config(), "dataDir").is_empty(),
    })
}

#[tauri::command(async)]
pub fn app_open_data(app: Shared) {
    let _ = tauri_plugin_opener::open_path(&app.dirs.root, None::<&str>);
}

#[tauri::command(async)]
pub fn reader_snapshot(window: WebviewWindow, x: f64, y: f64, width: f64, height: f64) -> Response {
    let picture = if width < 1.0 || height < 1.0 { None } else { page_picture::take(&window, x, y, width, height) };
    Response::new(picture.unwrap_or_default())
}

#[tauri::command(async)]
pub fn window_fullscreen(window: WebviewWindow) -> bool {
    let on = !window.is_fullscreen().unwrap_or(false);
    let _ = window.set_fullscreen(on);
    on
}

/// The window buttons, which the page draws itself.
#[tauri::command(async)]
pub fn window_button(window: WebviewWindow, button: String) {
    let _ = match button.as_str() {
        "minimize" => window.minimize(),
        "maximize" if window.is_maximized().unwrap_or(false) => window.unmaximize(),
        "maximize" => window.maximize(),
        "close" => window.close(),
        _ => Ok(()),
    };
}

// ---------- exporting notes ----------

#[tauri::command(async)]
pub fn notes_export(app: Shared, window: WebviewWindow) -> Answer {
    let marked = |b: &&Value| ["highlights", "bookmarks"].iter().any(|k| b[*k].as_array().is_some_and(|l| !l.is_empty()));
    let books: Vec<Value> = app.store().books().iter().filter(marked).cloned().collect();
    if books.is_empty() {
        return Ok(json!({ "written": false, "empty": true }));
    }
    let filters: &[(&str, &[&str])] = &[("Markdown", &["md"])];
    let to = pick_one(&app, &window, "Export highlights & notes", Pick::Save("AionBooks highlights & notes.md"), filters);
    let Some(file) = to else { return Ok(json!({ "written": false })) };
    fs::write(&file, notes_markdown(&books)).map_err(|e| e.to_string())?;
    reveal(&file);
    Ok(json!({ "written": true, "count": books.len() }))
}

fn notes_markdown(books: &[Value]) -> String {
    let mut out = vec!["# Highlights & notes".into(), String::new(), format!("_Exported from AionBooks on {}_", chrono::Local::now().format("%B %-d, %Y")), String::new()];
    for b in books {
        out.extend([format!("## {}", text(b, "title")), format!("*{}*", text(b, "author")), String::new()]);
        for h in b["highlights"].as_array().into_iter().flatten() {
            out.push(format!("> {}", crate::text::re!(r"\n+").replace_all(text(h, "text"), " ")));
            if !text(h, "note").is_empty() {
                out.extend([String::new(), text(h, "note").into()]);
            }
            if !text(h, "chapter").is_empty() {
                out.extend([String::new(), format!("*{}*", text(h, "chapter"))]);
            }
            out.push(String::new());
        }
        let bookmarks = b["bookmarks"].as_array().map_or(&[][..], Vec::as_slice);
        if !bookmarks.is_empty() {
            out.extend(["**Bookmarks**".into(), String::new()]);
            for m in bookmarks {
                let chapter = Some(text(m, "chapter")).filter(|c| !c.is_empty()).unwrap_or("Bookmark");
                out.push(format!("- {chapter} ({}%)", (number(&m["progress"]).unwrap_or(0.0) * 100.0).round()));
            }
            out.push(String::new());
        }
    }
    out.join("\n")
}

// ---------- for the app tests only ----------

/// What the next file dialogs answer, instead of being shown.
#[cfg(feature = "test-hooks")]
#[tauri::command(async)]
pub fn test_answer(app: Shared, paths: Option<Vec<PathBuf>>) {
    *app.test_answer.lock().unwrap() = paths;
}

/// Moves or sizes the window (in screen-independent pixels), and says where it is.
#[cfg(feature = "test-hooks")]
#[tauri::command(async)]
pub fn test_window(window: WebviewWindow, x: Option<f64>, y: Option<f64>, width: Option<f64>, height: Option<f64>) -> Value {
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    }
    if let (Some(x), Some(y)) = (x, y) {
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
    }
    if let (Some(w), Some(h)) = (width, height) {
        let _ = window.set_size(tauri::LogicalSize::new(w, h));
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let dip = |n: f64| (n / scale).round() as i64;
    let (p, s) = (window.outer_position().unwrap_or_default(), window.inner_size().unwrap_or_default());
    json!({ "x": dip(p.x as f64), "y": dip(p.y as f64), "width": dip(s.width as f64), "height": dip(s.height as f64) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patched(mut book: Value, patch: Value) -> Value {
        let Value::Object(patch) = patch else { panic!() };
        update_book(&mut book, patch);
        book
    }

    #[test]
    fn a_book_remembers_what_you_changed_yourself() {
        let b = patched(json!({ "title": "A", "author": "" }), json!({ "title": "B", "author": "Vale, Eleanor", "series": " Orchard ", "seriesIndex": "2", "id": "no" }));
        assert_eq!(b, json!({ "title": "B", "author": "Eleanor Vale", "seriesSource": "you", "titleEdited": true, "series": "Orchard", "seriesIndex": 2 }));
        assert_eq!(patched(json!({ "seriesIndex": 3 }), json!({ "seriesIndex": "" }))["seriesIndex"], Value::Null);
        assert_eq!(patched(json!({ "title": "A" }), json!({ "title": "A" })), json!({ "title": "A" }));
    }

    #[test]
    fn opening_and_finishing_a_book_are_dated() {
        let b = patched(json!({ "setAside": true }), json!({ "lastOpenedAt": 5 }));
        assert_eq!(b, json!({ "startedAt": 5, "lastOpenedAt": 5 }));
        assert_eq!(patched(b, json!({ "lastOpenedAt": 9 }))["startedAt"], 5);
        let done = patched(json!({}), json!({ "finished": true }));
        assert!(done["finishedAt"].is_number());
        assert_eq!(patched(done, json!({ "finished": false }))["finishedAt"], Value::Null);
    }

    #[test]
    fn notes_are_written_out_as_markdown() {
        let md = notes_markdown(&[json!({
            "title": "Pears", "author": "M. Ashdown",
            "highlights": [{ "text": "Two\n\nlines", "note": "Mine", "chapter": "One" }],
            "bookmarks": [{ "progress": 0.256 }],
        })]);
        assert!(md.ends_with("## Pears\n*M. Ashdown*\n\n> Two lines\n\nMine\n\n*One*\n\n**Bookmarks**\n\n- Bookmark (26%)\n"), "{md}");
    }
}
