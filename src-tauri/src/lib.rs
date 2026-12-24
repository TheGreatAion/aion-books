//! AionBooks: a quiet e-book reader and library.
//!
//! The interface is the web page in src/; this is everything behind it: the
//! library on disk, adding books, fonts, backups, looking things up, updates.
mod app;
mod authors;
mod backup;
mod book_files;
mod commands;
mod covers;
mod custom_fonts;
mod drops;
mod dupes;
mod epub_meta;
mod fonts;
mod formats;
mod library;
mod lookup;
mod page_picture;
mod protocol;
mod series;
mod store;
mod text;
mod theme;
mod titles;
mod updates;
mod watch;
mod window;

use app::{read_config, tokio_sleep, App, Dirs, Shared};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use store::Store;
use tauri::{AppHandle, Manager, RunEvent};

/// This PC's own folder for AionBooks, which also holds the library unless
/// it's been moved. A build for development never touches the real one.
fn user_data_folder() -> PathBuf {
    if let Some(dir) = std::env::var_os("AION_DATA_DIR") {
        return dir.into();
    }
    let app_data = dirs::config_dir().expect("an application data folder");
    if cfg!(debug_assertions) {
        return app_data.join("AionBooks Dev");
    }
    settle_library_folder(&app_data)
}

/// The app was once called "Aion Books", and its library folder was named after
/// it. The first time it starts under its new name the folder moves to the new
/// one; if it can't be moved (something has a file in it open) the old one is
/// used as it is, so a library is never left behind.
fn settle_library_folder(app_data: &Path) -> PathBuf {
    let (before, now) = (app_data.join("Aion Books"), app_data.join("AionBooks"));
    let has_library = |d: &Path| d.join("library.json").exists() || d.join("config.json").exists();
    if !before.exists() || has_library(&now) {
        return now;
    }
    // An empty folder by the new name can make way. Anything in it stays, and
    // so does the old folder.
    let _ = fs::remove_dir(&now);
    match fs::rename(&before, &now) {
        Ok(()) => now,
        Err(_) => before,
    }
}

/// When the library lives in a synced folder, another PC may update it. Reload
/// when library.json changes on disk and this app wasn't the one to write it.
fn reload_if_changed(app: &App, seen: &mut Option<SystemTime>) {
    let file = app.dirs.root.join("library.json");
    let Ok(modified) = fs::metadata(file).and_then(|m| m.modified()) else { return };
    if seen.replace(modified).is_none_or(|before| before == modified) {
        return;
    }
    {
        let mut store = app.store();
        if store.last_write.is_some_and(|w| modified <= w + Duration::from_millis(1500)) {
            return;
        }
        if !Store::readable(&app.dirs.root) {
            *seen = Some(SystemTime::UNIX_EPOCH); // half synced: try again next time
            return;
        }
        *store = Store::open(&app.dirs.root);
        store.last_write = Some(modified);
    }
    app.notify();
}

/// The small jobs that repeat for as long as the app is open.
fn keep_house(app: App) {
    std::thread::spawn(move || {
        let mut seen = None;
        for tick in 0u64.. {
            std::thread::sleep(Duration::from_secs(2));
            app.files.close_idle();
            if tick % 2 == 0 {
                reload_if_changed(&app, &mut seen);
                theme::check(&app);
            }
        }
    });
}

fn start(handle: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let user_data = user_data_folder();
    fs::create_dir_all(&user_data)?;
    // The library can live elsewhere (e.g. a OneDrive folder); fall back if it's gone.
    let root = window::chosen_library(&read_config(&user_data)).unwrap_or_else(|| user_data.clone());
    let app = Shared::new(handle.clone(), user_data, Dirs::new(root)?);
    handle.manage(app.clone());

    library::queue_opened(&app, std::env::args());
    theme::check(&app);
    let win = window::create(&app, handle)?;
    drops::listen(&app, &win);

    // Everything that can wait until the window is up.
    tauri::async_runtime::spawn(async move {
        tokio_sleep(2500).await;
        library::backfill_series(&app);
        library::backfill_thumbs(&app).await;
        watch::start(&app);
        keep_house(app.clone());
        updates::start(&app).await;
    });
    Ok(())
}

