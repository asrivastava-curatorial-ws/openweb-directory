//! Exporters for browsers, bookmark managers, feed readers and sharing.

use crate::model::{now, Link, PATH_SEP};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

#[derive(Serialize, Clone, Copy)]
pub struct Format {
    pub id: &'static str,
    pub name: &'static str,
    pub ext: &'static str,
    pub mime: &'static str,
    pub help: &'static str,
}

pub const FORMATS: &[Format] = &[
    Format { id: "html", name: "Bookmarks HTML (all browsers)", ext: "html", mime: "text/html",
        help: "Netscape bookmark file. Import in Firefox (Library → Import and Backup → Import Bookmarks from HTML), Chrome/Edge/Brave/Vivaldi/Opera (Bookmarks → Import), Safari (File → Import From → Bookmarks HTML File), and Raindrop, linkding, Linkwarden, Floccus, Pinboard, Shiori." },
    Format { id: "firefox-json", name: "Firefox JSON backup", ext: "json", mime: "application/json",
        help: "Firefox backup format (Library → Import and Backup → Restore → Choose File). Restoring REPLACES all your Firefox bookmarks — use the HTML format to add instead." },
    Format { id: "fraidycat", name: "Fraidycat JSON", ext: "json", mime: "application/json",
        help: "Fraidycat follows (Fraidycat → Settings → Import). Category becomes the tag; Fraidycat finds each site's feed itself." },
    Format { id: "opml", name: "OPML (feed readers)", ext: "opml", mime: "text/x-opml",
        help: "Outline for feed readers such as Fraidycat, FreshRSS, Miniflux, Feedly, Inoreader, NetNewsWire, Thunderbird. Site URLs are given; readers discover the feeds." },
    Format { id: "csv", name: "CSV (spreadsheets, Raindrop.io)", ext: "csv", mime: "text/csv",
        help: "Columns url, title, note, folder, tags, created, category, section. Opens in any spreadsheet; Raindrop.io imports it directly." },
    Format { id: "md", name: "Markdown", ext: "md", mime: "text/markdown",
        help: "Headings per category and section with link lists — for READMEs, Obsidian, Logseq or an awesome-list." },
    Format { id: "txt", name: "Plain URL list", ext: "txt", mime: "text/plain",
        help: "One URL per line, for scripts, wget/curl, archivers and link checkers." },
    Format { id: "json", name: "OpenWeb Directory JSON", ext: "json", mime: "application/json",
        help: "This app's own format: share it, keep it in Git, or import it into another copy of OpenWeb Directory." },
];

