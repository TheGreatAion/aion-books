//! Tidying book titles: taking off the clutter files often carry, such as
//! "Farseer 01 - Assassin's Apprentice", "Morning Star 03" or
//! "Rhythm of War (9781429952040)".
//!
//! Only what can be confirmed is changed:
//!   - an ISBN or a "[Kindle …]" tag goes, because those are never part of a title;
//!   - a number goes only if it's the book's number in the series you've put
//!     it in, and a prefix only if it's that series' name.
//! So "1984", "Catch-22" and "Fahrenheit 451" are left alone. A title never
//! puts a book into a series: series are yours to make.
use crate::series;
use crate::store::{number, text};
use crate::text::re;
use serde_json::{json, Value};

/// Clutter that's never part of a title.
fn strip_clutter(title: &str) -> String {
    let mut t = title.trim().to_string();
    for _ in 0..2 {
        t = re!(r"\s*[\[(]\s*(?:ISBN[\s:-]*)?(?:97[89][\s-]?)?(?:[0-9][\s-]?){9}[0-9Xx]\s*[\])]\s*$").replace(&t, "").into_owned();
        t = re!(r"(?i)\s+(?:ISBN[\s:-]*)?97[89][0-9]{10}\s*$").replace(&t, "").into_owned();
        t = re!(r"(?i)\s*[\[(]\s*(?:kindle|ebook|e-book|epub|digital)(?-u:\b)[^\])]*[\])]\s*$").replace(&t, "").into_owned();
        t = t.trim().to_string();
    }
    t
}

/// The title without the series it's in, when it names it (with the right number).
fn without_known_series(t: &str, series_key: &str, no: Option<f64>) -> Option<String> {
    let fits = |found: &str| no.is_none_or(|n| found.parse() == Ok(n));
    // "Farseer 01 - Assassin's Apprentice", "The Bound and the Broken 2 : Of Darkness and Light"
    let prefix = re!(r"(?i)^(.+?)\s*,?\s*(?:#|book\s+|vol\.?\s*|volume\s+|no\.\s*)?0*([0-9]+(?:\.[0-9]+)?)\s*[-–—:.]\s+(.+)$");
    if let Some(m) = prefix.captures(t) {
        if series::key(&m[1]) == series_key && fits(&m[2]) {
            return Some(m[3].to_string());
        }
    }
    // "Assassin's Apprentice (Farseer #1)"
    let suffix = re!(r"(?i)^(.+?)\s*[\[(]([^\])]+?)\s*,?\s*(?:#|book\s+|vol\.?\s*|volume\s+|no\.\s*)0*([0-9]+(?:\.[0-9]+)?)\s*[\])]$");
    if let Some(m) = suffix.captures(t) {
        if series::key(&m[2]) == series_key && fits(&m[3]) {
            return Some(m[1].to_string());
        }
    }
    // "Morning Star 03": a trailing number that's the book's number in its series.
    let m = re!(r"^(.+?)\s+0*([0-9]{1,3})$").captures(t)?;
    (no.is_some() && fits(&m[2]) && re!(r"\p{L}").is_match(&m[1])).then(|| m[1].to_string())
}

/// The tidied title of a book, if tidying would change it. A book whose title
/// you've edited yourself is left alone.
pub fn tidy(book: &Value) -> Option<String> {
    let from = text(book, "title");
    if from.is_empty() || book["titleEdited"] == true {
        return None;
    }
    let mut title = strip_clutter(from);
    let name = text(book, "series");
    if !name.is_empty() {
        let no = series::split(name).1.or_else(|| number(&book["seriesIndex"]));
        if let Some(t) = without_known_series(&title, &series::key(name), no) {
            if !t.trim().is_empty() {
                title = t.trim().to_string();
            }
        }
    }
    (title != from).then_some(title)
}

/// What tidying would change across the library: [{ id, from, title }]
pub fn plan(books: &[Value]) -> Vec<Value> {
    books.iter().filter_map(|b| tidy(b).map(|title| json!({ "id": b["id"], "from": b["title"], "title": title }))).collect()
}

/// Puts a tidied title onto a book; the original is kept.
pub fn apply(book: &mut Value, title: String) {
    if !title.is_empty() && title != text(book, "title") {
        if text(book, "originalTitle").is_empty() {
            book["originalTitle"] = book["title"].clone();
        }
        book["title"] = title.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tidied(title: &str, series: &str, no: Option<i32>) -> Option<String> {
        tidy(&json!({ "id": "b", "title": title, "series": series, "seriesIndex": no }))
    }

    #[test]
    fn takes_off_isbns_and_kindle_tags() {
        assert_eq!(tidied("Rhythm of War (9781429952040)", "", None).unwrap(), "Rhythm of War");
        assert_eq!(tidied("Dune [Kindle Edition]", "", None).unwrap(), "Dune");
        assert_eq!(tidied("Dune 9780441013593", "", None).unwrap(), "Dune");
    }

    #[test]
    fn takes_off_a_series_only_when_it_matches_the_books_own() {
        assert_eq!(tidied("Farseer 01 - Assassin’s Apprentice", "Farseer", Some(1)).unwrap(), "Assassin’s Apprentice");
        assert_eq!(tidied("Assassin’s Apprentice (Farseer #1)", "Farseer", Some(1)).unwrap(), "Assassin’s Apprentice");
        assert_eq!(tidied("Morning Star 03", "Red Rising Trilogy", Some(3)).unwrap(), "Morning Star");
        assert_eq!(tidied("Morning Star 03", "Red Rising Trilogy", Some(2)), None);
        assert_eq!(tidied("Farseer 01 - Assassin’s Apprentice", "Tawny Man", Some(1)), None);
    }

    #[test]
    fn never_touches_titles_whose_numbers_are_part_of_them() {
        for t in ["1984", "Catch-22", "Fahrenheit 451", "Words of Radiance (Stormlight Archive, The)"] {
            assert_eq!(tidied(t, "", None), None, "{t}");
        }
        assert_eq!(tidied("2001: A Space Odyssey", "Space Odyssey", Some(1)), None);
    }

    #[test]
    fn a_series_named_in_a_title_is_left_there() {
        for t in ["Leviathan Falls (The Expanse Book 9)", "The Kingkiller #01 - The Name of the Wind", "The Bound and the Broken 2 : Of Darkness and Light"] {
            assert_eq!(tidied(t, "", None), None, "{t}");
        }
    }

    #[test]
    fn a_title_you_edited_yourself_is_left_alone() {
        assert_eq!(tidy(&json!({ "id": "b", "title": "Rhythm of War (9781429952040)", "titleEdited": true })), None);
    }
}
