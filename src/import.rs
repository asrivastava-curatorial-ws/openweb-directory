//! Importers. `parse` detects the format from the file name and content.
//!
//! Supported: OpenWeb Directory JSON (nested or flat), Netscape bookmark HTML (every browser and most
//! bookmark managers), Firefox JSON backups, Chromium `Bookmarks` files, Fraidycat exports, OPML,
//! CSV (incl. Raindrop.io) and plain lists of URLs.

use crate::model::{NewLink, PATH_SEP};
use anyhow::{bail, Context, Result};
use quick_xml::events::Event;
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

pub struct Parsed {
    pub format: &'static str,
    pub links: Vec<NewLink>,
    pub category_descriptions: Vec<(String, String)>,
}

/// Folder names that are containers, not real categories.
const ROOTS: &[&str] = &[
    "bookmarks menu",
    "bookmarks toolbar",
    "bookmarks bar",
    "other bookmarks",
    "mobile bookmarks",
    "favorites bar",
    "favorites",
    "favourites",
    "bookmarks",
    "menu",
    "toolbar",
    "unfiled",
    "mobile",
    "other",
    "imported",
    "openweb directory",
    "synced",
    "speed dial",
    "trash",
];

/// Turn a folder path into (category, section).
fn path_to_cs(path: &[String]) -> (String, String) {
    let mut p: Vec<&String> = path.iter().filter(|s| !s.trim().is_empty()).collect();
    while p
        .first()
        .is_some_and(|f| ROOTS.contains(&f.trim().to_lowercase().as_str()))
    {
        p.remove(0);
    }
    match p.len() {
        0 => (String::new(), String::new()),
        1 => (p[0].clone(), String::new()),
        _ => (
            p[0].clone(),
            p[1..]
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(PATH_SEP),
        ),
    }
}

fn s(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        match v.get(*k) {
            Some(Value::String(x)) if !x.is_empty() => return x.clone(),
            Some(Value::Number(n)) => return n.to_string(),
            _ => {}
        }
    }
    String::new()
}

fn tags_of(v: &Value) -> Vec<String> {
    match v.get("tags") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|t| t.as_str().map(String::from))
            .collect(),
        Some(Value::String(t)) => t
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        _ => vec![],
    }
}

fn link_from(v: &Value, category: &str, section: &str) -> NewLink {
    NewLink {
        url: s(v, &["url", "href", "link", "uri"]),
        title: s(v, &["title", "name", "text"]),
        description: s(v, &["description", "desc", "note", "excerpt", "summary"]),
        category: {
            let c = s(v, &["category"]);
            if c.is_empty() {
                category.to_string()
            } else {
                c
            }
        },
        section: {
            let c = s(v, &["section", "subcategory"]);
            if c.is_empty() {
                section.to_string()
            } else {
                c
            }
        },
        tags: tags_of(v),
        broken: v.get("broken").and_then(|b| b.as_bool()).unwrap_or(false),
    }
}

pub fn parse(file_name: &str, text: &str) -> Result<Parsed> {
    let t = text.trim_start_matches('\u{feff}').trim_start();
    let lower_name = file_name.to_lowercase();
    if t.starts_with('{') || t.starts_with('[') {
        let v: Value =
            serde_json::from_str(t).context("the file looks like JSON but could not be read")?;
        return parse_json(&v);
    }
    let head: String = t.chars().take(4000).collect::<String>().to_lowercase();
    if head.contains("<opml") {
        return parse_opml(t);
    }
    if head.contains("netscape-bookmark-file") || head.contains("<dt>") || head.contains("<dl") {
        return Ok(Parsed {
            format: "Netscape bookmark HTML",
            links: parse_netscape(t),
            category_descriptions: vec![],
        });
    }
    let first = t.lines().next().unwrap_or("").to_lowercase();
    if lower_name.ends_with(".csv")
        || lower_name.ends_with(".tsv")
        || (first.contains(',')
            && (first.contains("url") || first.contains("link"))
            && !first.contains("://"))
    {
        return parse_csv(t, lower_name.ends_with(".tsv"));
    }
    Ok(Parsed {
        format: "list of URLs",
        links: parse_lines(t),
        category_descriptions: vec![],
    })
}

