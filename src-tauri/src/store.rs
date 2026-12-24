//! The library's JSON file, written atomically and shortly after each change.
//!
//! It's the same library.json the earlier versions of AionBooks wrote, kept as
//! plain JSON values so that anything in it this version doesn't know about
//! survives being read and saved.
use crate::authors::natural_author;
use serde_json::{json, Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const READING_KEYS: &[&str] = &["fontFamily", "fontSize", "lineHeight", "margin", "layout"];

pub fn default_settings() -> Map<String, Value> {
    let settings = json!({
        "theme": "linen", // linen | parchment | dusk
        "fontFamily": "EB Garamond",
        "fontSize": 100, // percent
        "lineHeight": 1.6,
        "margin": "comfortable", // narrow | comfortable | wide
        "layout": "auto", // single | auto (two-page when wide) | scroll
        "sort": "recent",
        "motion": "full", // full | gentle | still
        "flora": true, // botanical decorations
        "wheelTurns": true, // mouse wheel turns pages
        "autoHideBars": true, // fade reader controls while reading
        "pagesLeft": true, // show "n pages left in chapter"
        "confirmRemove": true,
        "footerInfo": "time", // what the reader's footer shows: time | pages | percent
        "timeLeft": true, // (replaced by footerInfo; kept so older libraries migrate)
        "dailyGoal": 20, // minutes a day; 0 = off
        "tapZones": false, // click page edges to turn
        "ttsVoice": "", // read-aloud voice name ("" = system default)
        "ttsRate": 1,
        "watchFolder": "", // folder auto-imported from
        "autoUpdate": true, // check GitHub for new versions on start-up
        "runningHeads": true, // book title, chapter and page numbers around the page
        "followSystem": false, // Dusk when Windows is in dark mode, your light paper otherwise
        "duskEvening": false, // Dusk in the evening (duskFrom to duskTo, local hours), your light paper otherwise
        "duskFrom": 20,
        "duskTo": 7,
        "lightTheme": "linen", // the paper for light mode when following Windows
        "pageCurl": true, // page curl when turning
        "bookEdges": true, // page edges that show how far through the book you are
        "chapterNext": true, // on a chapter's last page, which chapter comes next and how long it takes
        "openingQuote": true, // a quote beside Continue reading, different each time AionBooks opens
    });
    match settings {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

// ---------- reading loosely typed values ----------

/// A text field, or "" if it's missing or something else.
pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// A number, also when it's written as text ("2"). Empty text isn't one.
pub fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok().filter(|n: &f64| n.is_finite()),
        _ => None,
    }
}

/// A number as JavaScript would write it: 3, not 3.0.
pub fn num(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

/// Adds to a running total in an object, starting it at 0.
pub fn add_to(obj: &mut Value, key: &str, n: f64) {
    obj[key] = num(number(&obj[key]).unwrap_or(0.0) + n);
}

pub fn remove(obj: &mut Value, key: &str) {
    if let Some(m) = obj.as_object_mut() {
        m.shift_remove(key);
    }
}

// ---------- the store ----------

pub struct Store {
    pub file: PathBuf,
    pub data: Value,
    /// When this app last wrote the file, to tell its own changes from another PC's.
    pub last_write: Option<SystemTime>,
}

impl Store {
    pub fn open(dir: &Path) -> Store {
        let file = dir.join("library.json");
        let mut data = json!({
            "version": 1,
            "books": [],
            "shelves": [],
            "fonts": [], // user-added font faces
            "orders": {}, // custom book order: { all: [ids], "shelf:<id>": [ids] }
            "stats": { "days": {} }, // { "YYYY-MM-DD": { ms, pages } }
        });
        let mut settings = default_settings();
        if let Ok(raw) = fs::read(&file) {
            match parse_library(&raw) {
                Some(Value::Object(mut saved)) => {
                    if let Some(Value::Object(s)) = saved.shift_remove("settings") {
                        settings.extend(s);
                    }
                    for (k, v) in saved {
                        // A list or table that's been damaged is replaced by an empty one.
                        let same_kind = data.get(&k).is_none_or(|d| std::mem::discriminant(d) == std::mem::discriminant(&v));
                        if same_kind {
                            data[k] = v;
                        }
                    }
                }
                // Never write over a library that couldn't be read: keep it beside the new one.
                _ => {
                    let _ = fs::copy(&file, dir.join("library.unreadable.json"));
                }
            }
        }
        if !data["stats"]["days"].is_object() {
            data["stats"]["days"] = json!({});
        }
        data["settings"] = Value::Object(settings);
        migrate(&mut data);
        Store { file, data, last_write: None }
    }

    /// Whether the file on disk can be read right now (it may be half synced).
    pub fn readable(dir: &Path) -> bool {
        fs::read(dir.join("library.json")).ok().and_then(|raw| parse_library(&raw)).is_some_and(|v| v.is_object())
    }

    pub fn flush(&mut self) -> std::io::Result<()> {
        let tmp = self.file.with_extension("json.tmp");
        let mut out = Vec::new();
        let style = serde_json::ser::PrettyFormatter::with_indent(b" ");
        serde::Serialize::serialize(&self.data, &mut serde_json::Serializer::with_formatter(&mut out, style))?;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&out)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &self.file)?;
        self.last_write = Some(SystemTime::now());
        Ok(())
    }

    pub fn books(&self) -> &Vec<Value> {
        self.data["books"].as_array().expect("books is a list")
    }

    pub fn books_mut(&mut self) -> &mut Vec<Value> {
        self.data["books"].as_array_mut().expect("books is a list")
    }

    pub fn book(&self, id: &str) -> Option<&Value> {
        self.books().iter().find(|b| b["id"] == id)
    }

    pub fn book_mut(&mut self, id: &str) -> Option<&mut Value> {
        self.books_mut().iter_mut().find(|b| b["id"] == id)
    }

    pub fn fonts(&self) -> &Vec<Value> {
        self.data["fonts"].as_array().expect("fonts is a list")
    }

    pub fn setting(&self, key: &str) -> &Value {
        &self.data["settings"][key]
    }
}

