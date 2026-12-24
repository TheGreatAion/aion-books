//! Series names, tidied so that different spellings of one series match. The
//! same rules as src/series.js, which groups the books on screen.
use crate::text::{re, unaccent};

/// "Red Rising Trilogy #2" → ("Red Rising Trilogy", Some(2))
pub fn split(raw: &str) -> (String, Option<f64>) {
    let name = raw.trim();
    let number = re!(r"(?i)\s*[,(\[]?\s*(?:#|no\.?\s*|book\s+|vol\.?\s*|volume\s+|part\s+)([0-9]+(?:\.[0-9]+)?)\s*[)\]]?\s*$");
    match number.captures(name) {
        Some(m) if m.get(0).unwrap().start() > 0 => (name[..m.get(0).unwrap().start()].trim().to_string(), m[1].parse().ok()),
        _ => (name.to_string(), None),
    }
}

/// The form two spellings of one series have in common.
pub fn key(raw: &str) -> String {
    let name = unaccent(&split(raw).0).to_lowercase().replace('&', " and ").replace(['\'', '’'], "");
    let plain = re!(r"[^a-z0-9]+").replace_all(&name, " ").trim().to_string();
    let mut k = re!(r"^(the|a|an)\s+").replace(&plain, "").into_owned();
    for _ in 0..2 {
        let shorter = re!(r"\s+(series|trilogy|duology|quartet|saga|cycle|sequence|novels|books)$").replace(&k, "").into_owned();
        if shorter == k || shorter.len() < 3 {
            break;
        }
        k = shorter;
    }
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_in_the_name_is_the_books_number() {
        assert_eq!(split("The Dark Tower, Book 4"), ("The Dark Tower".into(), Some(4.0)));
        assert_eq!(split("Discworld (Vol. 12)"), ("Discworld".into(), Some(12.0)));
        assert_eq!(split("Catch-22"), ("Catch-22".into(), None));
    }

    #[test]
    fn spelling_punctuation_and_trilogy_dont_split_a_series() {
        assert_eq!(key("Jonathan Strange & Mr. Norrell"), key("Jonathan Strange and Mr Norrell"));
        assert_eq!(key("The Sprawl Trilogy"), key("Sprawl"));
        assert_eq!(key("Les Misérables"), key("Les Miserables"));
        assert_ne!(key("The Series"), "");
    }
}
