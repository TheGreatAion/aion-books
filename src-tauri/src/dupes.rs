//! Two copies of one book: the same title (give or take a subtitle, brackets,
//! a leading "The" and punctuation) by the same author. Used to ask, when books
//! are added, whether a new one is one you already have.
use crate::authors::surname_of;
use crate::text::{re, unaccent};

fn title_key(raw: &str) -> String {
    let t = unaccent(raw);
    let t = re!(r"\s*[(\[][^)\]]*[)\]]\s*").replace_all(&t, " ");
    let t = re!(r"\s*:\s+").split(&t).next().unwrap_or("").to_lowercase().replace('&', " and ").replace(['\'', '’'], "");
    let t = re!(r"[^a-z0-9]+").replace_all(&t, " ").trim().to_string();
    re!(r"^(the|a|an)\s+").replace(&t, "").into_owned()
}

/// What two copies of a book have in common, or None for a book without a title to go on.
pub fn dup_key(title: &str, author: &str) -> Option<String> {
    let t = title_key(title);
    (!t.is_empty()).then(|| format!("{t}|{}", surname_of(author).to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::dup_key as k;

    #[test]
    fn a_copy_has_the_same_title_give_or_take_an_edition_by_the_same_author() {
        assert_eq!(
            k("Harry Potter and the Philosopher’s Stone: Illustrated [Kindle in Motion]", "J.K. Rowling"),
            k("Harry Potter and the Philosopher's Stone", "Rowling, J.K.")
        );
        assert_eq!(k("The Hobbit", "J.R.R. Tolkien"), k("Hobbit (Illustrated)", "J. R. R. Tolkien"));
        assert_ne!(k("Dune", "Frank Herbert"), k("Dune Messiah", "Frank Herbert"));
        assert_ne!(k("Ruin", "John Gwynne"), k("Ruin", "Someone Else"));
    }
}