/// Reads the library's JSON. Text cut in the middle of an emoji leaves half a
/// character behind, which JavaScript writes and reads back but is not valid
/// text; those halves are replaced rather than losing the whole library.
fn parse_library(raw: &[u8]) -> Option<Value> {
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    serde_json::from_slice(raw).ok().or_else(|| serde_json::from_str(&mend_halves(&String::from_utf8_lossy(raw))).ok())
}

fn mend_halves(s: &str) -> String {
    let b = s.as_bytes();
    let unit = |i: usize| -> Option<u16> {
        (b.get(i) == Some(&b'\\') && b.get(i + 1) == Some(&b'u')).then_some(())?;
        u16::from_str_radix(s.get(i + 2..i + 6)?, 16).ok()
    };
    let mut out = String::with_capacity(s.len());
    let (mut i, mut from) = (0, 0);
    while i < b.len() {
        if b[i] != b'\\' {
            i += 1;
            continue;
        }
        match unit(i) {
            Some(0xd800..=0xdbff) if matches!(unit(i + 6), Some(0xdc00..=0xdfff)) => i += 12, // a whole pair
            Some(0xd800..=0xdfff) => {
                out.push_str(&s[from..i]);
                out.push_str("\\ufffd");
                i += 6;
                from = i;
            }
            Some(_) => i += 6,
            None => i += 2, // some other escape, such as \n or \\
        }
    }
    out.push_str(&s[from.min(s.len())..]);
    out
}

