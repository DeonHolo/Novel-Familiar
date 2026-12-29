use super::{Book, Chapter, M, MAX_TEXT, Result, clean, hash, label, paragraphs};
use base64::{Engine, engine::general_purpose::STANDARD};
use ego_tree::NodeRef;
use percent_encoding::percent_decode_str;
use roxmltree::{Document, Node, ParsingOptions};
use scraper::{Html, Node as HtmlNode, Selector};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    io::{Cursor, Read},
};
use zip::{CompressionMethod, ZipArchive};
type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;
const MAX_ENTRY: u64 = 16 * 1024 * 1024;
const MAX_EXP: u64 = 160 * 1024 * 1024;
fn safe_archive_name(s: &str) -> bool {
    let s = s.strip_suffix('/').unwrap_or(s);
    !s.is_empty()
        && s.len() <= 2048
        && !s.contains(['\\', ':', '?', '#', '\0'])
        && !s.chars().any(char::is_control)
        && s.split('/').all(|part| !matches!(part, "" | "." | ".."))
}
fn resolve(base: &str, href: &str) -> Result<String> {
    let raw = href.split('#').next().unwrap_or("");
    let path = percent_decode_str(raw)
        .decode_utf8()
        .map_err(|_| "Invalid EPUB path encoding.")?;
    if path.is_empty()
        || path.starts_with('/')
        || path.contains(['\\', ':', '?', '#'])
        || path.chars().any(char::is_control)
    {
        return Err("Remote or invalid EPUB reference is not supported.");
    }
    let mut parts: Vec<&str> = base.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or("EPUB reference leaves its archive.")?;
            }
            _ => parts.push(part),
        }
    }
    let p = parts.join("/");
    if !safe_archive_name(&p) {
        return Err("Unsafe EPUB path.");
    }
    Ok(p)
}
fn entry(z: &mut Archive<'_>, name: &str, limit: u64) -> Result<Vec<u8>> {
    let f = z
        .by_name(name)
        .map_err(|_| "A required EPUB item could not be opened.")?;
    let n = f.size();
    if n > limit || n > MAX_ENTRY {
        return Err("An EPUB item exceeds the local import limit.");
    }
    let mut v = Vec::with_capacity(n as usize);
    f.take(limit.min(n) + 1)
        .read_to_end(&mut v)
        .map_err(|_| "Cannot read or verify EPUB data.")?;
    if v.len() as u64 != n {
        return Err("EPUB item size mismatch.");
    }
    Ok(v)
}
fn text_entry(z: &mut Archive<'_>, name: &str, limit: u64) -> Result<String> {
    let b = entry(z, name, limit)?;
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        if b.len() % 2 != 0 {
            return Err("Invalid UTF-16 EPUB content.");
        }
        let little = b[0] == 0xff;
        let u: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| {
                if little {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        return String::from_utf16(&u).map_err(|_| "Invalid UTF-16 EPUB content.");
    }
    String::from_utf8(b)
        .map(|s| s.trim_start_matches('\u{FEFF}').to_owned())
        .map_err(|_| "EPUB must contain UTF-8 or BOM-marked UTF-16 text.")
}
// Standard EPUB2 public DOCTYPEs are a label, not a directive to fetch or expand entities.
fn inert_xml(s: &str) -> Result<Cow<'_, str>> {
    if s.contains("<!ENTITY") {
        return Err("EPUB entities are not supported.");
    }
    if let Some(at) = s.find("<!DOCTYPE") {
        let end = s[at..].find('>').ok_or("Invalid EPUB DOCTYPE.")? + at;
        if s[at..=end].contains(['[', ']', '\0']) || s[end + 1..].contains("<!DOCTYPE") {
            return Err("Custom EPUB document type declarations are not supported.");
        }
        let mut copy = s.to_owned();
        copy.replace_range(at..=end, "");
        return Ok(Cow::Owned(copy));
    }
    Ok(Cow::Borrowed(s))
}
fn xml(s: &str) -> Result<Document<'_>> {
    Document::parse_with_options(
        s,
        ParsingOptions {
            nodes_limit: 300_000,
            ..Default::default()
        },
    )
    .map_err(|_| "Malformed EPUB package or navigation metadata.")
}
fn tag<'a, 'i>(doc: &'a Document<'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    doc.descendants()
        .filter(move |n| n.is_element() && n.tag_name().name() == name)
}
fn alltext(n: Node<'_, '_>) -> String {
    let mut s = String::new();
    for n in n.descendants().filter(|n| n.is_text()) {
        if let Some(t) = n.text() {
            s.push_str(t)
        }
    }
    label(&s)
}
struct Item {
    path: String,
    mime: String,
    props: String,
}
fn navigation(z: &mut Archive<'_>, manifest: &BTreeMap<String, Item>) -> HashMap<String, String> {
    let mut go = || -> Result<HashMap<String, String>> {
        let mut titles = HashMap::new();
        if let Some(i) = manifest
            .values()
            .find(|i| i.mime == "application/x-dtbncx+xml")
        {
            let src = text_entry(z, &i.path, 4 * M as u64)?;
            let data = inert_xml(&src)?;
            let d = xml(&data)?;
            for p in tag(&d, "navPoint") {
                let n = p
                    .children()
                    .find(|n| n.is_element() && n.tag_name().name() == "navLabel");
                let h = p
                    .children()
                    .find(|n| n.is_element() && n.tag_name().name() == "content")
                    .and_then(|n| n.attribute("src"));
                if let (Some(n), Some(h)) = (n, h) {
                    if let Ok(path) = resolve(&i.path, h) {
                        let t = alltext(n);
                        if !t.is_empty() {
                            titles.entry(path).or_insert(t);
                        }
                    }
                }
            }
        }
        if let Some(i) = manifest
            .values()
            .find(|i| i.props.split_whitespace().any(|s| s == "nav"))
        {
            let src = text_entry(z, &i.path, 4 * M as u64)?;
            let d = Html::parse_document(&src);
            for a in d.select(&Selector::parse("nav a[href]").unwrap()) {
                let Some(h) = a.value().attr("href") else {
                    continue;
                };
                if let Ok(path) = resolve(&i.path, h) {
                    let t = label(&a.text().collect::<String>());
                    if !t.is_empty() {
                        titles.entry(path).or_insert(t);
                    }
                }
            }
        }
        Ok(titles)
    };
    go().unwrap_or_default()
}
fn raster_uri(z: &mut Archive<'_>, i: &Item) -> Option<String> {
    let b = entry(z, &i.path, 6 * M as u64).ok()?;
    let mime = if b.starts_with(&[0xff, 0xd8, 0xff]) {
        "image/jpeg"
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(b)))
}
struct Lines {
    out: Vec<String>,
    buf: String,
    bytes: usize,
    nodes: usize,
}
impl Lines {
    fn flush(&mut self) -> Result<()> {
        let s = clean(&self.buf);
        self.buf.clear();
        if !s.is_empty() {
            self.bytes += s.len();
            if self.out.len() >= 100_000 || self.bytes > 6 * M {
                return Err("EPUB section exceeds the supported text limit.");
            }
            self.out.push(s)
        }
        Ok(())
    }
    fn walk(&mut self, node: NodeRef<'_, HtmlNode>, depth: usize) -> Result<()> {
        if depth > 160 {
            return Err("EPUB nesting is too deep.");
        }
        self.nodes += 1;
        if self.nodes > 500_000 {
            return Err("Too many elements in an EPUB section.");
        }
        let mut block = false;
        match node.value() {
            HtmlNode::Text(t) => {
                self.buf.push_str(&t.text);
                return Ok(());
            }
            HtmlNode::Element(e) => {
                let name = e.name();
                if matches!(
                    name,
                    "script"
                        | "style"
                        | "head"
                        | "noscript"
                        | "template"
                        | "iframe"
                        | "object"
                        | "embed"
                        | "svg"
                        | "math"
                        | "audio"
                        | "video"
                        | "canvas"
                        | "form"
                        | "nav"
                        | "rt"
                        | "rp"
                ) {
                    return Ok(());
                }
                if e.attr("hidden").is_some()
                    || e.attr("aria-hidden")
                        .is_some_and(|s| s.eq_ignore_ascii_case("true"))
                {
                    return Ok(());
                }
                if let Some(s) = e.attr("style") {
                    let s = s.to_ascii_lowercase().replace([' ', '\t'], "");
                    if s.contains("display:none") || s.contains("visibility:hidden") {
                        return Ok(());
                    }
                }
                if name == "br" || name == "hr" {
                    return self.flush();
                }
                block = matches!(
                    name,
                    "p" | "div"
                        | "section"
                        | "article"
                        | "blockquote"
                        | "li"
                        | "dt"
                        | "dd"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "pre"
                        | "figcaption"
                        | "td"
                        | "th"
                        | "tr"
                        | "header"
                        | "footer"
                        | "aside"
                );
            }
            _ => {}
        }
        if block {
            self.flush()?
        }
        for ch in node.children() {
            self.walk(ch, depth + 1)?
        }
        if block {
            self.flush()?
        }
        Ok(())
    }
}
// Navigation roles are metadata, never reading progress. Stay conservative when
// a spine document's purpose cannot be established from its markup/title.
struct SectionInfo {
    role: &'static str,
    heading_only: bool,
    substantive: bool,
}
fn key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn title_role(title: &str) -> &'static str {
    let t = title.to_lowercase();
    let w = t
        .split(|c: char| !c.is_alphanumeric())
        .find(|s| !s.is_empty())
        .unwrap_or("");
    match key(title).as_str() {
        "cover" | "frontcover" | "titlepage" | "halftitle" | "copyright" | "copyrightpage"
        | "dedication" | "epigraph" | "information" | "preface" | "foreword" => "frontmatter",
        "tableofcontents" | "contents" => "contents",
        "inserts" | "illustrations" | "endpapers" | "frontispiece" => "illustration",
        "notes" | "endnotes" | "afterword" | "appendix" | "characterprofiles"
        | "acknowledgments" | "acknowledgements" | "abouttheauthor" => "backmatter",
        _ if matches!(w, "chapter" | "prologue" | "epilogue") => "narrative",
        _ => "unknown",
    }
}
fn markup_role(body: scraper::ElementRef<'_>) -> Option<&'static str> {
    // EPUB semantic attributes reflect the publication's own section designation.
    // Explicit front/back matter wins over section titles. No filename heuristics.
    let mut roles = Vec::new();
    for node in std::iter::once(body).chain(
        body.select(&Selector::parse("section,article,div,nav").unwrap())
            .take(64),
    ) {
        for (name, value) in node.value().attrs() {
            if name == "epub:type" || name == "role" {
                for role in value.split_whitespace() {
                    let r = match role {
                        "cover" | "halftitlepage" | "titlepage" | "doc-cover" => "title_page",
                        "toc" | "doc-toc" => "contents",
                        "chapter" | "prologue" | "epilogue" | "doc-chapter" | "doc-prologue"
                        | "doc-epilogue" => "narrative",
                        "frontmatter" | "copyright-page" | "dedication" | "doc-dedication"
                        | "foreword" | "preface" => "frontmatter",
                        "backmatter" | "appendix" | "glossary" | "index" | "doc-appendix"
                        | "doc-glossary" => "backmatter",
                        _ => continue,
                    };
                    roles.push(r)
                }
            }
        }
    }
    for r in [
        "contents",
        "title_page",
        "frontmatter",
        "backmatter",
        "narrative",
    ] {
        if roles.contains(&r) {
            return Some(r);
        }
    }
    None
}
fn chapter_html(
    s: &str,
    known: Option<&String>,
    pos: usize,
) -> Result<(String, Vec<String>, SectionInfo)> {
    let doc = Html::parse_document(s);
    let body = doc
        .select(&Selector::parse("body").unwrap())
        .next()
        .ok_or("EPUB section lacks a body.")?;
    let mut lines = Lines {
        out: vec![],
        buf: String::new(),
        bytes: 0,
        nodes: 0,
    };
    lines.walk(*body, 0)?;
    lines.flush()?;
    let heading = body
        .select(&Selector::parse("h1,h2,h3").unwrap())
        .map(|x| label(&x.text().collect::<String>()))
        .find(|x| !x.is_empty());
    let page_title = doc
        .select(&Selector::parse("head title").unwrap())
        .next()
        .map(|x| label(&x.text().collect::<String>()))
        .filter(|x| !x.is_empty());
    let title = known
        .cloned()
        .or(heading.clone())
        .or(page_title)
        .unwrap_or_else(|| format!("Section {pos}"));
    if lines.out.len() > 1
        && heading
            .as_ref()
            .zip(lines.out.first())
            .is_some_and(|(h, p)| h == p)
    {
        lines.out.remove(0);
    }
    let substantive = lines.out.iter().map(String::len).sum::<usize>()
        >= if lines.out.len() > 1 { 80 } else { 100 };
    // Title-only candidate requires a single short heading and no prose paragraphs, then
    // the next spine's same normalized title and independently substantive narrative.
    let heading_only = lines.out.len() == 1
        && lines.out[0].chars().count() <= 160
        && heading
            .as_ref()
            .is_some_and(|h| key(h) == key(&lines.out[0]))
        && body.select(&Selector::parse("p").unwrap()).next().is_none();
    let role = markup_role(body).unwrap_or_else(|| title_role(&title));
    Ok((
        title,
        lines.out,
        SectionInfo {
            role,
            heading_only,
            substantive,
        },
    ))
}
pub(super) fn read(buf: &[u8], b: &mut Book) -> Result<()> {
    // Preflight the ZIP32 entry count before any library directory allocation.
    let end = buf.len().checked_sub(22).ok_or("Truncated EPUB archive.")?;
    let first = end.saturating_sub(65535);
    let offset = (first..=end)
        .rev()
        .find(|&i| {
            buf[i..].starts_with(b"PK\x05\x06")
                && i + 22 + u16::from_le_bytes([buf[i + 20], buf[i + 21]]) as usize == buf.len()
        })
        .ok_or("Invalid ZIP32 EPUB directory.")?;
    let trailer = &buf[offset..];
    let u16le = |i: usize| u16::from_le_bytes([trailer[i], trailer[i + 1]]) as usize;
    let count = u16le(10);
    if u16le(4) != 0 || u16le(6) != 0 || count != u16le(8) || !(1..=8192).contains(&count) {
        return Err("Unsupported EPUB archive directory.");
    }
    let mut z = ZipArchive::new(Cursor::new(buf)).map_err(|_| "Invalid EPUB archive.")?;
    if z.len() != count {
        return Err("Unsupported number of EPUB archive entries.");
    }
    let mut expanded = 0u64;
    let mut names = HashSet::new();
    for n in 0..z.len() {
        let f = z
            .by_index_raw(n)
            .map_err(|_| "Cannot inspect EPUB entry.")?;
        let name = f.name();
        if !safe_archive_name(name) || !names.insert(name.to_owned()) || f.is_symlink() {
            return Err("Unsafe or duplicate EPUB archive entry.");
        }
        if f.encrypted()
            || name.eq_ignore_ascii_case("meta-inf/encryption.xml")
            || name.eq_ignore_ascii_case("meta-inf/rights.xml")
        {
            return Err("Protected or obfuscated EPUBs are not supported.");
        }
        if !matches!(
            f.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err("Unsupported EPUB compression method.");
        }
        expanded = expanded
            .checked_add(f.size())
            .ok_or("Invalid expanded EPUB sizes.")?;
        if f.size() > MAX_ENTRY || expanded > MAX_EXP {
            return Err("Expanded EPUB exceeds safe import limits.");
        }
    }
    if entry(&mut z, "mimetype", 128)? != b"application/epub+zip" {
        return Err("This is not an EPUB file.");
    }
    let c = text_entry(&mut z, "META-INF/container.xml", M as u64)?;
    let cs = inert_xml(&c)?;
    let cd = xml(&cs)?;
    let path = tag(&cd, "rootfile")
        .find_map(|e| e.attribute("full-path"))
        .ok_or("Missing EPUB package path.")?;
    if !safe_archive_name(path) {
        return Err("Unsafe EPUB package path.");
    }
    let pkg = text_entry(&mut z, path, 4 * M as u64)?;
    let pkg = inert_xml(&pkg)?;
    let d = xml(&pkg)?;
    if let Some(n) = tag(&d, "title").next() {
        let t = alltext(n);
        if !t.is_empty() {
            b.title = t
        }
    }
    b.author = tag(&d, "creator")
        .map(alltext)
        .filter(|s| !s.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join(", ");
    let mut mf = BTreeMap::new();
    for item in tag(&d, "item") {
        let (Some(id), Some(href)) = (item.attribute("id"), item.attribute("href")) else {
            continue;
        };
        // Remote resources are never requested. A remote spine reference is rejected below.
        let Ok(path) = resolve(path, href) else {
            continue;
        };
        if mf
            .insert(
                id.to_owned(),
                Item {
                    path,
                    mime: item
                        .attribute("media-type")
                        .unwrap_or_default()
                        .to_lowercase(),
                    props: item.attribute("properties").unwrap_or_default().into(),
                },
            )
            .is_some()
        {
            return Err("Duplicate EPUB manifest ID.");
        }
    }
    let cover_id = tag(&d, "meta")
        .find(|m| {
            m.attribute("name")
                .is_some_and(|x| x.eq_ignore_ascii_case("cover"))
        })
        .and_then(|m| m.attribute("content"));
    if let Some(i) = mf
        .values()
        .find(|i| i.props.split_whitespace().any(|s| s == "cover-image"))
        .or_else(|| cover_id.and_then(|id| mf.get(id)))
    {
        if let Some(uri) = raster_uri(&mut z, i) {
            b.cover = uri
        }
    }
    let nav = navigation(&mut z, &mf);
    let mut total = 0;
    let mut pc = 0;
    let mut omitted = 0;
    let mut repeat = HashMap::new();
    let mut metadata = Vec::new();
    for (p, r) in tag(&d, "itemref").enumerate() {
        if p >= 6000 {
            return Err("EPUB spine exceeds the local import limit.");
        }
        if r.attribute("linear") == Some("no") {
            continue;
        }
        let i = r
            .attribute("idref")
            .and_then(|id| mf.get(id))
            .ok_or("EPUB spine references a missing or remote item.")?;
        if !matches!(i.mime.as_str(), "text/html" | "application/xhtml+xml") {
            omitted += 1;
            continue;
        }
        let s = text_entry(&mut z, &i.path, 8 * M as u64)?;
        let (title, lines, info) = chapter_html(&s, nav.get(&i.path), p + 1)?;
        if lines.is_empty() {
            omitted += 1;
            continue;
        }
        total += lines.iter().map(String::len).sum::<usize>();
        pc += lines.len();
        if total > MAX_TEXT || pc > 275_000 {
            return Err("Book text exceeds the local import limit.");
        }
        let id = format!("epub-{}", &hash(i.path.as_bytes())[..20]);
        let n = repeat.entry(id.clone()).or_insert(0);
        *n += 1;
        let id = if *n > 1 { format!("{id}-{n}") } else { id };
        b.chapters.push(Chapter {
            id,
            title,
            role: info.role,
            paragraphs: paragraphs(lines),
        });
        metadata.push(info);
    }
    annotate_navigation(b, &metadata);
    if omitted > 0 {
        b.warnings.push(format!("{omitted} spine sections had no readable text or were not supported. This reader imports text and a cover, not all page illustrations."));
    }
    Ok(())
}
// Distinguish adjacent duplicate titles only. Historical paragraph/chapter IDs and
// text remain unchanged. No synthetic grouping, numbering or read state.
fn annotate_navigation(b: &mut Book, metadata: &[SectionInfo]) {
    for (i, c) in metadata.iter().enumerate() {
        if let Some(next) = metadata.get(i + 1) {
            if c.role == "narrative"
                && c.heading_only
                && next.role == "narrative"
                && next.substantive
                && key(&b.chapters[i].title) == key(&b.chapters[i + 1].title)
            {
                b.chapters[i].role = "title_page";
                b.chapters[i].title.push_str(" · Title page");
            }
        }
    }
    b.start_chapter_id = b
        .chapters
        .iter()
        .zip(metadata)
        .find(|(c, info)| c.role == "narrative" && info.substantive && !info.heading_only)
        .map(|(c, _)| c.id.clone());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_paths() {
        assert_eq!(
            resolve("OPS/Text/p.opf", "../Art/a%20b.png").unwrap(),
            "OPS/Art/a b.png"
        );
        assert!(resolve("OPS/p.opf", "../../escape").is_err());
        assert!(resolve("", "https://no.example/a").is_err());
        assert!(!safe_archive_name("a/../b"));
    }
    #[test]
    fn inline_text_and_blocks() {
        let (_,p,_)=chapter_html("<body><h1>Start</h1><div><p>A <em>small</em>, red fox.</p><p>Its paw<span>s</span> are <b>wet</b>.</p></div><style>irrelevant</style><p hidden>Hidden</p></body>",None,1).unwrap();
        assert_eq!(p, ["A small, red fox.", "Its paws are wet."]);
    }
    #[test]
    fn distinguish_metadata() {
        let (_, _, info) = chapter_html("<body><h1>Chapter 1</h1></body>", None, 1).unwrap();
        assert!(info.heading_only);
        assert_eq!(info.role, "narrative");
        let (_,_,info)=chapter_html("<body><section epub:type='chapter'><h1>Morning</h1><p>A strip of paper.</p><p>It folds.</p></section></body>",None,2).unwrap();
        assert!(!info.heading_only);
        assert_eq!(info.role, "narrative");
        assert!(!info.substantive);
    }
    #[test]
    fn inert_doctype() {
        let d = inert_xml("<!DOCTYPE ncx PUBLIC 'id' 'file'><ncx/>").unwrap();
        assert!(xml(&d).is_ok());
        assert!(inert_xml("<!DOCTYPE x [ ]><x/>").is_err());
    }
}
