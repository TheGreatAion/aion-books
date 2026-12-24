//! Reads title/author/description/cover out of an EPUB without rendering it.
use crate::text::{decode_uri, re, strip_html, unescape};
use quick_xml::events::{BytesStart, Event};
use std::io::{Cursor, Read};

#[derive(Default, Debug)]
pub struct Meta {
    pub title: String,
    pub author: String,
    pub description: String,
    pub publisher: String,
    pub language: String,
    pub published: String,
    pub subjects: Vec<String>,
    pub series: String,
    pub series_index: Option<f64>,
    pub cover: Option<Cover>,
}

#[derive(Debug)]
pub struct Cover {
    pub data: Vec<u8>,
    /// With its dot: ".jpg"
    pub ext: String,
}

/// One XML element. Namespace prefixes are dropped: "dc:title" is "title".
#[derive(Default, Debug)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |n| n.name == name)
    }
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|n| n.name == name)
    }
    fn attr(&self, name: &str) -> &str {
        self.attrs.iter().find(|(k, _)| k == name).map_or("", |(_, v)| v)
    }
    /// The text of the first element of that name, or "".
    fn text_of(&self, name: &str) -> &str {
        self.child(name).map_or("", |n| n.text.trim())
    }
}

fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or_default().to_string()
}

/// Reads XML the forgiving way: real books have stray and unclosed tags.
fn parse_xml(xml: &str) -> Node {
    let mut reader = quick_xml::Reader::from_str(xml.trim_start_matches('\u{feff}'));
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;
    let open = |e: &BytesStart| Node {
        name: local(e.name().as_ref()),
        attrs: e
            .html_attributes()
            .with_checks(false)
            .flatten()
            .map(|a| (local(a.key.as_ref()), unescape(&a.value)))
            .collect(),
        ..Node::default()
    };
    let mut stack = vec![Node::default()];
    /// Ends the innermost element. One that was never closed didn't mean to
    /// hold what follows it, so that goes beside it instead.
    fn close(stack: &mut Vec<Node>, properly: bool) {
        let mut done = stack.pop().unwrap();
        let after = if properly { Vec::new() } else { std::mem::take(&mut done.children) };
        let parent = &mut stack.last_mut().unwrap().children;
        parent.push(done);
        parent.extend(after);
    }
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => stack.push(open(&e)),
            Ok(Event::Empty(e)) => stack.last_mut().unwrap().children.push(open(&e)),
            Ok(Event::End(e)) => {
                let name = local(e.name().as_ref());
                // An end tag that nothing opened is skipped.
                if let Some(at) = stack.iter().rposition(|n| n.name == name).filter(|at| *at > 0) {
                    while stack.len() > at + 1 {
                        close(&mut stack, false);
                    }
                    close(&mut stack, true);
                }
            }
            Ok(Event::Text(t)) => stack.last_mut().unwrap().text.push_str(&unescape(&t)),
            Ok(Event::CData(t)) => stack.last_mut().unwrap().text.push_str(&t),
            Ok(Event::GeneralRef(r)) => stack.last_mut().unwrap().text.push_str(&unescape(&format!("&{};", &*r))),
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    while stack.len() > 1 {
        close(&mut stack, false);
    }
    stack.pop().unwrap()
}

