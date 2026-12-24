//! Fonts you add yourself.
use crate::app::{Dirs, Shared};
use crate::fonts::{font_format, font_info, is_bundled_family, is_font, ASSETS};
use crate::formats::{dot_ext, file_name};
use crate::store::{text, Store};
use crate::text::{clip, encode_uri};
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::fs;
use std::path::{Path, PathBuf};

const LARGEST: usize = 15 * 1024 * 1024;

/// The families you've added: [{ family, faces }]
pub fn families(store: &Store) -> Vec<Value> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for f in store.fonts() {
        let family = text(f, "family");
        match out.iter_mut().find(|(name, _)| name == family) {
            Some((_, faces)) => *faces += 1,
            None => out.push((family.to_string(), 1)),
        }
    }
    out.into_iter().map(|(family, faces)| json!({ "family": family, "faces": faces })).collect()
}

/// The CSS that loads each family: { "My Font": "@font-face{…}" }
pub fn css(store: &Store, dirs: &Dirs) -> Value {
    let mut out = Map::new();
    for f in store.fonts() {
        let (family, file) = (text(f, "family"), text(f, "file"));
        let path = dirs.fonts.join(file);
        if !path.exists() {
            continue;
        }
        let format = font_format(&dot_ext(&path)).map_or("truetype", |(f, _)| f);
        let rule = format!(
            "@font-face{{font-family:'{}';font-style:{};font-weight:{};font-display:swap;src:url({ASSETS}/font/user/{}) format('{format}');}}\n",
            family.replace('\'', "\\'"),
            text(f, "style"),
            f["weight"],
            encode_uri(file),
        );
        let css = out.entry(family).or_insert_with(|| "".into());
        *css = format!("{}{rule}", css.as_str().unwrap_or("")).into();
    }
    Value::Object(out)
}

/// Adds font files: { added: [families], failed: [{ name, reason }] }
pub fn add(app: &Shared, files: &[PathBuf]) -> Value {
    let mut added: Vec<String> = Vec::new();
    let mut failed = Vec::new();
    for file in files {
        match add_one(app, file) {
            Ok(family) if added.contains(&family) => {}
            Ok(family) => added.push(family),
            Err(reason) => failed.push(json!({ "name": file_name(file), "reason": reason })),
        }
    }
    json!({ "added": added, "failed": failed })
}

fn add_one(app: &Shared, file: &Path) -> Result<String, String> {
    if !is_font(file) {
        return Err("Not a font file".into());
    }
    let buf = fs::read(file).map_err(|e| e.to_string())?;
    if buf.len() > LARGEST {
        return Err("Larger than 15 MB".into());
    }
    let info = font_info(&buf, file);
    let plain: String = info.family.chars().filter(|c| !"'\"\\<>;{}".contains(*c)).collect();
    let mut family = clip(plain.trim(), 60);
    if family.is_empty() {
        family = "My font".into();
    }
    if is_bundled_family(&family) {
        family += " (yours)";
    }
    let id = hex(&Sha1::digest(&buf), 12);
    let mut store = app.store();
    if store.fonts().iter().any(|f| f["id"] == *id) {
        return Ok(family);
    }
    let name = format!("{id}{}", dot_ext(file));
    fs::write(app.dirs.fonts.join(&name), &buf).map_err(|e| e.to_string())?;
    let fonts = store.data["fonts"].as_array_mut().expect("fonts is a list");
    // A second file with the same weight & style replaces the first.
    fonts.retain(|f| !(f["family"] == *family && f["weight"] == info.weight && f["style"] == info.style));
    fonts.push(json!({ "id": id, "family": family, "weight": info.weight, "style": info.style, "file": name }));
    Ok(family)
}

/// The first `len` characters of a hash, written out.
pub fn hex(hash: &[u8], len: usize) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect::<String>()[..len].to_string()
}
