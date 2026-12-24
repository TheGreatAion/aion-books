//! Files dropped on the window. A web page isn't told where a dropped file is
//! on disk, but it can hand the files over with a message, and here their
//! paths can be read. The page numbers each drop and then asks for its paths.
use crate::app::App;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs2};
use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
use windows::core::{Interface, PWSTR};

#[derive(Default)]
pub struct Drops {
    paths: Mutex<HashMap<u64, Vec<PathBuf>>>,
    arrived: Condvar,
}

impl Drops {
    fn put(&self, id: u64, paths: Vec<PathBuf>) {
        self.paths.lock().unwrap().insert(id, paths);
        self.arrived.notify_all();
    }

    /// The paths of a drop, waiting a moment for them to arrive.
    pub fn take(&self, id: u64) -> Vec<PathBuf> {
        let paths = self.paths.lock().unwrap();
        let (mut paths, _) = self.arrived.wait_timeout_while(paths, Duration::from_secs(3), |p| !p.contains_key(&id)).unwrap();
        paths.remove(&id).unwrap_or_default()
    }
}

/// Listens for "aionDrop <number>" messages carrying files. They have to be text:
/// an object makes Tauri's own listener fail, and this one is then never called.
/// (Tauri notes in the page's console that it can't read them, and that's all.)
pub fn listen(app: &App, window: &WebviewWindow) {
    let app = app.clone();
    let _ = window.with_webview(move |webview| {
        let received = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            unsafe {
                let mut message = PWSTR::null();
                args.TryGetWebMessageAsString(&mut message)?;
                let message = take_pwstr(message);
                let Some(id) = message.strip_prefix("aionDrop ").and_then(|id| id.parse().ok()) else { return Ok(()) };
                let objects = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?.AdditionalObjects()?;
                let mut count = 0;
                objects.Count(&mut count)?;
                let mut paths = Vec::new();
                for i in 0..count {
                    let Ok(file) = objects.GetValueAtIndex(i).and_then(|o| o.cast::<ICoreWebView2File>()) else { continue };
                    let mut path = PWSTR::null();
                    file.Path(&mut path)?;
                    paths.push(PathBuf::from(take_pwstr(path)));
                }
                app.drops.put(id, paths);
            }
            Ok(())
        }));
        unsafe {
            if let Ok(core) = webview.controller().CoreWebView2() {
                let mut token = Default::default();
                let _ = core.add_WebMessageReceived(&received, &mut token);
            }
        }
    });
}
