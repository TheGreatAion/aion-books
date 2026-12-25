//! The app window, and putting it back where you left it.
use crate::app::{tokio_sleep, App};
use crate::store::{num, number, text};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::webview::{Color, NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Monitor, PhysicalPosition, PhysicalSize, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const SMALLEST: (f64, f64) = (760.0, 560.0);
const USUAL: (f64, f64) = (1280.0, 840.0);

/// A window's place and size, in screen-independent pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Where the window was last when it wasn't maximized.
static NORMAL: Mutex<Option<Bounds>> = Mutex::new(None);

pub fn create(app: &App, handle: &AppHandle) -> tauri::Result<WebviewWindow> {
    let dusk = app.store().setting("theme") == "dusk";
    let paper = if dusk { Color(0x2b, 0x26, 0x20, 255) } else { Color(0xef, 0xe6, 0xd3, 255) };
    let (saved, maximized) = saved_bounds(app);
    let window = WebviewWindowBuilder::new(handle, "main", WebviewUrl::App("index.html".into()))
        .title("AionBooks")
        .inner_size(USUAL.0, USUAL.1)
        .min_inner_size(SMALLEST.0, SMALLEST.1)
        .center()
        .decorations(false) // the page draws its own window buttons (see src/bridge.js)
        .shadow(true)
        .visible(false)
        .theme(Some(Theme::Light)) // the paper is the app's own, whatever Windows' mode
        .background_color(paper)
        .data_directory(web_data(app))
        .disable_drag_drop_handler() // so books can be dragged about the shelf
        .browser_accelerator_keys(false)
        .general_autofill_enabled(false)
        .devtools(cfg!(debug_assertions))
        // Links inside books open in the default browser, never in the app.
        .on_navigation(|url| {
            let ours = matches!(url.scheme(), "blob" | "about" | "data") || url.host_str() == Some("tauri.localhost");
            if !ours {
                open_link(url.as_str());
            }
            ours
        })
        .on_new_window(|url, _| {
            open_link(url.as_str());
            NewWindowResponse::Deny
        })
        .on_page_load(move |win, load| {
            if load.event() == PageLoadEvent::Finished && !win.is_visible().unwrap_or(true) {
                if maximized {
                    let _ = win.maximize();
                }
                let _ = win.show();
                let _ = win.set_focus();
            }
        });
    #[cfg(feature = "test-hooks")]
    let window = debuggable(window);
    let win = window.build()?;
    if let Some(b) = saved.and_then(|b| fit(b, &win.available_monitors().unwrap_or_default())) {
        let _ = win.set_position(b.0);
        let _ = win.set_size(b.1);
    }
    *NORMAL.lock().unwrap() = saved;

    let moves = AtomicU64::new(0);
    let (app, w) = (app.clone(), win.clone());
    let latest = std::sync::Arc::new(moves);
    win.on_window_event(move |event| match event {
        WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
            let mine = latest.fetch_add(1, Ordering::SeqCst) + 1;
            let (app, w, latest) = (app.clone(), w.clone(), latest.clone());
            tauri::async_runtime::spawn(async move {
                tokio_sleep(600).await;
                if latest.load(Ordering::SeqCst) == mine {
                    remember(&app, &w);
                }
            });
        }
        WindowEvent::CloseRequested { .. } => remember(&app, &w),
        WindowEvent::Focused(true) => {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || crate::theme::check(&app));
        }
        _ => {}
    });
    Ok(win)
}

/// Opens the port the app tests drive the window through. It's asked for here
/// because WebView2 ignores WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS in a program
/// run as administrator, as everything on GitHub's machines is. The other
/// arguments are the usual ones, which these replace.
#[cfg(feature = "test-hooks")]
fn debuggable<'a, M: tauri::Manager<tauri::Wry>>(window: WebviewWindowBuilder<'a, tauri::Wry, M>) -> WebviewWindowBuilder<'a, tauri::Wry, M> {
    const USUAL: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required";
    match std::env::var("AION_TEST_PORT") {
        Ok(port) => window.additional_browser_args(&format!("{USUAL} --remote-debugging-port={port}")),
        Err(_) => window,
    }
}

/// Where the web view keeps its own files: apart from the library, unless this
/// is a test with a folder of its own.
fn web_data(app: &App) -> std::path::PathBuf {
    match std::env::var_os("AION_DATA_DIR") {
        Some(_) => app.user_data.join("webview"),
        None => dirs::cache_dir().unwrap_or_else(|| app.user_data.clone()).join("com.aionbooks.reader"),
    }
}