/// "Open with AionBooks" while it's already running: the open window takes it.
fn opened_again(handle: &AppHandle, args: Vec<String>, folder: String) {
    let Some(app) = handle.try_state::<App>() else { return };
    let app = app.inner().clone();
    if let Some(w) = app.window() {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    let args = args.into_iter().map(|a| Path::new(&folder).join(a).to_string_lossy().into_owned());
    library::queue_opened(&app, args);
    tauri::async_runtime::spawn_blocking(move || library::open_queued(&app));
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    // Tests run with a folder of their own, beside whatever else is open.
    if std::env::var_os("AION_DATA_DIR").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(opened_again));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("aion", protocol::respond)
        .setup(|app| start(app.handle()))
        .invoke_handler(tauri::generate_handler![
            commands::library_get,
            commands::library_import_dialog,
            commands::library_import_folder_dialog,
            commands::library_import_drop,
            commands::library_set_order,
            commands::app_ready,
            commands::book_update,
            commands::book_remove,
            commands::book_size,
            commands::book_read,
            commands::book_show_source,
            commands::book_set_meta,
            commands::book_set_cover,
            commands::titles_plan,
            commands::titles_apply,
            commands::book_restore_title,
            commands::series_rename,
            commands::series_order,
            commands::shelf_create,
            commands::shelf_rename,
            commands::shelf_delete,
            commands::settings_set,
            commands::settings_reset,
            commands::stats_log,
            commands::stats_get,
            commands::fonts_css,
            commands::fonts_custom_css,
            commands::fonts_add_dialog,
            commands::fonts_remove,
            commands::watch_choose,
            commands::watch_clear,
            commands::backup_create,
            commands::backup_restore,
            commands::location_pick,
            commands::location_set,
            commands::location_reset,
            commands::lookup_define,
            commands::lookup_character,
            commands::lookup_open_wikipedia,
            commands::lookup_web,
            commands::update_get,
            commands::update_check,
            commands::update_install,
            commands::app_info,
            commands::app_open_data,
            commands::reader_snapshot,
            commands::window_fullscreen,
            commands::window_button,
            commands::notes_export,
            #[cfg(feature = "test-hooks")]
            commands::test_answer,
            #[cfg(feature = "test-hooks")]
            commands::test_window,
        ])
        .build(tauri::generate_context!())
        .expect("AionBooks couldn't start")
        .run(|handle, event| {
            if let RunEvent::Exit = event {
                if let Some(app) = handle.try_state::<App>() {
                    watch::stop(&app);
                    app.flush();
                    updates::install_on_quit(&app);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_under_the_old_name_moves_to_the_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let (before, now) = (dir.path().join("Aion Books"), dir.path().join("AionBooks"));
        assert_eq!(settle_library_folder(dir.path()), now); // a first run
        fs::create_dir_all(&before).unwrap();
        fs::write(before.join("library.json"), "old").unwrap();
        assert_eq!(settle_library_folder(dir.path()), now);
        assert_eq!(fs::read_to_string(now.join("library.json")).unwrap(), "old");
        assert!(!before.exists());
    }

    #[test]
    fn a_library_already_under_the_new_name_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (before, now) = (dir.path().join("Aion Books"), dir.path().join("AionBooks"));
        for d in [&before, &now] {
            fs::create_dir_all(d).unwrap();
            fs::write(d.join("library.json"), d.to_string_lossy().as_bytes()).unwrap();
        }
        assert_eq!(settle_library_folder(dir.path()), now);
        assert!(before.join("library.json").exists() && now.join("library.json").exists());
    }

    #[test]
    fn neither_folder_is_ever_emptied_to_make_room() {
        let dir = tempfile::tempdir().unwrap();
        let (before, now) = (dir.path().join("Aion Books"), dir.path().join("AionBooks"));
        fs::create_dir_all(now.join("Cache")).unwrap();
        fs::create_dir_all(&before).unwrap();
        fs::write(before.join("library.json"), "old").unwrap();
        assert_eq!(settle_library_folder(dir.path()), before);
        assert!(now.join("Cache").exists() && before.join("library.json").exists());
    }
}
