//! A picture of part of the window, for the page curl.
use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Value};
use std::sync::mpsc::channel;
use std::time::Duration;
use tauri::WebviewWindow;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows::core::HSTRING;

/// A JPEG of a rectangle of the page, given in CSS pixels.
pub fn take(window: &WebviewWindow, x: f64, y: f64, width: f64, height: f64) -> Option<Vec<u8>> {
    let clip = json!({ "x": x.round(), "y": y.round(), "width": width.round(), "height": height.round(), "scale": 1 });
    let ask = json!({ "format": "jpeg", "quality": 88, "optimizeForSpeed": true, "clip": clip }).to_string();
    let (tx, rx) = channel();
    window
        .with_webview(move |webview| {
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
                let _ = tx.send(result.is_ok().then_some(answer));
                Ok(())
            }));
            unsafe {
                if let Ok(core) = webview.controller().CoreWebView2() {
                    let _ = core.CallDevToolsProtocolMethod(&HSTRING::from("Page.captureScreenshot"), &HSTRING::from(ask), &done);
                }
            }
        })
        .ok()?;
    // Without a picture the page simply turns; it never waits long for one.
    let answer = rx.recv_timeout(Duration::from_millis(1500)).ok()??;
    let answer: Value = serde_json::from_str(&answer).ok()?;
    BASE64_STANDARD.decode(answer["data"].as_str()?).ok()
}