/// Where a file named in the package document sits in the zip.
fn resolve_href(opf_path: &str, href: &str) -> String {
    let href = decode_uri(href.split('#').next().unwrap_or(""));
    let mut parts: Vec<&str> = opf_path.split('/').collect();
    parts.pop();
    for p in href.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

fn read(zip: &mut Zip, name: &str) -> Option<Vec<u8>> {
    let mut f = zip.by_name(name).ok()?;
    let mut out = Vec::new();
    f.read_to_end(&mut out).ok()?;
    Some(out)
}

fn read_xml(zip: &mut Zip, name: &str) -> Option<Node> {
    read(zip, name).map(|b| parse_xml(&String::from_utf8_lossy(&b)))
}

pub fn read_epub_meta(bytes: &[u8]) -> Result<Meta, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "Not a valid EPUB (the file can’t be opened)")?;

    let container = read_xml(&mut zip, "META-INF/container.xml").ok_or("Not a valid EPUB (missing container.xml)")?;
    let opf_path = container
        .child("container")
        .and_then(|c| c.child("rootfiles"))
        .and_then(|r| r.child("rootfile"))
        .map(|r| r.attr("full-path").to_string())
        .unwrap_or_default();
    let opf = read_xml(&mut zip, &opf_path).ok_or("Not a valid EPUB (missing package file)")?;

    let none = Node::default();
    let pkg = opf.child("package").unwrap_or(&none);
    let md = pkg.child("metadata").unwrap_or(&none);
    let items: Vec<&Node> = pkg.child("manifest").map(|m| m.all("item").collect()).unwrap_or_default();
    let metas: Vec<&Node> = md.all("meta").collect();
    let named = |name: &str| metas.iter().find(|m| m.attr("name") == name);
    let texts = |name: &str| -> Vec<String> { md.all(name).map(|n| n.text.trim().to_string()).filter(|t| !t.is_empty()).collect() };

    // Locate the cover image: EPUB3 property, EPUB2 <meta name="cover">, then heuristics.
    let is_image = |i: &&&Node| i.attr("media-type").contains("image/");
    let cover_item = items
        .iter()
        .find(|i| i.attr("properties").split_whitespace().any(|p| p == "cover-image"))
        .or_else(|| {
            let id = named("cover")?.attr("content");
            items.iter().find(|i| !id.is_empty() && i.attr("id") == id)
        })
        .or_else(|| items.iter().filter(is_image).find(|i| format!("{} {}", i.attr("id"), i.attr("href")).to_lowercase().contains("cover")));
    let cover = cover_item.filter(is_image).and_then(|i| {
        let data = read(&mut zip, &resolve_href(&opf_path, i.attr("href")))?;
        let ext = re!(r"\.[A-Za-z0-9]+$").find(i.attr("href")).map_or(".jpg".into(), |m| m.as_str().to_lowercase());
        Some(Cover { data, ext })
    });

    // Series: Calibre's <meta name="calibre:series">, or EPUB3 belongs-to-collection.
    let mut series = String::new();
    let mut series_index = None;
    if let Some(cal) = named("calibre:series") {
        series = cal.attr("content").trim().to_string();
        series_index = named("calibre:series_index").and_then(|m| leading_number(m.attr("content")));
    } else if let Some(coll) = metas.iter().find(|m| m.attr("property") == "belongs-to-collection") {
        series = coll.text.trim().to_string();
        let refines = format!("#{}", coll.attr("id"));
        if refines.len() > 1 {
            series_index = metas
                .iter()
                .find(|m| m.attr("refines") == refines && m.attr("property") == "group-position")
                .and_then(|m| leading_number(m.text.trim()));
        }
    }

    let or = |s: String, other: &str| if s.is_empty() { other.to_string() } else { s };
    Ok(Meta {
        title: or(md.text_of("title").to_string(), "Untitled"),
        author: or(texts("creator").join(", "), "Unknown author"),
        description: strip_html(md.text_of("description"), " "),
        publisher: md.text_of("publisher").to_string(),
        language: md.text_of("language").to_string(),
        published: md.text_of("date").chars().take(10).collect(),
        subjects: texts("subject"),
        series,
        series_index,
        cover,
    })
}

/// The number a piece of text starts with ("2.0", "3 of 5").
fn leading_number(s: &str) -> Option<f64> {
    re!(r"^\s*(-?[0-9]*\.?[0-9]+)").captures(s)?[1].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn epub(opf: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        let container = r#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/book.opf"/></rootfiles></container>"#;
        for (name, data) in [("META-INF/container.xml", container.as_bytes()), ("OEBPS/book.opf", opf.as_bytes())].iter().chain(files) {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn reads_the_details_a_book_carries() {
        let opf = r##"<?xml version="1.0"?>
            <package xmlns="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
              <dc:title id="t">1984 &amp; After</dc:title><dc:title>Second title</dc:title>
              <dc:creator opf:role="aut">Vale, Eleanor</dc:creator><dc:creator>Ivo Brandt</dc:creator>
              <dc:description>&lt;p&gt;A quiet novel.&lt;/p&gt;&lt;p&gt;Two &amp;amp; three&lt;/p&gt;</dc:description>
              <dc:date>2019-04-02T00:00:00Z</dc:date><dc:subject>Gardens</dc:subject><dc:subject></dc:subject>
              <meta property="belongs-to-collection" id="c1">The Orchard Years</meta>
              <meta refines="#c1" property="group-position">2</meta>
            </metadata>
            <manifest><item id="img" href="images/front%20page.PNG" media-type="image/png" properties="cover-image"/></manifest></package>"##;
        let m = read_epub_meta(&epub(opf, &[("OEBPS/images/front page.PNG", b"picture")])).unwrap();
        assert_eq!(m.title, "1984 & After");
        assert_eq!(m.author, "Vale, Eleanor, Ivo Brandt");
        assert_eq!(m.description, "A quiet novel. Two & three");
        assert_eq!(m.published, "2019-04-02");
        assert_eq!(m.subjects, ["Gardens"]);
        assert_eq!((m.series.as_str(), m.series_index), ("The Orchard Years", Some(2.0)));
        let cover = m.cover.unwrap();
        assert_eq!((cover.ext.as_str(), cover.data.as_slice()), (".png", b"picture".as_slice()));
    }

    #[test]
    fn untidy_packages_are_read_as_far_as_they_go() {
        let opf = r#"<package><metadata><dc:title>Rough Copy</dc:title></dc:oops><dc:creator>A &copy; B</dc:creator>
            <meta name="calibre:series" content="Drafts"><meta name="calibre:series_index" content="3.5"/></metadata></package>"#;
        let m = read_epub_meta(&epub(opf, &[])).unwrap();
        assert_eq!(m.title, "Rough Copy");
        assert_eq!(m.series, "Drafts");
        assert!(m.cover.is_none());
    }

    #[test]
    fn rejects_files_that_are_not_epubs() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("hello.txt", zip::write::SimpleFileOptions::default()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(read_epub_meta(&bytes).unwrap_err().contains("Not a valid EPUB"));
        assert!(read_epub_meta(b"not a zip").unwrap_err().contains("Not a valid EPUB"));
    }
}
