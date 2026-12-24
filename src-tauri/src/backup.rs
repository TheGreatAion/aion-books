//! Backing the library up to one file, restoring it, and moving it elsewhere.
use crate::app::{day_key, now_ms, App, DATA_DIRS};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod::{Deflated, Stored};

type Failure = Box<dyn std::error::Error>;

pub fn create(app: &App, file: &Path) -> Result<Value, Failure> {
    app.flush();
    let version = app.handle.package_info().version.to_string();
    write_backup(&app.dirs.root, file, &version)?;
    Ok(json!({ "books": app.store().books().len() }))
}

fn write_backup(root: &Path, file: &Path, version: &str) -> Result<(), Failure> {
    let mut zip = zip::ZipWriter::new(BufWriter::new(File::create(file)?));
    let packed = SimpleFileOptions::default().compression_method(Deflated);
    zip.start_file("library.json", packed)?;
    io::copy(&mut File::open(root.join("library.json"))?, &mut zip)?;
    zip.start_file("aion-backup.json", packed)?;
    write!(zip, "{}", json!({ "app": "AionBooks", "version": version, "createdAt": now_ms() }))?;
    for d in DATA_DIRS {
        let Ok(entries) = fs::read_dir(root.join(d)) else { continue };
        for entry in entries {
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.is_file() {
                // Books are compressed already.
                let how = SimpleFileOptions::default()
                    .compression_method(if *d == "books" { Stored } else { Deflated })
                    .large_file(meta.len() >= u32::MAX as u64);
                zip.start_file(format!("{d}/{}", entry.file_name().to_string_lossy()), how)?;
                io::copy(&mut File::open(entry.path())?, &mut zip)?;
            }
        }
    }
    zip.finish()?.flush()?;
    Ok(())
}

pub fn restore(app: &App, file: &Path) -> Result<Value, Failure> {
    // Unpack beside the library first: if anything's wrong with the backup, the library hasn't been touched.
    let unpacked = app.dirs.root.join(format!("_restoring-{}", now_ms()));
    if let Err(e) = unpack(file, &unpacked) {
        let _ = fs::remove_dir_all(&unpacked);
        return Err(e);
    }
    crate::watch::stop(app);
    app.files.close_all();
    app.flush();
    // From here on, nothing in memory may be written back over the restored files.
    app.frozen.store(true, Ordering::SeqCst);
    let aside = app.dirs.root.join(format!("_before-restore-{}-{}", day_key(), now_ms() % 100_000));
    let swapped = swap(&app.dirs.root, &unpacked, &aside);
    let _ = fs::remove_dir_all(&unpacked);
    if swapped.is_err() {
        app.frozen.store(false, Ordering::SeqCst);
    }
    swapped?;
    Ok(json!({ "ok": true }))
}

fn unpack(file: &Path, into: &Path) -> Result<(), Failure> {
    let not_ours = || -> Failure { "This isn’t an AionBooks backup".into() };
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(file)?)).map_err(|_| not_ours())?;
    if zip.index_for_name("library.json").is_none() || zip.index_for_name("aion-backup.json").is_none() {
        return Err(not_ours());
    }
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(rel) = wanted(entry.name()).filter(|_| !entry.is_dir()) else { continue };
        let out = into.join(rel);
        fs::create_dir_all(out.parent().unwrap_or(into))?;
        io::copy(&mut entry, &mut File::create(out)?)?;
    }
    if !crate::store::Store::readable(into) {
        return Err("The library in this backup can’t be read".into());
    }
    Ok(())
}

/// Where a file in a backup goes, if it's part of a library (and stays inside it).
fn wanted(name: &str) -> Option<PathBuf> {
    let rel = PathBuf::from(name.replace('\\', "/"));
    if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let top = rel.components().next()?.as_os_str().to_str()?.to_string();
    (name == "library.json" || DATA_DIRS.contains(&top.as_str())).then_some(rel)
}

/// Puts the restored files in place. The current library is kept aside rather
/// than deleted, and put back if something goes wrong.
fn swap(root: &Path, restored: &Path, aside: &Path) -> io::Result<()> {
    fs::create_dir_all(aside)?;
    let parts = || DATA_DIRS.iter().copied().chain(["library.json"]);
    let run = || -> io::Result<()> {
        for (from, to) in [(root, aside), (restored, root)] {
            for part in parts().filter(|p| from.join(p).exists()) {
                fs::rename(from.join(part), to.join(part))?;
            }
        }
        Ok(())
    };
    run().inspect_err(|_| {
        for part in parts().filter(|p| aside.join(p).exists()) {
            if root.join(part).exists() {
                let _ = fs::rename(root.join(part), restored.join(part));
            }
            let _ = fs::rename(aside.join(part), root.join(part));
        }
    })
}

/// Copies the library into another folder. The old copy stays where it is.
pub fn copy_library(root: &Path, to: &Path) -> io::Result<()> {
    for part in DATA_DIRS.iter().chain(&["library.json"]) {
        let from = root.join(part);
        if from.exists() {
            copy_all(&from, &to.join(part))?;
        }
    }
    Ok(())
}

fn copy_all(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() {
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy_all(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(title: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for d in DATA_DIRS {
            fs::create_dir(dir.path().join(d)).unwrap();
        }
        fs::write(dir.path().join("library.json"), json!({ "version": 5, "books": [{ "id": "a", "title": title }] }).to_string()).unwrap();
        fs::write(dir.path().join("books/a.epub"), title).unwrap();
        dir
    }
    fn title(root: &Path) -> String {
        crate::store::Store::open(root).books()[0]["title"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_backup_restores_the_library_and_keeps_the_current_one() {
        let (old, now) = (library("Old"), library("Now"));
        let out = tempfile::tempdir().unwrap();
        let file = out.path().join("b.aionbackup");
        write_backup(old.path(), &file, "1").unwrap();
        let (unpacked, aside) = (now.path().join("_new"), now.path().join("_aside"));
        unpack(&file, &unpacked).unwrap();
        swap(now.path(), &unpacked, &aside).unwrap();
        assert_eq!(title(now.path()), "Old");
        assert_eq!(fs::read_to_string(now.path().join("books/a.epub")).unwrap(), "Old");
        assert_eq!(title(&aside), "Now");
        assert_eq!(fs::read_to_string(aside.join("books/a.epub")).unwrap(), "Now");
    }

    #[test]
    fn other_files_are_refused() {
        let out = tempfile::tempdir().unwrap();
        let file = out.path().join("notes.zip");
        fs::write(&file, "not a zip").unwrap();
        assert!(unpack(&file, &out.path().join("x")).unwrap_err().to_string().contains("isn’t an AionBooks backup"));
        assert!(wanted("../library.json").is_none());
        assert!(wanted("books/../../x").is_none());
        assert!(wanted("C:/x").is_none());
        assert!(wanted("other/x").is_none());
        assert_eq!(wanted("books/a.epub"), Some(PathBuf::from("books/a.epub")));
    }

    #[test]
    fn moving_copies_everything() {
        let from = library("Moved");
        let to = tempfile::tempdir().unwrap();
        copy_library(from.path(), to.path()).unwrap();
        assert_eq!(title(to.path()), "Moved");
        assert!(from.path().join("books/a.epub").exists());
        assert!(to.path().join("books/a.epub").exists());
    }
}
