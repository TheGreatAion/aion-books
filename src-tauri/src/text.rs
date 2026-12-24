//! Small text helpers shared by the rest of the backend.
use unicode_normalization::UnicodeNormalization;

/// A regular expression compiled once, on first use.
macro_rules! re {
    ($pattern:expr) => {{
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::Regex::new($pattern).expect("a valid pattern"))
    }};
}
pub(crate) use re;

/// Every run of whitespace as one space, with none at the ends.
pub fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Letters without their accents ("Misérables" → "Miserables").
pub fn unaccent(s: &str) -> String {
    s.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect()
}

/// Lowercase and unaccented, for comparing names.
pub fn fold(s: &str) -> String {
    unaccent(&s.to_lowercase())
}

/// The HTML entities that turn up in book descriptions and dictionary entries.
pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        match end.and_then(|e| entity(&rest[1..e]).map(|c| (c, e))) {
            Some((c, e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        _ => {
            let n = name.strip_prefix('#')?;
            let code = match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => n.parse().ok()?,
            };
            return char::from_u32(code).filter(|c| *c != '\0');
        }
    })
}

/// The words of a piece of HTML, on one line. `gap` is what a tag leaves behind.
pub fn strip_html(html: &str, gap: &str) -> String {
    squash(&unescape(&re!(r"<[^>]+>").replace_all(html, gap)))
}

/// Text made safe to put in a web address, as JavaScript's encodeURIComponent does it.
pub fn encode_uri(s: &str) -> String {
    use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
    const KEEP: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~')
        .remove(b'*').remove(b'\'').remove(b'(').remove(b')');
    utf8_percent_encode(s, KEEP).to_string()
}

pub fn decode_uri(s: &str) -> String {
    percent_encoding::percent_decode_str(s).decode_utf8_lossy().into_owned()
}

/// At most `max` characters of a string.
pub fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_become_characters_and_the_rest_is_left_alone() {
        assert_eq!(unescape("Tom &amp; Jerry &#8217;s &#x41; &bogus; & more"), "Tom & Jerry ’s A &bogus; & more");
        assert_eq!(strip_html("<p>One</p><p>Two&nbsp;three</p>", " "), "One Two three");
    }

    #[test]
    fn web_addresses_match_what_the_interface_would_build() {
        assert_eq!(encode_uri("don't (stop) é/&"), "don't%20(stop)%20%C3%A9%2F%26");
    }
}
