//! Automatic updates from GitHub releases.
//!
//! Each release carries latest.yml, which names its installer and that file's
//! SHA-512. The same file updates the earlier, Electron versions of AionBooks.
//! Only the installed app can update itself; a copy run from a folder can't.
use crate::app::{now_ms, App};
use crate::text::re;
use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const FEED: &str = "https://github.com/TheGreatAion/aion-books/releases/latest/download";

#[derive(Default)]
pub struct Updates {
    status: Mutex<Option<Value>>,
    ready: Mutex<Option<PathBuf>>,
    busy: AtomicBool,
}

#[derive(Debug, PartialEq)]
struct Release {
    version: String,
    file: String,
    sha512: String,
}

/// The few lines of latest.yml that matter.
fn parse_feed(yml: &str) -> Option<Release> {
    let field = |pattern: &regex::Regex| pattern.captures(yml).map(|m| m[1].trim_matches(['\'', '"']).to_string());
    Some(Release {
        version: field(re!(r"(?m)^version:\s*(\S+)\s*$"))?,
        // Only ever a file of that release, never an address somewhere else.
        file: field(re!(r"(?m)^path:\s*(\S.*?)\s*$")).filter(|f| re!(r"^[A-Za-z0-9._ -]+\.exe$").is_match(f))?,
        sha512: field(re!(r"(?m)^sha512:\s*(\S+)\s*$"))?,
    })
}

fn newer(version: &str, than: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.split(['-', '+']).next().unwrap_or("").split('.').map(|n| n.parse().unwrap_or(0)).collect() };
    parts(version) > parts(than)
}

fn can_update() -> bool {
    !cfg!(debug_assertions) && std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").exists())
}

pub fn status(app: &App) -> Value {
    app.updates.status.lock().unwrap().clone().unwrap_or_else(|| json!({ "state": "idle" }))
}

fn set_status(app: &App, mut s: Value) -> Value {
    s["at"] = now_ms().into();
    *app.updates.status.lock().unwrap() = Some(s.clone());
    app.emit("update:status", s.clone());
    s
}

/// On start-up: looks for a new version, unless that's turned off.
pub async fn start(app: &App) {
    if !can_update() {
        set_status(app, json!({ "state": "unsupported" }));
        return;
    }
    let wanted = app.store().setting("autoUpdate") != false;
    if wanted {
        crate::app::tokio_sleep(5000).await;
        check(app).await;
    }
}

/// Looks for a new version, and downloads it if there is one.
pub async fn check(app: &App) -> Value {
    let updates = &app.updates;
    if !can_update() || updates.ready.lock().unwrap().is_some() || updates.busy.swap(true, Ordering::SeqCst) {
        return status(app);
    }
    set_status(app, json!({ "state": "checking" }));
    let result = fetch(app).await;
    updates.busy.store(false, Ordering::SeqCst);
    let s = match result {
        Ok(Some((version, installer))) => {
            *updates.ready.lock().unwrap() = Some(installer);
            json!({ "state": "ready", "version": version })
        }
        Ok(None) => json!({ "state": "current" }),
        Err(message) => json!({ "state": "error", "message": crate::text::clip(message.lines().next().unwrap_or(""), 160) }),
    };
    set_status(app, s)
}

async fn fetch(app: &App) -> Result<Option<(String, PathBuf)>, String> {
    let get = |file: &str, seconds: u64| crate::lookup::client().get(format!("{FEED}/{}", crate::text::encode_uri(file))).timeout(Duration::from_secs(seconds));
    let problem = |e: reqwest::Error| e.without_url().to_string();

    let feed = get("latest.yml", 30).send().await.and_then(|r| r.error_for_status()).map_err(problem)?;
    let release = parse_feed(&feed.text().await.map_err(problem)?).ok_or("The update couldn’t be read")?;
    if !newer(&release.version, &app.handle.package_info().version.to_string()) {
        return Ok(None);
    }

    let dir = dirs::cache_dir().ok_or("Nowhere to keep the update")?.join("com.aionbooks.reader").join("updates");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let installer = dir.join(&release.file);
    if fs::read(&installer).is_ok_and(|b| matches(&Sha512::digest(b), &release)) {
        return Ok(Some((release.version, installer))); // downloaded last time
    }
    // Installers of earlier updates have done their work.
    for old in fs::read_dir(&dir).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "exe" || e == "part")) {
        let _ = fs::remove_file(old.path());
    }

    let mut res = get(&release.file, 1800).send().await.and_then(|r| r.error_for_status()).map_err(problem)?;
    let total = res.content_length().unwrap_or(0).max(1);
    let part = installer.with_extension("part");
    let mut out = fs::File::create(&part).map_err(|e| e.to_string())?;
    let (mut hash, mut got, mut shown) = (Sha512::new(), 0u64, None);
    while let Some(chunk) = res.chunk().await.map_err(problem)? {
        out.write_all(&chunk).map_err(|e| e.to_string())?;
        hash.update(&chunk);
        got += chunk.len() as u64;
        let percent = (got * 100 / total).min(100);
        if shown != Some(percent) {
            shown = Some(percent);
            set_status(app, json!({ "state": "downloading", "version": release.version, "percent": percent }));
        }
    }
    drop(out);
    if !matches(&hash.finalize(), &release) {
        let _ = fs::remove_file(&part);
        return Err("The update didn’t download correctly".into());
    }
    fs::rename(&part, &installer).map_err(|e| e.to_string())?;
    Ok(Some((release.version, installer)))
}

fn matches(hash: &[u8], release: &Release) -> bool {
    BASE64_STANDARD.encode(hash) == release.sha512
}

/// Installs the update now and opens the new version ("Restart to update").
pub fn install_now(app: &App) {
    if run_installer(app, &["/P", "/R", "/UPDATE"]) {
        app.handle.exit(0);
    }
}

/// Installs a downloaded update quietly as the app closes.
pub fn install_on_quit(app: &App) {
    run_installer(app, &["/S", "/UPDATE"]);
}

fn run_installer(app: &App, args: &[&str]) -> bool {
    let Some(installer) = app.updates.ready.lock().unwrap().take() else { return false };
    app.flush();
    Command::new(installer).args(args).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_feed_of_a_release() {
        let yml = "version: 1.6.14\nfiles:\n  - url: AionBooks-Setup-1.6.14.exe\n    sha512: inner==\n    size: 114964576\npath: AionBooks-Setup-1.6.14.exe\nsha512: ROHx+/w==\nreleaseDate: '2026-11-07T21:35:40.126Z'\n";
        let expected = Release { version: "1.6.14".into(), file: "AionBooks-Setup-1.6.14.exe".into(), sha512: "ROHx+/w==".into() };
        assert_eq!(parse_feed(yml), Some(expected));
        assert_eq!(parse_feed("version: 2.0.0\npath: https://example.com/x.exe\nsha512: a\n"), None);
        assert_eq!(parse_feed("version: 2.0.0\npath: ../x.exe\nsha512: a\n"), None);
        assert_eq!(parse_feed("<html>"), None);
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("1.10.0", "1.9.9"));
        assert!(newer("2.0.0", "1.6.14"));
        assert!(!newer("1.6.14", "1.6.14"));
        assert!(!newer("1.6.9", "1.6.14"));
    }
}
