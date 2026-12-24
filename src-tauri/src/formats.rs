//! The book formats AionBooks can read, and how to tell them apart by file name.
use crate::text::{re, squash};
use std::path::Path;

/// Kindle files (MOBI, AZW, AZW3, PRC), FictionBook (FB2, FBZ / .fb2.zip), comics (CBZ) and PDF, besides EPUB.
pub const BOOK_EXTENSIONS: &[&str] = &["epub", "mobi", "azw", "azw3", "prc", "fb2", "fbz", "cbz", "pdf"];

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A file's extension with its dot, in lowercase (".jpg"), or nothing.
pub fn dot_ext(path: &Path) -> String {
    path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

pub fn is_book(path: &Path) -> bool {
    re!(r"(?i)\.(epub|mobi|azw3?|prc|fb2|fbz|fb2\.zip|cbz|pdf)$").is_match(&file_name(path))
}

/// The format a file is stored as. The reading engine tells formats apart by
/// extension, so FictionBook in a zip is kept as .fbz and every Kindle file as
/// .mobi (it reads the AZW3/KF8 part from inside either way).
pub fn format_of(path: &Path) -> &'static str {
    let name = file_name(path).to_lowercase();
    if name.ends_with(".fb2.zip") || name.ends_with(".fbz") {
        return "fbz";
    }
    match dot_ext(path).trim_start_matches('.') {
        "mobi" | "azw" | "azw3" | "prc" => "mobi",
        ext => BOOK_EXTENSIONS.iter().find(|e| **e == ext).copied().unwrap_or("epub"),
    }
}

/// A readable title (and, when the name carries one, an author) from a file name:
///   "the_long-table.fb2"                                   → "The long table"
///   "Macroeconomics, 8e -- Olivier Blanchard -- 2019.pdf"  → "Macroeconomics, 8e" by Olivier Blanchard
pub fn details_from_filename(path: &Path) -> (String, String) {
    let name = file_name(path);
    let base = re!(r"(?i)\.fb2\.zip$").replace(&name, "");
    let base = re!(r"\.[^.]+$").replace(&base, "").into_owned();
    let parts: Vec<&str> = re!(r"\s+--\s+").split(&base).map(str::trim).filter(|s| !s.is_empty()).collect();
    if parts.len() >= 2 && re!(r"[A-Za-z]").is_match(parts[1]) && !re!(r"[0-9]{4}").is_match(parts[1]) {
        return (parts[0].into(), parts[1].into());
    }
    // Hyphens between letters stand in for spaces; others are punctuation.
    let chars: Vec<char> = base.replace('_', " ").chars().collect();
    let word = |i: usize| chars.get(i).is_some_and(|c| c.is_ascii_alphanumeric());
    let spaced: String = (0..chars.len()).map(|i| if chars[i] == '-' && i > 0 && word(i - 1) && word(i + 1) { ' ' } else { chars[i] }).collect();
    let words = squash(&spaced);
    let mut letters = words.chars();
    let title = match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => "Untitled".into(),
    };
    (title, String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_every_supported_book_file() {
        for f in ["a.epub", "B.MOBI", "c.azw3", "d.azw", "e.prc", "f.fb2", "g.fbz", "h.fb2.zip", "i.cbz", "j.pdf"] {
            assert!(is_book(Path::new(f)), "{f}");
        }
        for f in ["a.txt", "b.zip", "c.m4b", "d.epub.part"] {
            assert!(!is_book(Path::new(f)), "{f}");
        }
    }

    #[test]
    fn stores_each_file_under_the_extension_the_engine_expects() {
        for (f, format) in [
            ("x/Book.EPUB", "epub"), ("Book.azw3", "mobi"), ("Book.prc", "mobi"), ("Book.fb2.zip", "fbz"),
            ("Book.fb2", "fb2"), ("Comic.cbz", "cbz"), ("Notes.pdf", "pdf"),
        ] {
            assert_eq!(format_of(Path::new(f)), format);
        }
    }

    #[test]
    fn makes_a_title_from_a_file_name() {
        let details = |f: &str| details_from_filename(Path::new(f));
        assert_eq!(details("C:/books/the_long-table.fb2"), ("The long table".into(), "".into()));
        assert_eq!(
            details("Macroeconomics, 8e -- Olivier Blanchard -- 8th, 2019 -- Pearson -- 9780134897899 -- e13 -- Anna’s Archive.pdf"),
            ("Macroeconomics, 8e".into(), "Olivier Blanchard".into())
        );
        // A second part that's a date isn't an author.
        assert_eq!(details("Field Notes -- 2019.pdf"), ("Field Notes -- 2019".into(), "".into()));
    }
}