pub fn format(id: &str) -> Option<Format> {
    FORMATS
        .iter()
        .copied()
        .find(|f| f.id == id)
        .or_else(|| FORMATS.iter().copied().find(|f| f.ext == id))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn title_of(l: &Link) -> &str {
    if l.title.is_empty() {
        &l.url
    } else {
        &l.title
    }
}

/// Group links (already ordered) by category, then section, keeping order.
fn grouped(links: &[Link]) -> Vec<(&str, Vec<(&str, Vec<&Link>)>)> {
    let mut out: Vec<(&str, Vec<(&str, Vec<&Link>)>)> = vec![];
    for l in links {
        if out.last().map(|c| c.0) != Some(l.category.as_str()) {
            out.push((&l.category, vec![]));
        }
        let secs = &mut out.last_mut().unwrap().1;
        match secs.iter_mut().find(|s| s.0 == l.section) {
            Some(s) => s.1.push(l),
            None => secs.push((&l.section, vec![l])),
        }
    }
    out
}

pub fn render(fmt: &str, links: &[Link], descs: &HashMap<String, String>, title: &str) -> String {
    match fmt {
        "firefox-json" => firefox_json(links, title),
        "fraidycat" => fraidycat(links),
        "opml" => opml(links, title),
        "csv" => csv_out(links),
        "md" => markdown(links, descs, title),
        "txt" => {
            links
                .iter()
                .map(|l| l.url.as_str())
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        }
        "json" => openweb_json(links, descs, title),
        _ => netscape(links, title),
    }
}

pub fn netscape(links: &[Link], title: &str) -> String {
    let t = now();
    let mut o = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<!-- This is an automatically generated file.\n     It will be read and overwritten.\n     DO NOT EDIT! -->\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
    );
    o += &format!(
        "    <DT><H3 ADD_DATE=\"{t}\" LAST_MODIFIED=\"{t}\">{}</H3>\n    <DL><p>\n",
        esc(title)
    );
    for (cat, secs) in grouped(links) {
        o += &format!(
            "        <DT><H3 ADD_DATE=\"{t}\">{}</H3>\n        <DL><p>\n",
            esc(cat)
        );
        for (sec, ls) in secs {
            let parts: Vec<&str> = sec.split(PATH_SEP).collect();
            let depth = parts.len();
            for (i, p) in parts.iter().enumerate() {
                let pad = "    ".repeat(3 + i);
                o += &format!(
                    "{pad}<DT><H3 ADD_DATE=\"{t}\">{}</H3>\n{pad}<DL><p>\n",
                    esc(p)
                );
            }
            let pad = "    ".repeat(3 + depth);
            for l in ls {
                let tags = if l.tags.is_empty() {
                    String::new()
                } else {
                    format!(" TAGS=\"{}\"", esc(&l.tags.join(",")))
                };
                o += &format!(
                    "{pad}<DT><A HREF=\"{}\" ADD_DATE=\"{}\"{tags}>{}</A>\n",
                    esc(&l.url),
                    l.added_at,
                    esc(title_of(l))
                );
                if !l.description.is_empty() {
                    o += &format!("{pad}<DD>{}\n", esc(&l.description));
                }
            }
            for i in (0..depth).rev() {
                o += &format!("{}</DL><p>\n", "    ".repeat(3 + i));
            }
        }
        o += "        </DL><p>\n";
    }
    o += "    </DL><p>\n</DL><p>\n";
    o
}

/// Firefox "bookmarks-*.json" backup: everything goes into one folder in the Bookmarks Menu.
pub fn firefox_json(links: &[Link], title: &str) -> String {
    let us = now() * 1_000_000;
    let mut id: i64 = 100;
    let mut next = |prefix: &str| {
        id += 1;
        (
            id,
            format!("{prefix}{id:0>9}")
                .chars()
                .take(12)
                .collect::<String>(),
        )
    };
    let folder = |title: &str, (id, guid): (i64, String), index: usize, children: Vec<Value>| {
        json!({"guid": guid, "title": title, "index": index, "dateAdded": us, "lastModified": us, "id": id,
               "typeCode": 2, "type": "text/x-moz-place-container", "children": children})
    };
    let mut cats_v = vec![];
    for (ci, (cat, secs)) in grouped(links).into_iter().enumerate() {
        let mut secs_v = vec![];
        for (si, (sec, ls)) in secs.into_iter().enumerate() {
            let mut lv = vec![];
            for (li, l) in ls.iter().enumerate() {
                let (lid, guid) = next("owl");
                let mut m = json!({"guid": guid, "title": title_of(l), "index": li, "dateAdded": l.added_at * 1_000_000,
                    "lastModified": us, "id": lid, "typeCode": 1, "type": "text/x-moz-place", "uri": l.url});
                if !l.tags.is_empty() {
                    m["tags"] = json!(l.tags.join(","));
                }
                lv.push(m);
            }
            // Nested section paths become nested folders.
            let parts: Vec<&str> = sec.split(PATH_SEP).collect();
            let mut node = folder(
                parts.last().unwrap(),
                next("ows"),
                if parts.len() == 1 { si } else { 0 },
                lv,
            );
            for p in parts[..parts.len() - 1].iter().rev() {
                node = folder(p, next("ows"), si, vec![node]);
            }
            secs_v.push(node);
        }
        cats_v.push(folder(cat, next("owc"), ci, secs_v));
    }
    let top = folder(title, next("owt"), 0, cats_v);
    let root = |guid: &str, root: &str, title: &str, idx: usize, id: i64, children: Vec<Value>| {
        json!({"guid": guid, "title": title, "index": idx, "dateAdded": us, "lastModified": us, "id": id,
               "typeCode": 2, "type": "text/x-moz-place-container", "root": root, "children": children})
    };
    let doc = json!({
        "guid": "root________", "title": "", "index": 0, "dateAdded": us, "lastModified": us, "id": 1,
        "typeCode": 2, "type": "text/x-moz-place-container", "root": "placesRoot",
        "children": [
            root("menu________", "bookmarksMenuFolder", "menu", 0, 2, vec![top]),
            root("toolbar_____", "toolbarFolder", "toolbar", 1, 3, vec![]),
            root("unfiled_____", "unfiledBookmarksFolder", "unfiled", 3, 5, vec![]),
            root("mobile______", "mobileFolder", "mobile", 4, 6, vec![]),
        ]
    });
    serde_json::to_string(&doc).unwrap_or_default()
}