fn parse_json(v: &Value) -> Result<Parsed> {
    let mut out = vec![];
    let mut descs = vec![];
    // OpenWeb Directory JSON v1 (nested categories → sections → links)
    if let Some(cats) = v.get("categories").and_then(|c| c.as_array()) {
        for c in cats {
            let cname = s(c, &["name", "title"]);
            let d = s(c, &["description"]);
            if !d.is_empty() {
                descs.push((cname.clone(), d));
            }
            if let Some(secs) = c.get("sections").and_then(|x| x.as_array()) {
                for sec in secs {
                    let sname = s(sec, &["name", "title"]);
                    for l in sec
                        .get("links")
                        .and_then(|x| x.as_array())
                        .into_iter()
                        .flatten()
                    {
                        out.push(link_from(l, &cname, &sname));
                    }
                }
            }
            for l in c
                .get("links")
                .and_then(|x| x.as_array())
                .into_iter()
                .flatten()
            {
                out.push(link_from(l, &cname, ""));
            }
        }
        return Ok(Parsed {
            format: "OpenWeb Directory JSON",
            links: out,
            category_descriptions: descs,
        });
    }
    // Compact build format {v:2, cats, secs, items:[[url,title,desc,catIdx,secIdx,...]]}
    if let (Some(cats), Some(secs), Some(items)) = (
        v.get("cats"),
        v.get("secs"),
        v.get("items").and_then(|i| i.as_array()),
    ) {
        let name = |arr: &Value, i: &Value| {
            arr.get(i.as_u64().unwrap_or(0) as usize)
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string()
        };
        for r in items {
            let Some(r) = r.as_array() else { continue };
            out.push(NewLink {
                url: r.first().and_then(|x| x.as_str()).unwrap_or("").into(),
                title: r.get(1).and_then(|x| x.as_str()).unwrap_or("").into(),
                description: r.get(2).and_then(|x| x.as_str()).unwrap_or("").into(),
                category: name(cats, r.get(3).unwrap_or(&Value::Null)),
                section: name(secs, r.get(4).unwrap_or(&Value::Null)),
                broken: r.get(6).and_then(|x| x.as_i64()).unwrap_or(0) != 0,
                ..Default::default()
            });
        }
        return Ok(Parsed {
            format: "compact directory JSON",
            links: out,
            category_descriptions: descs,
        });
    }
    // Fraidycat export
    if let Some(f) = v.get("follows") {
        let items: Vec<&Value> = match f {
            Value::Object(m) => m.values().collect(),
            Value::Array(a) => a.iter().collect(),
            _ => vec![],
        };
        for it in items {
            let tags = tags_of(it);
            let cat = tags.first().cloned().unwrap_or_else(|| "Follows".into());
            let sec = if tags.len() > 1 {
                tags[1..].join(PATH_SEP)
            } else {
                String::new()
            };
            let mut l = link_from(it, &cat, &sec);
            l.tags = vec![];
            out.push(l);
        }
        return Ok(Parsed {
            format: "Fraidycat JSON",
            links: out,
            category_descriptions: descs,
        });
    }
    // Chromium "Bookmarks" file
    if let Some(roots) = v.get("roots").and_then(|r| r.as_object()) {
        fn walk(n: &Value, path: &mut Vec<String>, out: &mut Vec<NewLink>) {
            match n.get("type").and_then(|t| t.as_str()) {
                Some("url") => {
                    let (c, s2) = path_to_cs(path);
                    out.push(NewLink {
                        url: s(n, &["url"]),
                        title: s(n, &["name"]),
                        category: c,
                        section: s2,
                        ..Default::default()
                    });
                }
                _ => {
                    path.push(s(n, &["name"]));
                    for ch in n
                        .get("children")
                        .and_then(|c| c.as_array())
                        .into_iter()
                        .flatten()
                    {
                        walk(ch, path, out);
                    }
                    path.pop();
                }
            }
        }
        for r in roots.values() {
            if r.is_object() {
                walk(r, &mut vec![], &mut out);
            }
        }
        return Ok(Parsed {
            format: "Chromium bookmarks JSON",
            links: out,
            category_descriptions: descs,
        });
    }
    // Firefox JSON backup
    if v.get("type").and_then(|t| t.as_str()) == Some("text/x-moz-place-container")
        || v.get("typeCode").is_some()
    {
        fn walk(n: &Value, path: &mut Vec<String>, out: &mut Vec<NewLink>) {
            if n.get("type").and_then(|t| t.as_str()) == Some("text/x-moz-place") {
                let (c, s2) = path_to_cs(path);
                let mut l = NewLink {
                    url: s(n, &["uri"]),
                    title: s(n, &["title"]),
                    category: c,
                    section: s2,
                    ..Default::default()
                };
                l.tags = tags_of(n);
                out.push(l);
                return;
            }
            let is_root = n.get("root").is_some();
            if !is_root {
                path.push(s(n, &["title"]));
            }
            for ch in n
                .get("children")
                .and_then(|c| c.as_array())
                .into_iter()
                .flatten()
            {
                walk(ch, path, out);
            }
            if !is_root {
                path.pop();
            }
        }
        walk(v, &mut vec![], &mut out);
        return Ok(Parsed {
            format: "Firefox JSON backup",
            links: out,
            category_descriptions: descs,
        });
    }
    // Flat list: [ {...} ] or {"links": [ ... ]}
    let arr = v
        .as_array()
        .or_else(|| v.get("links").and_then(|l| l.as_array()))
        .or_else(|| v.get("bookmarks").and_then(|l| l.as_array()));
    if let Some(arr) = arr {
        for it in arr {
            match it {
                Value::String(u) => out.push(NewLink {
                    url: u.clone(),
                    ..Default::default()
                }),
                Value::Object(_) => {
                    let mut l = link_from(it, "", "");
                    // "folder": "Category/Section" (Raindrop, Pocket-style exports)
                    let folder = s(it, &["folder", "collection", "path"]);
                    if l.category.is_empty() && !folder.is_empty() {
                        let parts: Vec<String> =
                            folder.split('/').map(|x| x.trim().to_string()).collect();
                        let (c, s2) = path_to_cs(&parts);
                        l.category = c;
                        if l.section.is_empty() {
                            l.section = s2;
                        }
                    }
                    out.push(l);
                }
                _ => {}
            }
        }
        return Ok(Parsed {
            format: "JSON list of links",
            links: out,
            category_descriptions: descs,
        });
    }
    bail!("this JSON layout is not recognised — see docs/JSON-FORMAT.md for the supported layouts")
}

