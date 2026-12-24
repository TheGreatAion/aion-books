//! The bundled typefaces, and reading the name, weight and style of fonts you add.
use crate::formats::dot_ext;
use crate::text::re;
use std::io::Read;
use std::path::Path;

/// Where the window loads fonts and covers from (see protocol.rs).
pub const ASSETS: &str = "http://aion.localhost";

struct Face {
    family: &'static str,
    file: &'static str,
    weight: u16,
    style: &'static str,
    bytes: &'static [u8],
}

macro_rules! face {
    ($family:literal, $pkg:literal, $weight:literal, $style:literal) => {
        Face {
            family: $family,
            file: concat!($pkg, "-latin-", $weight, "-", $style, ".woff2"),
            weight: $weight,
            style: $style,
            bytes: include_bytes!(concat!("../../node_modules/@fontsource/", $pkg, "/files/", $pkg, "-latin-", $weight, "-", $style, ".woff2")),
        }
    };
}

static BUNDLED: &[Face] = &[
    face!("IM Fell English", "im-fell-english", 400, "normal"),
    face!("IM Fell English", "im-fell-english", 400, "italic"),
    face!("EB Garamond", "eb-garamond", 400, "normal"),
    face!("EB Garamond", "eb-garamond", 500, "normal"),
    face!("EB Garamond", "eb-garamond", 600, "normal"),
    face!("EB Garamond", "eb-garamond", 400, "italic"),
    face!("Literata", "literata", 400, "normal"),
    face!("Literata", "literata", 600, "normal"),
    face!("Literata", "literata", 400, "italic"),
    face!("Lora", "lora", 400, "normal"),
    face!("Lora", "lora", 600, "normal"),
    face!("Lora", "lora", 400, "italic"),
];

/// The app window and every book page share one copy of each font, instead of
/// each chapter carrying the files inline in its stylesheet.
pub fn bundled_css() -> String {
    let rule = |f: &Face| {
        format!(
            "@font-face{{font-family:'{}';font-style:{};font-weight:{};font-display:swap;src:url({ASSETS}/font/app/{}) format('woff2');}}",
            f.family, f.style, f.weight, f.file
        )
    };
    BUNDLED.iter().map(rule).collect::<Vec<_>>().join("\n")
}

pub fn bundled_file(name: &str) -> Option<&'static [u8]> {
    BUNDLED.iter().find(|f| f.file == name).map(|f| f.bytes)
}

pub fn is_bundled_family(family: &str) -> bool {
    BUNDLED.iter().any(|f| f.family == family)
}

/// A font file's CSS format name and MIME type, by extension (".ttf").
pub fn font_format(ext: &str) -> Option<(&'static str, &'static str)> {
    Some(match ext {
        ".ttf" => ("truetype", "font/ttf"),
        ".otf" => ("opentype", "font/otf"),
        ".woff" => ("woff", "font/woff"),
        ".woff2" => ("woff2", "font/woff2"),
        _ => return None,
    })
}

#[derive(Debug, PartialEq)]
pub struct FontInfo {
    pub family: String,
    pub weight: u16,
    pub style: &'static str,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// One table of a TTF, OTF or WOFF file.
fn table(buf: &[u8], tag: &[u8; 4]) -> Option<Vec<u8>> {
    if buf.starts_with(b"wOFF") {
        for i in 0..u16_at(buf, 12)? as usize {
            let o = 44 + i * 20;
            if buf.get(o..o + 4)? == tag {
                let (off, packed, size) = (u32_at(buf, o + 4)?, u32_at(buf, o + 8)?, u32_at(buf, o + 12)?);
                let raw = buf.get(off..off.checked_add(packed)?)?;
                if packed >= size {
                    return Some(raw.to_vec());
                }
                let mut out = Vec::new();
                flate2::read::ZlibDecoder::new(raw).take(size as u64).read_to_end(&mut out).ok()?;
                return Some(out);
            }
        }
        return None;
    }
    for i in 0..u16_at(buf, 4)? as usize {
        let o = 12 + i * 16;
        if buf.get(o..o + 4)? == tag {
            let off = u32_at(buf, o + 8)?;
            return Some(buf.get(off..off.checked_add(u32_at(buf, o + 12)?)?)?.to_vec());
        }
    }
    None
}

/// An entry of the font's name table: 1/16 is the family, 2/17 the style.
/// English names for Windows are preferred, then any Unicode one.
fn name(t: &[u8], id: u16) -> Option<String> {
    let strings = u16_at(t, 4)? as usize;
    let mut best: Option<(u8, String)> = None;
    for i in 0..u16_at(t, 2)? as usize {
        let o = 6 + i * 12;
        if u16_at(t, o + 6)? != id {
            continue;
        }
        let (platform, lang) = (u16_at(t, o)?, u16_at(t, o + 4)?);
        let at = strings + u16_at(t, o + 10)? as usize;
        let raw = t.get(at..at + u16_at(t, o + 8)? as usize)?;
        let (score, s) = match platform {
            0 | 3 => {
                let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                (if platform == 3 && lang == 0x409 { 3 } else { 2 }, String::from_utf16_lossy(&units))
            }
            1 => (1, raw.iter().map(|b| *b as char).collect()),
            _ => continue,
        };
        let s = s.replace('\0', "").trim().to_string();
        if !s.is_empty() && best.as_ref().is_none_or(|(b, _)| *b < score) {
            best = Some((score, s));
        }
    }
    best.map(|(_, s)| s)
}

fn guess_weight(s: &str) -> u16 {
    let s = s.to_lowercase().replace(' ', "");
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    match () {
        _ if has(&["thin", "hairline"]) => 100,
        _ if has(&["extralight", "ultralight"]) => 200,
        _ if has(&["semibold", "demibold"]) => 600,
        _ if has(&["extrabold", "ultrabold"]) => 800,
        _ if has(&["black", "heavy"]) => 900,
        _ if has(&["light"]) => 300,
        _ if has(&["medium"]) => 500,
        _ if has(&["bold"]) => 700,
        _ => 400,
    }
}

fn style_in(s: &str) -> &'static str {
    if re!(r"(?i)italic|oblique").is_match(s) {
        "italic"
    } else {
        "normal"
    }
}