fn migrate(data: &mut Value) {
    let version = number(&data["version"]).filter(|v| *v > 0.0).unwrap_or(1.0);
    // v2: the default text size went from 108% to 100%. Move anyone still on the
    // old default; a size someone actually picked is left alone.
    if version < 2.0 && data["settings"]["fontSize"] == 108 {
        data["settings"]["fontSize"] = json!(100);
    }
    // v3: "show time left" and "show pages left" became one footer choice.
    if version < 3.0 && data["settings"]["timeLeft"] == false {
        let pages = data["settings"]["pagesLeft"] != false;
        data["settings"]["footerInfo"] = json!(if pages { "pages" } else { "percent" });
    }
    // v4: authors written as people write them ("Brandon Sanderson", not
    // "Sanderson, Brandon"), so one author is one author; the original is kept.
    if version < 4.0 {
        for b in data["books"].as_array_mut().into_iter().flatten() {
            let n = natural_author(text(b, "author"));
            if !n.is_empty() && n != text(b, "author") {
                b["originalAuthor"] = b["author"].clone();
                b["author"] = n.into();
            }
        }
    }
    // v5: series are yours to make. The ones found for you automatically are
    // kept, now as your own; what was waiting to be found, or asked, is let go.
    if version < 5.0 {
        for b in data["books"].as_array_mut().into_iter().flatten() {
            let found = b.get("seriesAuto").is_some_and(|v| !v.is_null() && v != false) || matches!(text(b, "seriesSource"), "online" | "auto");
            if !text(b, "series").is_empty() && found {
                b["seriesSource"] = "you".into();
            }
            for k in ["seriesAuto", "seriesSuggestion", "seriesLookupPending", "seriesLookedUp", "seriesDismissed", "seriesFromTitle"] {
                remove(b, k);
            }
        }
        remove(data, "seriesInfo");
        remove(&mut data["settings"], "seriesLookup");
        data["version"] = json!(5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(library: Value) -> Store {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("library.json"), library.to_string()).unwrap();
        Store::open(dir.path())
    }

    #[test]
    fn a_new_library_starts_with_the_defaults() {
        let s = Store::open(tempfile::tempdir().unwrap().path());
        assert!(s.books().is_empty());
        assert_eq!(s.setting("fontSize"), 100);
        assert_eq!(s.setting("theme"), "linen");
    }

    #[test]
    fn saves_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(dir.path());
        s.books_mut().push(json!({ "id": "abc", "title": "A Book", "progress": 0.1234567890123, "unknown": [1, null] }));
        s.data["settings"]["theme"] = "dusk".into();
        s.flush().unwrap();
        let again = Store::open(dir.path());
        assert_eq!(again.data, s.data);
    }

    #[test]
    fn moves_the_old_default_text_size_but_keeps_one_you_chose() {
        assert_eq!(with(json!({ "version": 1, "books": [], "settings": { "fontSize": 108 } })).setting("fontSize"), 100);
        assert_eq!(with(json!({ "version": 1, "books": [], "settings": { "fontSize": 126 } })).setting("fontSize"), 126);
    }

    #[test]
    fn new_settings_get_their_defaults_in_an_older_library() {
        let s = with(json!({ "version": 2, "books": [], "settings": { "theme": "parchment" } }));
        assert_eq!(s.setting("theme"), "parchment");
        assert_eq!(s.setting("runningHeads"), true);
        assert_eq!(s.setting("dailyGoal"), 20);
    }

    #[test]
    fn an_unreadable_library_is_set_aside_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("library.json"), "{ not json").unwrap();
        let mut s = Store::open(dir.path());
        assert!(s.books().is_empty());
        s.flush().unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("library.unreadable.json")).unwrap(), "{ not json");
    }

    #[test]
    fn half_an_emoji_doesnt_cost_you_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let raw = r#"{"version":5,"books":[{"id":"a","title":"Cut \ud83d","description":"Whole \ud83c\udf39 and C:\\users \udc00!"}]}"#;
        fs::write(dir.path().join("library.json"), raw).unwrap();
        let s = Store::open(dir.path());
        assert_eq!(s.books()[0]["title"], "Cut \u{fffd}");
        assert_eq!(s.books()[0]["description"], "Whole 🌹 and C:\\users \u{fffd}!");
    }

    #[test]
    fn the_old_time_and_pages_switches_become_the_footer_choice() {
        for (settings, expected) in [
            (json!({ "timeLeft": true, "pagesLeft": true }), "time"),
            (json!({ "timeLeft": false, "pagesLeft": true }), "pages"),
            (json!({ "timeLeft": false, "pagesLeft": false }), "percent"),
        ] {
            assert_eq!(with(json!({ "version": 2, "books": [], "settings": settings })).setting("footerInfo"), expected);
        }
    }

    #[test]
    fn series_found_for_you_become_yours_and_the_rest_is_let_go() {
        let s = with(json!({
            "version": 4,
            "books": [
                { "id": "a", "series": "Dune", "seriesIndex": 2, "seriesSource": "auto", "seriesAuto": { "from": "online" }, "seriesLookedUp": 1 },
                { "id": "b", "series": "", "seriesSuggestion": { "series": "Sun Eater" }, "seriesDismissed": ["x"] },
                { "id": "c", "series": "The Expanse", "seriesIndex": 1 },
            ],
            "seriesInfo": { "dune": { "qid": "Q1" } },
            "settings": { "seriesLookup": true },
        }));
        assert_eq!(s.books()[0], json!({ "id": "a", "series": "Dune", "seriesIndex": 2, "seriesSource": "you" }));
        assert_eq!(s.books()[1], json!({ "id": "b", "series": "" }));
        assert_eq!(s.books()[2], json!({ "id": "c", "series": "The Expanse", "seriesIndex": 1 }));
        assert!(s.data.get("seriesInfo").is_none());
        assert!(s.data["settings"].get("seriesLookup").is_none());
    }
}
