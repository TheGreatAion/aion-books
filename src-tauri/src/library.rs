//! Adding books, and the housekeeping that runs once the window is up.
use crate::app::{now_ms, tokio_sleep, App};
use crate::authors::natural_author;
use crate::covers;
use crate::custom_fonts::hex;
use crate::dupes::dup_key;
use crate::epub_meta::{read_epub_meta, Meta};
use crate::formats::{details_from_filename, file_name, format_of, is_book};
use crate::store::{num, text};
use crate::titles;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Every book file at a path: the file itself, or all of them in a folder.
pub fn collect_books(path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(meta) = fs::metadata(path) else { return };
    if meta.is_dir() {
        let Ok(entries) = fs::read_dir(path) else { return };
        let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| !file_name(p).starts_with('.')).collect();
        entries.sort();
        for p in entries {
            collect_books(&p, out);
        }
    } else if is_book(path) {
        out.push(path.to_path_buf());
    }
}

/// Adds books to the library. `quiet` is for the watched folder: no progress
/// bar, and files already brought in from that exact path are skipped unread.
pub fn import(app: &App, paths: &[PathBuf], quiet: bool) -> Value {
    let _one_at_a_time = app.importing.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Vec::new();
    for p in paths {
        collect_books(p, &mut files);
    }
    let mut seen = HashSet::new();
    files.retain(|f| seen.insert(f.clone()));

    let (known, had) = {
        let store = app.store();
        let known: HashSet<String> = store.books().iter().map(|b| text(b, "sourcePath").to_string()).collect();
        // Books already here, to notice a new one that's a copy of one of them.
        let had: HashMap<String, Value> =
            store.books().iter().filter_map(|b| Some((dup_key(text(b, "title"), text(b, "author"))?, b["id"].clone()))).collect();
        (known, had)
    };
    let (mut added, mut ids, mut failed, mut dupes) = (0, Vec::new(), Vec::new(), Vec::new());
    let total = files.len();

    for (i, file) in files.iter().enumerate() {
        if quiet && known.contains(&*file.to_string_lossy()) {
            continue;
        }
        if !quiet {
            app.emit("import:progress", json!({ "done": i, "total": total, "name": file_name(file) }));
        }
        match import_one(app, file) {
            Ok((id, None)) => ids.push(id), // already in the library
            Ok((id, Some(key))) => {
                added += 1;
                if let Some(of) = key.and_then(|k| had.get(&k)).filter(|_| !quiet) {
                    dupes.push(json!({ "id": id, "of": of }));
                }
                ids.push(id);
            }
            Err(reason) => failed.push(json!({ "name": file_name(file), "reason": reason })),
        }
    }
    if added > 0 {
        app.save();
    }
    if !quiet {
        app.emit("import:progress", json!({ "done": total, "total": total, "finished": true }));
    }
    json!({ "added": added, "found": total, "ids": ids, "failed": failed, "dupes": dupes, "library": app.snapshot() })
}