pub fn unescape(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"&(#x[0-9a-fA-F]+|#[0-9]+|amp|lt|gt|quot|apos|nbsp|#39);").unwrap()
    });
    re.replace_all(s, |c: &regex::Captures| {
        let e = &c[1];
        match e {
            "amp" => "&".into(),
            "lt" => "<".into(),
            "gt" => ">".into(),
            "quot" => "\"".into(),
            "apos" | "#39" => "'".into(),
            "nbsp" => " ".into(),
            _ if e.starts_with("#x") => u32::from_str_radix(&e[2..], 16)
                .ok()
                .and_then(char::from_u32)
                .map(String::from)
                .unwrap_or_default(),
            _ => e[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(String::from)
                .unwrap_or_default(),
        }
    })
    .into_owned()
}

fn strip_tags(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<[^>]*>").unwrap())
        .replace_all(s, "")
        .into_owned()
}

/// Netscape bookmark file: <DL> nesting gives folders, <H3> names them, <A HREF> are links, <DD> descriptions.
pub fn parse_netscape(t: &str) -> Vec<NewLink> {
    static TOK: OnceLock<Regex> = OnceLock::new();
    static ATTR: OnceLock<Regex> = OnceLock::new();
    let tok = TOK.get_or_init(|| {
        Regex::new(r#"(?is)<h3[^>]*>(.*?)</h3>|<dl[^>]*>|</dl>|<a\s([^>]*)>(.*?)</a>|<dd>([^<]*)"#)
            .unwrap()
    });
    let attr = ATTR.get_or_init(|| Regex::new(r#"(?is)\b([a-z_]+)\s*=\s*"([^"]*)""#).unwrap());
    let mut stack: Vec<String> = vec![];
    let mut pending: Option<String> = None;
    let mut out: Vec<NewLink> = vec![];
    let mut last_was_link = false;
    for c in tok.captures_iter(t) {
        let m = c.get(0).unwrap().as_str();
        let ml = m.get(..3).unwrap_or("").to_lowercase();
        if let Some(h) = c.get(1) {
            pending = Some(unescape(&strip_tags(h.as_str())).trim().to_string());
            last_was_link = false;
        } else if ml.starts_with("<dl") {
            stack.push(pending.take().unwrap_or_default());
            last_was_link = false;
        } else if ml.starts_with("</d") {
            stack.pop();
            last_was_link = false;
        } else if let Some(a) = c.get(2) {
            let mut href = String::new();
            let mut tags = vec![];
            for kv in attr.captures_iter(a.as_str()) {
                match kv[1].to_lowercase().as_str() {
                    "href" => href = unescape(&kv[2]),
                    "tags" => {
                        tags = unescape(&kv[2])
                            .split(',')
                            .map(|x| x.trim().to_string())
                            .filter(|x| !x.is_empty())
                            .collect()
                    }
                    _ => {}
                }
            }
            let (cat, sec) = path_to_cs(&stack);
            out.push(NewLink {
                url: href,
                title: unescape(&strip_tags(c.get(3).map(|x| x.as_str()).unwrap_or(""))),
                category: cat,
                section: sec,
                tags,
                ..Default::default()
            });
            last_was_link = true;
        } else if let Some(d) = c.get(4) {
            if last_was_link {
                if let Some(l) = out.last_mut() {
                    l.description = unescape(d.as_str()).trim().to_string();
                }
            }
            last_was_link = false;
        }
    }
    out
}

fn parse_opml(t: &str) -> Result<Parsed> {
    let mut rd = quick_xml::Reader::from_str(t);
    rd.config_mut().trim_text(true);
    let mut path: Vec<String> = vec![];
    let mut out = vec![];
    let mut buf = Vec::new();
    loop {
        let ev = rd.read_event_into(&mut buf).context("reading OPML")?;
        let (e, empty) = match &ev {
            Event::Start(e) => (Some(e.clone()), false),
            Event::Empty(e) => (Some(e.clone()), true),
            Event::End(e) if e.name().as_ref() == b"outline" => {
                path.pop();
                (None, false)
            }
            Event::Eof => break,
            _ => (None, false),
        };
        if let Some(e) = e {
            if e.name().as_ref() == b"outline" {
                let get = |k: &[u8]| -> String {
                    e.attributes()
                        .flatten()
                        .find(|a| a.key.as_ref().eq_ignore_ascii_case(k))
                        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
                        .unwrap_or_default()
                };
                let text = {
                    let t1 = get(b"text");
                    if t1.is_empty() {
                        get(b"title")
                    } else {
                        t1
                    }
                };
                let html = get(b"htmlUrl");
                let xml = get(b"xmlUrl");
                let url = {
                    let u = get(b"url");
                    if !html.is_empty() {
                        html
                    } else if !u.is_empty() {
                        u
                    } else {
                        xml
                    }
                };
                let desc = get(b"description");
                if !url.is_empty() {
                    let (c, s2) = path_to_cs(&path);
                    out.push(NewLink {
                        url: url.clone(),
                        title: text.clone(),
                        description: desc,
                        category: c,
                        section: s2,
                        ..Default::default()
                    });
                }
                if !empty {
                    path.push(if url.is_empty() { text } else { String::new() });
                }
            }
        }
        buf.clear();
    }
    Ok(Parsed {
        format: "OPML",
        links: out,
        category_descriptions: vec![],
    })
}

fn parse_csv(t: &str, tsv: bool) -> Result<Parsed> {
    let mut rd = csv::ReaderBuilder::new()
        .delimiter(if tsv { b'\t' } else { b',' })
        .flexible(true)
        .from_reader(t.as_bytes());
    let headers: Vec<String> = rd
        .headers()?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();
    let col = |names: &[&str]| headers.iter().position(|h| names.contains(&h.as_str()));
    let (cu, ct, cd) = (
        col(&["url", "link", "href", "address"]),
        col(&["title", "name"]),
        col(&["description", "note", "excerpt", "desc"]),
    );
    let (cc, cs, cf, ctg) = (
        col(&["category"]),
        col(&["section", "subcategory"]),
        col(&["folder", "collection", "path"]),
        col(&["tags"]),
    );
    let cu = cu.context("the CSV needs a column named url")?;
    let mut out = vec![];
    for r in rd.records() {
        let r = r?;
        let g = |i: Option<usize>| i.and_then(|i| r.get(i)).unwrap_or("").trim().to_string();
        let (mut c, mut s2) = (g(cc), g(cs));
        let folder = g(cf);
        if c.is_empty() && !folder.is_empty() {
            let parts: Vec<String> = folder.split('/').map(|x| x.trim().to_string()).collect();
            let (a, b) = path_to_cs(&parts);
            c = a;
            if s2.is_empty() {
                s2 = b;
            }
        }
        out.push(NewLink {
            url: g(Some(cu)),
            title: g(ct),
            description: g(cd),
            category: c,
            section: s2,
            tags: g(ctg)
                .split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect(),
            ..Default::default()
        });
    }
    Ok(Parsed {
        format: "CSV",
        links: out,
        category_descriptions: vec![],
    })
}

/// One URL per line, optionally followed by a title ("URL | Title" or "URL Title"). '#' starts a comment.
pub fn parse_lines(t: &str) -> Vec<NewLink> {
    t.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (u, title) = match l
                .split_once(" | ")
                .or_else(|| l.split_once('\t'))
                .or_else(|| l.split_once(' '))
            {
                Some((u, t)) => (u.trim(), t.trim().trim_start_matches("- ").to_string()),
                None => (l, String::new()),
            };
            NewLink {
                url: u.trim_start_matches("- ").to_string(),
                title,
                ..Default::default()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn netscape_nesting() {
        let h = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><p><DT><H3>Bookmarks Menu</H3><DL><p>
          <DT><H3>Science</H3><DL><p><DT><H3>Space</H3><DL><p>
          <DT><A HREF="https://nasa.gov" TAGS="a,b">NASA &amp; co</A><DD>Agency
          </DL><p><DT><A HREF="https://phet.colorado.edu">PhET</A></DL><p></DL><p></DL>"#;
        let v = parse_netscape(h);
        assert_eq!(v.len(), 2);
        assert_eq!(
            (
                v[0].category.as_str(),
                v[0].section.as_str(),
                v[0].title.as_str()
            ),
            ("Science", "Space", "NASA & co")
        );
        assert_eq!(v[0].description, "Agency");
        assert_eq!(v[0].tags, vec!["a", "b"]);
        assert_eq!(
            (v[1].category.as_str(), v[1].section.as_str()),
            ("Science", "")
        );
    }
    #[test]
    fn openweb_json() {
        let j = r#"{"format":"openweb-directory","version":1,"categories":[{"name":"A","description":"d","sections":[{"name":"S","links":[{"url":"https://x.org","title":"X"}]}]}]}"#;
        let p = parse("x.json", j).unwrap();
        assert_eq!(p.links[0].section, "S");
        assert_eq!(p.category_descriptions[0].1, "d");
    }
    #[test]
    fn opml_and_csv_and_lines() {
        let o = r#"<opml><body><outline text="Tech"><outline text="Blog" type="rss" xmlUrl="https://b.org/feed" htmlUrl="https://b.org"/></outline></body></opml>"#;
        let p = parse("f.opml", o).unwrap();
        assert_eq!(
            (p.links[0].url.as_str(), p.links[0].category.as_str()),
            ("https://b.org", "Tech")
        );
        let c = "url,title,folder\nhttps://a.org,A,Cat/Sub\n";
        let p = parse("x.csv", c).unwrap();
        assert_eq!(
            (p.links[0].category.as_str(), p.links[0].section.as_str()),
            ("Cat", "Sub")
        );
        let l = parse("x.txt", "https://a.org | A\n# c\nhttps://b.org\n").unwrap();
        assert_eq!(l.links.len(), 2);
    }
}