fn fnv(s: &str) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h
}

/// Fraidycat export: {"follows": {"<host>-<hash>": {url, title, tags, importance, editedAt}}}
pub fn fraidycat(links: &[Link]) -> String {
    let mut m = Map::new();
    let iso = iso_now();
    for l in links {
        let host = url::Url::parse(&l.url)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_string())
            })
            .unwrap_or_default();
        let mut tags = vec![l.category.clone()];
        tags.extend(l.tags.iter().cloned());
        m.insert(
            format!("{host}-{:08x}", fnv(&l.url)),
            json!({"url": l.url, "title": title_of(l), "tags": tags, "importance": 0, "editedAt": iso}),
        );
    }
    serde_json::to_string_pretty(&json!({"follows": m})).unwrap_or_default()
}

fn iso_now() -> String {
    // Civil date from Unix time (Howard Hinnant's algorithm), to avoid a date-time dependency.
    let t = now();
    let (days, secs) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

pub fn opml(links: &[Link], title: &str) -> String {
    let mut o = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head><title>{}</title><dateCreated>{}</dateCreated></head>\n  <body>\n",
        esc(title),
        iso_now()
    );
    for (cat, secs) in grouped(links) {
        o += &format!("    <outline text=\"{0}\" title=\"{0}\">\n", esc(cat));
        for (sec, ls) in secs {
            o += &format!("      <outline text=\"{0}\" title=\"{0}\">\n", esc(sec));
            for l in ls {
                let t = esc(title_of(l));
                let desc = if l.description.is_empty() {
                    String::new()
                } else {
                    format!(" description=\"{}\"", esc(&l.description))
                };
                o += &format!(
                    "        <outline type=\"rss\" text=\"{t}\" title=\"{t}\" xmlUrl=\"{u}\" htmlUrl=\"{u}\"{desc}/>\n",
                    u = esc(&l.url)
                );
            }
            o += "      </outline>\n";
        }
        o += "    </outline>\n";
    }
    o + "  </body>\n</opml>\n"
}

pub fn csv_out(links: &[Link]) -> String {
    let mut w = csv::Writer::from_writer(vec![]);
    let _ = w.write_record([
        "url", "title", "note", "folder", "tags", "created", "category", "section",
    ]);
    for l in links {
        let folder = format!(
            "{}/{}",
            l.category.replace('/', "-"),
            l.section.replace('/', "-").replace(PATH_SEP, "/")
        );
        let _ = w.write_record([
            l.url.as_str(),
            title_of(l),
            &l.description,
            &folder,
            &l.tags.join(","),
            &l.added_at.to_string(),
            &l.category,
            &l.section,
        ]);
    }
    String::from_utf8(w.into_inner().unwrap_or_default()).unwrap_or_default()
}