/// Adds one file. Returns its id and, if it's new, what a copy of it would have in common.
#[allow(clippy::type_complexity)]
fn import_one(app: &App, file: &Path) -> Result<(String, Option<Option<String>>), String> {
    let buf = fs::read(file).map_err(|e| e.to_string())?;
    let id = hex(&Sha1::digest(&buf), 16);
    if app.store().book(&id).is_some() {
        return Ok((id, None));
    }
    // EPUB details are read here; other formats get a title from the file name
    // for now, and the reader fills in the rest (see Reader.fillMissingMeta).
    let format = format_of(file);
    let epub = format == "epub";
    let meta = if epub {
        read_epub_meta(&buf)?
    } else {
        let (title, author) = details_from_filename(file);
        Meta { title, author, ..Meta::default() }
    };
    fs::write(app.dirs.books.join(format!("{id}.{format}")), &buf).map_err(|e| e.to_string())?;

    let mut cover = Value::Null;
    let mut aspect = None;
    if let Some(c) = &meta.cover {
        let name = format!("{id}{}", c.ext);
        fs::write(app.dirs.covers.join(&name), &c.data).map_err(|e| e.to_string())?;
        aspect = covers::make_thumb(&app.dirs, &name);
        cover = name.into();
    }

    let mut book = json!({
        "id": id,
        "title": meta.title,
        "author": natural_author(&meta.author),
        "description": meta.description,
        "publisher": meta.publisher,
        "language": meta.language,
        "published": meta.published,
        "subjects": meta.subjects,
        "series": meta.series,
        "seriesIndex": meta.series_index.map(num),
        "seriesChecked": true,
        "format": format,
        "needsMeta": !epub,
        "cover": cover,
        "sourcePath": file.to_string_lossy(),
        "size": buf.len(),
        "addedAt": now_ms(),
        "lastOpenedAt": 0,
        "progress": 0,
        "location": null,
        "finished": false,
        "favorite": false,
        "shelves": [],
        "bookmarks": [],
        "highlights": [],
    });
    if let Some(a) = aspect {
        book["coverAspect"] = num(a);
    }
    // Take the clutter off the title (ISBNs, series numbers…); the original is kept.
    if let Some(title) = titles::tidy(&book) {
        titles::apply(&mut book, title);
    }
    let key = dup_key(text(&book, "title"), text(&book, "author"));
    app.store().books_mut().push(book);
    Ok((id, Some(key)))
}

/// Books given on the command line, or opened with AionBooks from Explorer.
pub fn queue_opened(app: &App, args: impl IntoIterator<Item = String>) {
    let books = args.into_iter().skip(1).map(PathBuf::from).filter(|p| is_book(p) && p.exists());
    app.pending_open.lock().unwrap().extend(books);
}

/// Adds them, and opens the last one.
pub fn open_queued(app: &App) {
    let paths = std::mem::take(&mut *app.pending_open.lock().unwrap());
    if paths.is_empty() {
        return;
    }
    let result = import(app, &paths, false);
    if let Some(id) = result["ids"].as_array().and_then(|ids| ids.last()) {
        app.emit("library:open-book", id.clone());
    }
}

/// Thumbnails for covers that don't have one yet, and the shape of covers from
/// before it was kept.
pub async fn backfill_thumbs(app: &App) {
    let covers: Vec<(String, String, bool)> = app
        .store()
        .books()
        .iter()
        .filter(|b| !text(b, "cover").is_empty())
        .map(|b| (text(b, "id").into(), text(b, "cover").into(), b["coverAspect"].is_number()))
        .collect();
    let mut made = false;
    for (id, cover, has_shape) in covers {
        let has_thumb = app.dirs.thumb(&cover).exists();
        if has_thumb && has_shape {
            continue;
        }
        let shape = if has_thumb { covers::aspect(&app.dirs, &cover) } else { covers::make_thumb(&app.dirs, &cover) };
        let Some(shape) = shape else { continue };
        if let Some(b) = app.store().book_mut(&id) {
            b["coverAspect"] = num(shape);
            made = true;
        }
        tokio_sleep(1).await; // keep the app responsive
    }
    if made {
        app.save();
        app.notify();
    }
}

/// Series details for books added before AionBooks knew about series.
pub fn backfill_series(app: &App) {
    let unchecked: Vec<Value> = app
        .store()
        .books()
        .iter()
        .filter(|b| b["seriesChecked"] != true && matches!(text(b, "format"), "" | "epub"))
        .cloned()
        .collect();
    for old in &unchecked {
        let meta = fs::read(app.dirs.book(old)).ok().and_then(|buf| read_epub_meta(&buf).ok());
        if let Some(b) = app.store().book_mut(text(old, "id")) {
            if let Some(meta) = meta {
                b["series"] = meta.series.into();
                b["seriesIndex"] = meta.series_index.map_or(Value::Null, num);
            }
            b["seriesChecked"] = true.into();
        }
    }
    if !unchecked.is_empty() {
        app.save();
        app.notify();
    }
}
