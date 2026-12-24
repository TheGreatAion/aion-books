//! Author names as people write them: "Brandon Sanderson", not "Sanderson,
//! Brandon" (the catalog order some files use). Turned round only when it's
//! clearly "Surname, Given names", never a list of several authors.
use crate::text::{re, squash, unaccent};

const PARTICLES: &[&str] = &[
    "le", "la", "de", "du", "del", "della", "di", "da", "van", "von", "der", "den", "ter", "st.", "saint", "mac", "al", "el", "bin", "ibn",
];

pub fn natural_author(name: &str) -> String {
    let a = squash(name);
    let Some(m) = re!(r"^([^,;&]+),\s*([^,;&]+)$").captures(&a) else { return a };
    if re!(r"(?i)(?-u:\b)and(?-u:\b)").is_match(&a) {
        return a;
    }
    let (last, first) = (m[1].trim(), m[2].trim());
    let last_words: Vec<&str> = last.split(' ').collect();
    // "Sanderson", "Le Guin", "van Gogh": a surname, not someone's full name.
    let surname_like = last_words.len() == 1 || (last_words.len() == 2 && PARTICLES.contains(&last_words[0].to_lowercase().as_str()));
    // "Brandon", "Ursula K.", "J. R. R.": given names, and not "Jr." or "PhD".
    let given_like = first.split(' ').count() <= 3 && !re!(r"(?i)^(jr|sr|ii|iii|iv|phd|md)\.?$").is_match(first);
    if surname_like && given_like {
        format!("{first} {last}")
    } else {
        a
    }
}

/// The surname of the first author named, for looking a book up.
pub fn surname_of(name: &str) -> String {
    let natural = natural_author(name);
    let first = re!(r"(?i)\s*(?:,|&|;|(?-u:\b)and(?-u:\b))\s*").split(&natural).next().unwrap_or("");
    let plain = unaccent(first);
    plain
        .split_whitespace()
        .filter(|w| !re!(r"(?i)^(jr|sr|ii|iii|iv)\.?$").is_match(w))
        .last()
        .map(|w| re!(r"[^\p{L}'-]").replace_all(w, "").into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_order_is_turned_round_and_lists_of_authors_are_not() {
        for (from, to) in [
            ("Sanderson, Brandon", "Brandon Sanderson"),
            ("Le Guin, Ursula K.", "Ursula K. Le Guin"),
            ("Tolkien, J. R. R.", "J. R. R. Tolkien"),
            ("Robert Jordan, Brandon Sanderson", "Robert Jordan, Brandon Sanderson"),
            ("Smith, Jr.", "Smith, Jr."),
            ("Homer", "Homer"),
        ] {
            assert_eq!(natural_author(from), to);
        }
    }

    #[test]
    fn the_surname_used_to_look_a_book_up() {
        for (from, to) in [
            ("Sanderson, Brandon", "Sanderson"),
            ("Robert Jordan, Brandon Sanderson", "Jordan"),
            ("Martin Luther King Jr.", "King"),
            ("", ""),
        ] {
            assert_eq!(surname_of(from), to);
        }
    }
}