pub fn markdown(links: &[Link], descs: &HashMap<String, String>, title: &str) -> String {
    let md = |s: &str| s.replace('[', "\\[").replace(']', "\\]");
    let mut o = format!("# {title}\n\n");
    let g = grouped(links);
    for (cat, _) in &g {
        o += &format!("- [{}](#{})\n", md(cat), slug(cat));
    }
    for (cat, secs) in g {
        o += &format!("\n## {cat}\n\n");
        if let Some(d) = descs.get(cat) {
            o += &format!("{d}\n\n");
        }
        for (sec, ls) in secs {
            o += &format!("### {sec}\n\n");
            for l in ls {
                o += &format!(
                    "- [{}]({})",
                    md(title_of(l)),
                    l.url.replace(' ', "%20").replace(')', "%29")
                );
                if !l.description.is_empty() {
                    o += &format!(" — {}", l.description);
                }
                o += "\n";
            }
            o += "\n";
        }
    }
    o
}

fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_alphanumeric() {
            o.push(c);
        } else if c == ' ' || c == '-' {
            o.push('-');
        }
    }
    o
}

pub fn openweb_json(links: &[Link], descs: &HashMap<String, String>, title: &str) -> String {
    let mut cats = vec![];
    for (cat, secs) in grouped(links) {
        let sv: Vec<Value> = secs
            .into_iter()
            .map(|(sec, ls)| {
                let lv: Vec<Value> = ls
                    .iter()
                    .map(|l| {
                        let mut m = Map::new();
                        m.insert("url".into(), json!(l.url));
                        if !l.title.is_empty() {
                            m.insert("title".into(), json!(l.title));
                        }
                        if !l.description.is_empty() {
                            m.insert("description".into(), json!(l.description));
                        }
                        if !l.tags.is_empty() {
                            m.insert("tags".into(), json!(l.tags));
                        }
                        if l.broken {
                            m.insert("broken".into(), json!(true));
                        }
                        Value::Object(m)
                    })
                    .collect();
                json!({"name": sec, "links": lv})
            })
            .collect();
        let mut c = Map::new();
        c.insert("name".into(), json!(cat));
        if let Some(d) = descs.get(cat) {
            c.insert("description".into(), json!(d));
        }
        c.insert("sections".into(), Value::Array(sv));
        cats.push(Value::Object(c));
    }
    let doc = json!({"format": "openweb-directory", "version": 1, "title": title,
                     "exported": iso_now(), "categories": cats});
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::parse;
    fn l(id: i64, u: &str, c: &str, s: &str) -> Link {
        Link {
            id,
            url: u.into(),
            title: format!("T{id}"),
            category: c.into(),
            section: s.into(),
            ..Default::default()
        }
    }
    #[test]
    fn round_trips() {
        let v = vec![
            l(1, "https://a.org/", "Cat", "Sec › Sub"),
            l(2, "https://b.org/", "Cat", "Two"),
            l(3, "https://c.org/", "Other", "S"),
        ];
        let d = HashMap::new();
        for f in ["html", "firefox-json", "opml", "csv", "json"] {
            let out = render(f, &v, &d, "OpenWeb Directory");
            let p = parse(&format!("x.{}", format(f).unwrap().ext), &out).unwrap();
            assert_eq!(p.links.len(), 3, "{f}");
            assert_eq!(
                (p.links[0].category.as_str(), p.links[0].section.as_str()),
                ("Cat", "Sec › Sub"),
                "{f}"
            );
        }
        let fr = render("fraidycat", &v, &d, "x");
        assert_eq!(parse("f.json", &fr).unwrap().links.len(), 3);
        assert!(iso_now().len() == 24);
        assert_eq!(format("json").unwrap().id, "json");
        assert_eq!(format("markdown").map(|f| f.id), None);
    }
}
