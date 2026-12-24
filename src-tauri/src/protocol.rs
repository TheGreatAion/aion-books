//! What the window loads by address, all under http://aion.localhost:
//!   /font/app/<file>   the bundled typefaces
//!   /font/user/<file>  fonts you've added
//!   /thumb/<file>      cover thumbnails
//!   /cover/<file>      the covers themselves
//! Each file is read once by the web view and then shared by every page.
use crate::app::{App, Shared};
use crate::fonts::{bundled_file, font_format};
use crate::formats::dot_ext;
use crate::text::decode_uri;
use std::borrow::Cow;
use std::path::Path;
use tauri::http::{Request, Response, StatusCode};
use tauri::{Manager, UriSchemeContext, UriSchemeResponder, Wry};

pub fn respond(ctx: UriSchemeContext<'_, Wry>, req: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = ctx.app_handle().state::<App>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let found = find(&app, req.uri().path());
        let res = Response::builder().header("access-control-allow-origin", "*");
        let res = match found {
            Some((bytes, mime)) => res.header("content-type", mime).header("cache-control", "max-age=31536000, immutable").body(bytes),
            None => res.status(StatusCode::NOT_FOUND).body(Cow::Borrowed(&[][..])),
        };
        responder.respond(res.expect("a valid response"));
    });
}

fn find(app: &Shared, path: &str) -> Option<(Cow<'static, [u8]>, &'static str)> {
    let (kind, name) = path.trim_start_matches('/').rsplit_once('/')?;
    let name = decode_uri(name);
    // Only ever a file of that folder.
    if name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return None;
    }
    let ext = dot_ext(Path::new(&name));
    let font = font_format(&ext).map_or("font/woff2", |(_, mime)| mime);
    let read = |dir: &Path| std::fs::read(dir.join(&name)).ok().map(Cow::Owned);
    match kind {
        "font/app" => Some((Cow::Borrowed(bundled_file(&name)?), font)),
        "font/user" if app.store().fonts().iter().any(|f| f["file"] == *name) => Some((read(&app.dirs.fonts)?, font)),
        "thumb" => Some((read(&app.dirs.thumbs)?, "image/jpeg")),
        "cover" => Some((read(&app.dirs.covers)?, image_type(&ext))),
        _ => None,
    }
}

fn image_type(ext: &str) -> &'static str {
    match ext {
        ".png" => "image/png",
        ".webp" => "image/webp",
        ".gif" => "image/gif",
        ".svg" => "image/svg+xml",
        ".avif" => "image/avif",
        ".bmp" => "image/bmp",
        _ => "image/jpeg",
    }
}