/// Opens a web page in the default browser.
pub fn open_link(url: &str) {
    if cfg!(feature = "test-hooks") {
        return;
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        let _ = tauri_plugin_opener::open_url(url, None::<&str>);
    }
}

// ---------- its size and place, kept per PC and not in the synced library ----------

fn saved_bounds(app: &App) -> (Option<Bounds>, bool) {
    let w = &app.config()["window"];
    let at = |k: &str| number(&w[k]);
    let bounds = || Some(Bounds { x: at("x")?, y: at("y")?, width: at("width").filter(|n| *n > 0.0)?, height: at("height").filter(|n| *n > 0.0)? });
    (bounds(), w["maximized"] == true)
}

/// Saved bounds on the screens there are now. A window that would be off every
/// screen (a monitor may be gone) opens in the usual place instead.
fn fit(b: Bounds, monitors: &[Monitor]) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
    monitors.iter().find_map(|m| {
        let area = m.work_area();
        let (left, top) = (area.position.x as f64, area.position.y as f64);
        let (width, height) = (area.size.width as f64, area.size.height as f64);
        place(b, m.scale_factor(), (left, top, width, height))
    })
}

fn place(b: Bounds, scale: f64, (left, top, width, height): (f64, f64, f64, f64)) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
    let (x, y, w, h) = (b.x * scale, b.y * scale, b.width * scale, b.height * scale);
    let grip = 80.0 * scale; // enough of it showing to take hold of
    let middle = x + w / 2.0;
    let on_screen = x < left + width - grip && x + w > left + grip && y >= top - 10.0 * scale && y < top + height - grip;
    // Of two screens side by side, the one with most of the window.
    (on_screen && (middle >= left && middle < left + width || w >= width))
        .then(|| (PhysicalPosition::new(x.round() as i32, y.round() as i32), PhysicalSize::new(w.min(width).round() as u32, h.min(height).round() as u32)))
}

fn current(win: &WebviewWindow) -> Option<Bounds> {
    let scale = win.scale_factor().ok()?;
    let (p, s) = (win.outer_position().ok()?, win.inner_size().ok()?);
    let dip = |n: f64| (n / scale).round();
    Some(Bounds { x: dip(p.x as f64), y: dip(p.y as f64), width: dip(s.width as f64), height: dip(s.height as f64) })
}

fn remember(app: &App, win: &WebviewWindow) {
    let is = |r: tauri::Result<bool>| r.unwrap_or(false);
    if is(win.is_minimized()) || is(win.is_fullscreen()) || !is(win.is_visible()) {
        return;
    }
    let maximized = is(win.is_maximized());
    let mut normal = NORMAL.lock().unwrap();
    if !maximized {
        *normal = current(win);
    }
    let mut cfg = app.config();
    cfg["window"] = match *normal {
        Some(b) => json!({ "x": num(b.x), "y": num(b.y), "width": num(b.width), "height": num(b.height), "maximized": maximized }),
        None => json!({ "maximized": maximized }),
    };
    app.write_config(&cfg);
}

/// The folder chosen for the library, if it's still there.
pub fn chosen_library(cfg: &serde_json::Value) -> Option<std::path::PathBuf> {
    Some(text(cfg, "dataDir")).filter(|d| !d.is_empty()).map(Into::into).filter(|d: &std::path::PathBuf| d.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f64, f64, f64, f64) = (0.0, 0.0, 1920.0, 1040.0);
    fn b(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds { x, y, width, height }
    }

    #[test]
    fn the_window_goes_back_where_it_was() {
        assert_eq!(place(b(120.0, 90.0, 1010.0, 700.0), 1.0, SCREEN), Some((PhysicalPosition::new(120, 90), PhysicalSize::new(1010, 700))));
        assert_eq!(place(b(100.0, 50.0, 800.0, 600.0), 1.5, SCREEN), Some((PhysicalPosition::new(150, 75), PhysicalSize::new(1200, 900))));
    }

    #[test]
    fn never_off_the_screen_or_larger_than_it() {
        assert_eq!(place(b(-2500.0, 90.0, 1010.0, 700.0), 1.0, SCREEN), None);
        assert_eq!(place(b(300.0, 2000.0, 1010.0, 700.0), 1.0, SCREEN), None);
        assert_eq!(place(b(0.0, 0.0, 4000.0, 3000.0), 1.0, SCREEN).unwrap().1, PhysicalSize::new(1920, 1040));
    }
}
