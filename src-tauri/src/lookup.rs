//! Looking things up online, only ever when the reader asks: words in the
//! dictionary, and "Who is this?" on Wikipedia, behind a warning that it may
//! hold spoilers.
use crate::text::{clip, encode_uri, fold, re, strip_html};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const USER_AGENT: &str = "AionBooks/1.0 (desktop e-book reader; github.com/TheGreatAion/aion-books)";

pub fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| reqwest::Client::builder().user_agent(USER_AGENT).connect_timeout(Duration::from_secs(15)).build().expect("a web client"))
}

enum Answer {
    Found(Value),
    Missing,
    TooMany,
    Refused,
}

/// Asks a web service for JSON. An error means it couldn't be reached.
async fn ask(url: &str, seconds: u64) -> Result<Answer, reqwest::Error> {
    let res = client().get(url).timeout(Duration::from_secs(seconds)).send().await?;
    Ok(match res.status().as_u16() {
        200..=299 => Answer::Found(res.json().await?),
        404 => Answer::Missing,
        429 => Answer::TooMany,
        _ => Answer::Refused,
    })
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn plain(v: &Value) -> String {
    strip_html(v.as_str().unwrap_or(""), "")
}

// ---------- dictionary ----------

/// A word's meanings. Wiktionary first, then the Free Dictionary API.
pub async fn define(word: &str) -> Value {
    let w = clip(&word.trim().to_lowercase(), 60);
    if w.is_empty() {
        return json!({ "error": "Nothing to look up" });
    }
    match ask(&format!("https://en.wiktionary.org/api/rest_v1/page/definition/{}", encode_uri(&w)), 7).await {
        Ok(Answer::Missing) => return json!({ "word": w, "entries": [] }),
        Ok(Answer::Found(data)) => return from_wiktionary(&w, &data),
        _ => {} // fall through to the second source
    }
    match ask(&format!("https://api.dictionaryapi.dev/api/v2/entries/en/{}", encode_uri(&w)), 5).await {
        Ok(Answer::Missing) => json!({ "word": w, "entries": [] }),
        Ok(Answer::Found(data)) => from_free_dictionary(&w, &data),
        Ok(_) => json!({ "error": "The dictionary isn’t answering right now" }),
        Err(_) => json!({ "error": "Couldn’t reach the dictionary" }),
    }
}

fn from_wiktionary(w: &str, data: &Value) -> Value {
    let meanings: Vec<Value> = list(&data["en"])
        .iter()
        .take(3)
        .filter_map(|m| {
            let defs: Vec<Value> = list(&m["definitions"])
                .iter()
                .filter(|d| !plain(&d["definition"]).is_empty())
                .take(2)
                .map(|d| {
                    let parsed = plain(&d["parsedExamples"][0]["example"]);
                    json!({ "text": plain(&d["definition"]), "example": if parsed.is_empty() { plain(&d["examples"][0]) } else { parsed } })
                })
                .collect();
            (!defs.is_empty()).then(|| json!({ "part": m["partOfSpeech"], "defs": defs }))
        })
        .collect();
    let entries = if meanings.is_empty() { json!([]) } else { json!([{ "word": w, "phonetic": "", "meanings": meanings }]) };
    json!({ "word": w, "entries": entries })
}

fn from_free_dictionary(w: &str, data: &Value) -> Value {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let entries: Vec<Value> = list(data)
        .iter()
        .take(1)
        .map(|e| {
            let phonetic = std::iter::once(text(&e["phonetic"])).chain(list(&e["phonetics"]).iter().map(|p| text(&p["text"]))).find(|p| !p.is_empty());
            let meaning = |m: &Value| {
                let defs: Vec<Value> =
                    list(&m["definitions"]).iter().take(2).map(|d| json!({ "text": text(&d["definition"]), "example": text(&d["example"]) })).collect();
                json!({ "part": m["partOfSpeech"], "defs": defs })
            };
            json!({
                "word": e["word"],
                "phonetic": phonetic.unwrap_or_default(),
                "meanings": list(&e["meanings"]).iter().take(3).map(meaning).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "word": w, "entries": entries })
}

// ---------- Wikipedia ----------

pub fn is_wikipedia_url(url: &str) -> bool {
    url.starts_with("https://en.wikipedia.org/wiki/")
}

fn api(query: &str) -> String {
    format!("https://en.wikipedia.org/w/api.php?format=json&formatversion=2&{query}")
}
fn page_url(title: &str, anchor: &str) -> String {
    let anchor = if anchor.is_empty() { String::new() } else { format!("#{}", encode_uri(anchor)) };
    format!("https://en.wikipedia.org/wiki/{}{anchor}", encode_uri(&title.replace(' ', "_")))
}

/// "Mistborn: The Final Empire [Kindle Edition] (Mistborn, Book 1)" → "mistborn: the final empire"
fn short_title(t: &str) -> String {
    fold(re!(r"\s*[\[(][^\])]*[\])]").replace_all(t, "").trim())
}

/// The words of some article HTML, without its styles, scripts and footnote marks.
fn article_text(html: &str) -> String {
    let html = re!(r"(?is)<style[^>]*>.*?</style>|<script[^>]*>.*?</script>|<sup[^>]*>.*?</sup>").replace_all(html, "");
    crate::text::squash(&re!(r"\[[0-9]+\]").replace_all(&strip_html(&html, ""), ""))
}

struct Section {
    heading: String,
    level: u8,
    anchor: String,
    html: String,
}

fn split_sections(html: &str) -> Vec<Section> {
    let mut cuts: Vec<usize> = re!(r#"(?i)<div class="mw-heading|<h[234][\s>]"#).find_iter(html).map(|m| m.start()).collect();
    if cuts.first() != Some(&0) {
        cuts.insert(0, 0);
    }
    cuts.push(html.len());
    cuts.windows(2)
        .map(|w| {
            let part = &html[w[0]..w[1]];
            let h = re!(r"(?is)<h([234])([^>]*)>(.*?)</h[234]>").captures(part);
            Section {
                heading: h.as_ref().map_or(String::new(), |h| article_text(&h[3])),
                level: h.as_ref().and_then(|h| h[1].parse().ok()).unwrap_or(1),
                anchor: h.as_ref().and_then(|h| Some(re!(r#"id="([^"]*)""#).captures(&h[2])?[1].to_string())).unwrap_or_default(),
                html: part.to_string(),
            }
        })
        .collect()
}

/// Whether every word of a name is in some text.
fn names(text: &str, name: &str) -> bool {
    let text = fold(text);
    fold(name).split_whitespace().all(|w| text.contains(w))
}

/// The paragraph or list item of some article HTML about a name: one that opens
/// with it (the character's own) before one that only mentions it.
fn entry_naming(html: &str, name: &str) -> Option<String> {
    let mut found: Vec<String> = re!(r"(?is)<li[^>]*>(.*?)</li>|<p[^>]*>(.*?)</p>|<dd[^>]*>(.*?)</dd>")
        .captures_iter(html)
        .filter_map(|m| (1..=3).find_map(|i| m.get(i)).map(|t| article_text(t.as_str())))
        .filter(|t| t.chars().count() > 20 && names(t, name))
        .collect();
    let own = found.iter().position(|t| names(&clip(t, 50), name)).unwrap_or(0);
    (!found.is_empty()).then(|| found.swap_remove(own))
}

fn shorten(t: &str, max: usize) -> String {
    if t.chars().count() <= max {
        return t.to_string();
    }
    format!("{}…", re!(r"\s+\S*$").replace(&clip(t, max - 20), ""))
}

/// A character's entry in a "List of … characters" page, or in the "Characters"
/// part of a book's article (never its plot summary).
fn from_article(html: &str, title: &str, name: &str, list_page: bool) -> Option<Value> {
    let secs = split_sections(html);
    // In a list of characters, the character often has a heading of their own.
    if list_page {
        if let Some(own) = secs.iter().find(|s| !s.heading.is_empty() && names(&s.heading, name)) {
            let paras: Vec<String> = re!(r"(?is)<p[^>]*>(.*?)</p>")
                .captures_iter(&own.html)
                .map(|m| article_text(&m[1]))
                .filter(|t| t.chars().count() > 30)
                .take(2)
                .collect();
            if !paras.is_empty() {
                let extract = shorten(&paras.join("\n\n"), 1400);
                return Some(json!({ "title": own.heading, "description": title, "extract": extract, "url": page_url(title, &own.anchor) }));
            }
        }
    }
    // Otherwise, the item that names them in a characters section (and its subsections).
    let pool: Vec<&Section> = if list_page {
        secs.iter().collect()
    } else {
        let i = secs.iter().position(|s| re!(r"(?i)\b(characters?|cast|protagonists)\b").is_match(&s.heading))?;
        // The bare wrapper Wikipedia puts around each heading isn't a section of its own.
        let inside = |s: &&Section| s.level > secs[i].level || s.heading.is_empty();
        std::iter::once(&secs[i]).chain(secs[i + 1..].iter().take_while(inside)).collect()
    };
    pool.iter().find_map(|s| {
        let entry = entry_naming(&s.html, name)?;
        let from = format!("From “{title}” on Wikipedia");
        Some(json!({ "title": name, "description": from, "extract": shorten(&entry, 900), "url": page_url(title, &s.anchor) }))
    })
}

enum Trouble {
    TooMany,
    NoAnswer,
    Unreachable,
}

/// JSON from Wikipedia, or null when it has nothing at that address.
async fn wiki(url: &str) -> Result<Value, Trouble> {
    match ask(url, 8).await {
        Ok(Answer::Found(v)) => readable(v),
        Ok(Answer::Missing) => Ok(Value::Null),
        Ok(Answer::TooMany) => Err(Trouble::TooMany),
        Ok(Answer::Refused) => Err(Trouble::NoAnswer),
        Err(_) => Err(Trouble::Unreachable),
    }
}
/// Wikipedia can also answer with an error inside an ordinary reply. Only "no
/// such page" means there's nothing there; for the rest it's worth asking again.
fn readable(v: Value) -> Result<Value, Trouble> {
    match v["error"]["code"].as_str() {
        None => Ok(v),
        Some("missingtitle") => Ok(Value::Null),
        Some("ratelimited") => Err(Trouble::TooMany),
        Some(_) => Err(Trouble::NoAnswer),
    }
}

async fn article(title: &str) -> Result<String, Trouble> {
    let data = wiki(&api(&format!("action=parse&prop=text&disableeditsection=1&redirects=1&page={}", encode_uri(title)))).await?;
    Ok(data["parse"]["text"].as_str().unwrap_or("").to_string())
}

/// What Wikipedia says about a character:
///   1. their own article, if they have one;
///   2. their entry in a "List of … characters" page;
///   3. their entry in the "Characters" part of the book's (or series') article,
///      the article about the book you're reading first.
pub async fn character(name: &str, series: &str, title: &str) -> Value {
    // Answers for this session, so asking twice doesn't ask Wikipedia twice.
    static ASKED: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    let asked = ASKED.get_or_init(Default::default);
    let n = clip(name.trim(), 80);
    if n.is_empty() {
        return json!({ "none": true });
    }
    let key = format!("{}|{}|{}", fold(&n), fold(series), fold(title));
    if let Some(v) = asked.lock().unwrap().get(&key) {
        return v.clone();
    }
    match find_character(&n, series, title).await {
        Ok(v) => {
            asked.lock().unwrap().insert(key, v.clone());
            v
        }
        Err(Trouble::NoAnswer) => json!({ "error": "Wikipedia isn’t answering right now" }),
        Err(Trouble::TooMany) => json!({ "error": "Wikipedia asked for a pause. Try again in a minute." }),
        Err(Trouble::Unreachable) => json!({ "error": "Couldn’t reach Wikipedia" }),
    }
}

async fn find_character(n: &str, series: &str, title: &str) -> Result<Value, Trouble> {
    let about = if series.is_empty() { short_title(title) } else { series.to_string() };
    let q = format!("\"{n}\" {}", clip(&about, 120));
    let data = wiki(&api(&format!("action=query&list=search&srlimit=8&srsearch={}", encode_uri(q.trim())))).await?;
    if !data["query"]["search"].is_array() {
        return Err(Trouble::NoAnswer);
    }
    let hits: Vec<&str> = list(&data["query"]["search"]).iter().filter_map(|h| h["title"].as_str()).collect();

    let own = hits.iter().find(|t| fold(t).starts_with(&fold(n)));
    if let Some(own) = own {
        let d = wiki(&format!("https://en.wikipedia.org/api/rest_v1/page/summary/{}", encode_uri(&own.replace(' ', "_")))).await?;
        if d["type"] != "disambiguation" && d["extract"].as_str().is_some_and(|e| !e.is_empty()) {
            let description = d["description"].as_str().unwrap_or("");
            return Ok(json!({ "title": d["title"], "description": description, "extract": d["extract"], "url": d["content_urls"]["desktop"]["page"] }));
        }
    }
    let cast = hits.iter().find(|t| re!(r"(?i)\bcharacters\b").is_match(t));
    if let Some(cast) = cast {
        if let Some(found) = from_article(&article(cast).await?, cast, n, true) {
            return Ok(found);
        }
    }
    // The article about this very book first: later books' articles give more away.
    let book = short_title(title);
    let book = book.rsplit(':').next().unwrap_or("").trim();
    let mut articles: Vec<&&str> = hits.iter().filter(|t| Some(t) != cast.as_ref() && Some(t) != own.as_ref()).collect();
    articles.sort_by_key(|t| book.is_empty() || !fold(t).contains(book));
    for a in articles.into_iter().take(3) {
        if let Some(found) = from_article(&article(a).await?, a, n, false) {
            return Ok(found);
        }
    }
    Ok(json!({ "none": true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOVEL: &str = r#"<p>Mat Cauthon is in the introduction, which is not about characters.</p>
        <div class="mw-heading mw-heading2"><h2 id="Plot">Plot</h2></div><p>Mat Cauthon does something you haven't read yet.</p>
        <div class="mw-heading mw-heading2"><h2 id="Main_characters">Main <i>characters</i></h2></div>
        <ul><li>Rand, a shepherd from the same village in the west, and a friend of Mat Cauthon.</li>
        <li><b>Mat Cauthon</b><sup>[1]</sup>, a gambler &amp; a farmer’s son.<style>.x{}</style></li></ul>
        <div class="mw-heading mw-heading2"><h2 id="Reception">Reception</h2></div><p>Critics liked Perrin Aybara a great deal.</p>"#;

    #[test]
    fn a_character_is_found_in_the_characters_section_never_the_plot() {
        let found = from_article(NOVEL, "The Novel", "Mat Cauthon", false).unwrap();
        assert_eq!(found["extract"], "Mat Cauthon, a gambler & a farmer’s son.");
        assert_eq!(found["url"], "https://en.wikipedia.org/wiki/The_Novel#Main_characters");
        assert!(from_article(NOVEL, "The Novel", "Perrin Aybara", false).is_none());
    }

    #[test]
    fn a_list_of_characters_has_a_heading_for_each() {
        let html = r#"<h3 id="Mat">Matrim Cauthon</h3><p>A gambler from the Two Rivers, and rather lucky.</p><h3>Perrin</h3><p>A blacksmith.</p>"#;
        let found = from_article(html, "List of characters", "Cauthon", true).unwrap();
        assert_eq!((found["title"].as_str(), found["extract"].as_str()), (Some("Matrim Cauthon"), Some("A gambler from the Two Rivers, and rather lucky.")));
    }

    #[test]
    fn definitions_come_out_as_plain_text() {
        let data = json!({ "en": [
            { "partOfSpeech": "Noun", "definitions": [{ "definition": "" }, { "definition": "A <a href='x'>fruit</a> tree.", "parsedExamples": [{ "example": "<b>Pear</b> trees" }] }] },
            { "partOfSpeech": "Verb", "definitions": [] },
        ] });
        let entry = &from_wiktionary("pear", &data)["entries"][0];
        assert_eq!(entry["meanings"], json!([{ "part": "Noun", "defs": [{ "text": "A fruit tree.", "example": "Pear trees" }] }]));
    }

    #[test]
    fn long_entries_are_cut_between_words() {
        let t = shorten(&"word ".repeat(300), 900);
        assert!(t.ends_with("word…") && t.chars().count() < 900);
    }

    #[test]
    fn a_refusal_is_never_taken_for_no_such_page() {
        assert!(matches!(readable(json!({ "error": { "code": "ratelimited" } })), Err(Trouble::TooMany)));
        assert!(matches!(readable(json!({ "error": { "code": "internal_api_error" } })), Err(Trouble::NoAnswer)));
        assert!(matches!(readable(json!({ "error": { "code": "missingtitle" } })), Ok(Value::Null)));
        assert!(matches!(readable(json!({ "query": {} })), Ok(v) if v["query"].is_object()));
    }
}