fn from_file_name(file: &Path) -> FontInfo {
    let base = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let weight = re!(r"(?:^|[-_ ])([1-9]00)(?:[-_ ]|$)").captures(&base).and_then(|m| m[1].parse().ok()).unwrap_or_else(|| guess_weight(&base));
    let spaced = re!(r"([a-z])([A-Z])").replace_all(&base, "${1} ${2}");
    let not_family = re!(
        r"(?i)^(semi|demi|extra|ultra|thin|hairline|extralight|ultralight|light|regular|book|normal|medium|semibold|demibold|bold|extrabold|ultrabold|black|heavy|italic|oblique|[1-9]00|latin|ext|cyrillic|greek|vietnamese|variable|vf)$"
    );
    let words: Vec<String> = re!(r"[-_ ]+")
        .split(&spaced)
        .filter(|w| !w.is_empty() && !not_family.is_match(w))
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(first) if w == w.to_lowercase() => first.to_uppercase().chain(c).collect(),
                _ => w.to_string(),
            }
        })
        .collect();
    FontInfo { family: if words.is_empty() { base.clone() } else { words.join(" ") }, weight, style: style_in(&base) }
}

/// A font's family, weight and style from its own tables. WOFF2 tables are
/// transformed, so for those (and anything unreadable) the file name has to do.
pub fn font_info(buf: &[u8], file: &Path) -> FontInfo {
    if buf.starts_with(b"wOF2") {
        return from_file_name(file);
    }
    let read = || -> Option<FontInfo> {
        let names = table(buf, b"name")?;
        let family = name(&names, 16).or_else(|| name(&names, 1))?;
        let sub = name(&names, 17).or_else(|| name(&names, 2)).unwrap_or_default();
        let (mut weight, mut style) = (guess_weight(&sub), style_in(&sub));
        if let Some(os2) = table(buf, b"OS/2").filter(|t| t.len() >= 64) {
            if let Some(w) = u16_at(&os2, 4).filter(|w| (100..=1000).contains(w)) {
                weight = w;
            }
            if u16_at(&os2, 62)? & 1 == 1 {
                style = "italic";
            }
        }
        Some(FontInfo { family, weight, style })
    };
    read().unwrap_or_else(|| from_file_name(file))
}

/// Whether a file name is one of the kinds of font AionBooks can use.
pub fn is_font(file: &Path) -> bool {
    font_format(&dot_ext(file)).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn bundled(path: &str) -> FontInfo {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../node_modules/@fontsource").join(path);
        font_info(&std::fs::read(&file).unwrap(), &file)
    }

    #[test]
    fn reads_family_weight_and_style_from_a_woff_file() {
        assert_eq!(bundled("lora/files/lora-latin-700-normal.woff"), FontInfo { family: "Lora".into(), weight: 700, style: "normal" });
        let garamond = bundled("eb-garamond/files/eb-garamond-latin-400-italic.woff");
        assert!(garamond.family.contains("EB Garamond"));
        assert_eq!((garamond.weight, garamond.style), (400, "italic"));
    }

    #[test]
    fn falls_back_to_the_file_name() {
        assert_eq!(bundled("lora/files/lora-latin-400-italic.woff2"), FontInfo { family: "Lora".into(), weight: 400, style: "italic" });
        assert_eq!(
            font_info(b"not a real font", Path::new("C:/fonts/Hoefler_Text-SemiBold-Italic.ttf")),
            FontInfo { family: "Hoefler Text".into(), weight: 600, style: "italic" }
        );
    }

    #[test]
    fn every_bundled_font_is_a_woff2_file_with_a_rule() {
        let css = bundled_css();
        for f in BUNDLED {
            assert!(f.bytes.starts_with(b"wOF2"), "{}", f.file);
            assert!(css.contains(f.file));
        }
    }
}
