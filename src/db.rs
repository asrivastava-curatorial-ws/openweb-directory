//! SQLite storage for the link library.

use crate::model::{now, url_key, Link, NewLink, Scope};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use std::path::Path;

pub struct Store {
    conn: Connection,
}

#[derive(Serialize, Debug, Default, Clone)]
pub struct ImportReport {
    pub format: String,
    pub read: usize,
    pub added: usize,
    pub updated: usize,
    pub skipped_duplicates: usize,
    pub invalid: usize,
}

#[derive(Serialize, Debug)]
pub struct CategoryInfo {
    pub name: String,
    pub description: String,
    pub count: i64,
    pub sections: i64,
}

#[derive(Serialize, Debug)]
pub struct SectionInfo {
    pub name: String,
    pub count: i64,
}

#[derive(Serialize, Debug)]
pub struct Stats {
    pub links: i64,
    pub categories: i64,
    pub sections: i64,
    pub broken: i64,
}

#[derive(Default, Debug, Clone)]
pub struct Query {
    pub category: Option<String>,
    pub section: Option<String>,
    pub q: Option<String>,
    pub offset: i64,
    pub limit: i64,
}

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS links (
    id          INTEGER PRIMARY KEY,
    url         TEXT NOT NULL,
    key         TEXT NOT NULL UNIQUE,
    title       TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    category    TEXT NOT NULL,
    section     TEXT NOT NULL,
    tags        TEXT NOT NULL DEFAULT '',
    broken      INTEGER NOT NULL DEFAULT 0,
    added_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS links_cat_sec ON links(category, section, id);
CREATE TABLE IF NOT EXISTS categories (
    name        TEXT PRIMARY KEY,
    description TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v TEXT NOT NULL);
INSERT OR IGNORE INTO meta(k, v) VALUES ('schema', '1');
"#;

fn row_to_link(r: &Row) -> rusqlite::Result<Link> {
    let tags: String = r.get(7)?;
    Ok(Link {
        id: r.get(0)?,
        url: r.get(1)?,
        title: r.get(2)?,
        description: r.get(3)?,
        category: r.get(4)?,
        section: r.get(5)?,
        broken: r.get::<_, i64>(6)? != 0,
        tags: tags
            .split('\u{1f}')
            .filter(|t| !t.is_empty())
            .map(String::from)
            .collect(),
        added_at: r.get(8)?,
    })
}

const COLS: &str = "id, url, title, description, category, section, broken, tags, added_at";

/// SQL condition for a scope, using JSON parameters ?1 (categories), ?2 (sections) and ?3 (ids).
fn scope_sql(s: &Scope) -> (String, [String; 3]) {
    if s.all {
        return (
            "(?1 IS NOT NULL AND ?2 IS NOT NULL AND ?3 IS NOT NULL)".into(),
            [String::from("[]"), "[]".into(), "[]".into()],
        );
    }
    let cats = serde_json::to_string(&s.categories).unwrap_or_else(|_| "[]".into());
    let secs: Vec<String> = s
        .sections
        .iter()
        .map(|(c, x)| format!("{c}\u{1f}{x}"))
        .collect();
    let secs = serde_json::to_string(&secs).unwrap_or_else(|_| "[]".into());
    let ids = serde_json::to_string(&s.ids).unwrap_or_else(|_| "[]".into());
    (
        "(category IN (SELECT value FROM json_each(?1)) \
          OR (category || char(31) || section) IN (SELECT value FROM json_each(?2)) \
          OR id IN (SELECT value FROM json_each(?3)))"
            .into(),
        [cats, secs, ids],
    )
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    #[cfg(test)]
    pub fn memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Insert many links in one transaction. Existing URLs are skipped, or moved and
    /// refreshed when `update` is true.
    pub fn insert_many(
        &mut self,
        links: Vec<NewLink>,
        update: bool,
        report: &mut ImportReport,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut find = tx.prepare_cached("SELECT id FROM links WHERE key = ?1")?;
            let mut ins = tx.prepare_cached(
                "INSERT INTO links(url, key, title, description, category, section, tags, broken, added_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            let mut upd = tx.prepare_cached(
                "UPDATE links SET category = ?2, section = ?3, \
                   title = CASE WHEN ?4 <> '' THEN ?4 ELSE title END, \
                   description = CASE WHEN ?5 <> '' THEN ?5 ELSE description END, \
                   tags = CASE WHEN ?6 <> '' THEN ?6 ELSE tags END, broken = ?7 WHERE id = ?1",
            )?;
            let t = now();
            for l in links {
                report.read += 1;
                let Some((clean, key)) = url_key(&l.url) else {
                    report.invalid += 1;
                    continue;
                };
                let tags = l.tags.join("\u{1f}");
                match find.query_row([&key], |r| r.get::<_, i64>(0)).optional()? {
                    Some(id) if update => {
                        upd.execute(params![
                            id,
                            l.category,
                            l.section,
                            l.title,
                            l.description,
                            tags,
                            l.broken as i64
                        ])?;
                        report.updated += 1;
                    }
                    Some(_) => report.skipped_duplicates += 1,
                    None => {
                        ins.execute(params![
                            clean,
                            key,
                            l.title,
                            l.description,
                            l.category,
                            l.section,
                            tags,
                            l.broken as i64,
                            t
                        ])?;
                        report.added += 1;
                    }
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_category_descriptions(&mut self, items: &[(String, String)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (name, desc) in items {
            tx.execute(
                "INSERT INTO categories(name, description) VALUES (?1, ?2) \
                 ON CONFLICT(name) DO UPDATE SET description = CASE WHEN excluded.description <> '' THEN excluded.description ELSE description END",
                params![name, desc],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn category_descriptions(&self) -> Result<Vec<(String, String)>> {
        let mut st = self
            .conn
            .prepare("SELECT name, description FROM categories WHERE description <> ''")?;
        let v = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn add(&mut self, l: NewLink) -> Result<Option<Link>> {
        let mut rep = ImportReport::default();
        let url = l.url.clone();
        self.insert_many(vec![l], false, &mut rep)?;
        if rep.invalid > 0 {
            anyhow::bail!("not a valid web address: {url}");
        }
        if rep.added == 0 {
            return Ok(None);
        }
        let id = self.conn.last_insert_rowid();
        self.get(id)
    }

    pub fn get(&self, id: i64) -> Result<Option<Link>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {COLS} FROM links WHERE id = ?1"),
                [id],
                row_to_link,
            )
            .optional()?)
    }

    pub fn update(&mut self, id: i64, l: NewLink) -> Result<Option<Link>> {
        let (clean, key) = url_key(&l.url).context("not a valid web address")?;
        let clash: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM links WHERE key = ?1 AND id <> ?2",
                params![key, id],
                |r| r.get(0),
            )
            .optional()?;
        if clash.is_some() {
            anyhow::bail!("another link already has this address");
        }
        self.conn.execute(
            "UPDATE links SET url=?2, key=?3, title=?4, description=?5, category=?6, section=?7, tags=?8, broken=?9 WHERE id=?1",
            params![id, clean, key, l.title, l.description, l.category, l.section, l.tags.join("\u{1f}"), l.broken as i64],
        )?;
        self.get(id)
    }

    pub fn categories(&self) -> Result<Vec<CategoryInfo>> {
        let mut st = self.conn.prepare(
            "SELECT l.category, COALESCE(c.description, ''), COUNT(*), COUNT(DISTINCT l.section) \
             FROM links l LEFT JOIN categories c ON c.name = l.category \
             GROUP BY l.category ORDER BY l.category COLLATE NOCASE",
        )?;
        let v = st
            .query_map([], |r| {
                Ok(CategoryInfo {
                    name: r.get(0)?,
                    description: r.get(1)?,
                    count: r.get(2)?,
                    sections: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    /// Sections of a category, in the order they were first added.
    pub fn sections(&self, category: &str) -> Result<Vec<SectionInfo>> {
        let mut st = self.conn.prepare(
            "SELECT section, COUNT(*) FROM links WHERE category = ?1 GROUP BY section ORDER BY MIN(id)",
        )?;
        let v = st
            .query_map([category], |r| {
                Ok(SectionInfo {
                    name: r.get(0)?,
                    count: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    /// Links matching a category/section filter and/or a search; returns (page, total).
    pub fn links(&self, q: &Query) -> Result<(Vec<Link>, i64)> {
        let mut conds = vec!["1".to_string()];
        let mut args: Vec<String> = vec![];
        if let Some(c) = &q.category {
            args.push(c.clone());
            conds.push(format!("category = ?{}", args.len()));
        }
        if let Some(s) = &q.section {
            args.push(s.clone());
            conds.push(format!("section = ?{}", args.len()));
        }
        if let Some(text) = q.q.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            for word in text.split_whitespace().take(8) {
                let w = word
                    .to_lowercase()
                    .replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_");
                args.push(format!("%{w}%"));
                let n = args.len();
                conds.push(format!(
                    "(lower(title) LIKE ?{n} ESCAPE '\\' OR lower(description) LIKE ?{n} ESCAPE '\\' \
                      OR lower(url) LIKE ?{n} ESCAPE '\\' OR lower(section) LIKE ?{n} ESCAPE '\\' \
                      OR lower(category) LIKE ?{n} ESCAPE '\\' OR lower(tags) LIKE ?{n} ESCAPE '\\')"
                ));
            }
        }
        let wh = conds.join(" AND ");
        let p = rusqlite::params_from_iter(args.iter());
        let total: i64 =
            self.conn
                .query_row(&format!("SELECT COUNT(*) FROM links WHERE {wh}"), p, |r| {
                    r.get(0)
                })?;
        let limit = if q.limit <= 0 { 200 } else { q.limit.min(5000) };
        let sql = format!(
            "SELECT {COLS} FROM links WHERE {wh} ORDER BY category COLLATE NOCASE, id LIMIT {limit} OFFSET {}",
            q.offset.max(0)
        );
        let mut st = self.conn.prepare(&sql)?;
        let v = st
            .query_map(rusqlite::params_from_iter(args.iter()), row_to_link)?
            .collect::<rusqlite::Result<_>>()?;
        Ok((v, total))
    }

    /// All links in a scope, ordered by category, then section in first-added order, then id.
    pub fn select(&self, s: &Scope) -> Result<Vec<Link>> {
        let (cond, a) = scope_sql(s);
        let sql = format!(
            "SELECT {COLS} FROM links l WHERE {cond} ORDER BY category COLLATE NOCASE, \
             (SELECT MIN(id) FROM links x WHERE x.category = l.category AND x.section = l.section), id"
        );
        let mut st = self.conn.prepare(&sql)?;
        let v = st
            .query_map(params![a[0], a[1], a[2]], row_to_link)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn count(&self, s: &Scope) -> Result<i64> {
        let (cond, a) = scope_sql(s);
        Ok(self.conn.query_row(
            &format!("SELECT COUNT(*) FROM links WHERE {cond}"),
            params![a[0], a[1], a[2]],
            |r| r.get(0),
        )?)
    }

    /// Remove every link in the scope; returns how many were removed.
    pub fn delete(&mut self, s: &Scope) -> Result<usize> {
        if s.is_empty() {
            return Ok(0);
        }
        let (cond, a) = scope_sql(s);
        let n = self.conn.execute(
            &format!("DELETE FROM links WHERE {cond}"),
            params![a[0], a[1], a[2]],
        )?;
        self.conn.execute(
            "DELETE FROM categories WHERE name NOT IN (SELECT DISTINCT category FROM links)",
            [],
        )?;
        Ok(n)
    }

    /// Move links in a scope to another category/section.
    pub fn move_to(&mut self, s: &Scope, category: &str, section: &str) -> Result<usize> {
        let (cond, a) = scope_sql(s);
        Ok(self.conn.execute(
            &format!("UPDATE links SET category = ?4, section = ?5 WHERE {cond}"),
            params![a[0], a[1], a[2], category, section],
        )?)
    }

    pub fn rename_section(
        &mut self,
        category: &str,
        from: &str,
        to_cat: &str,
        to: &str,
    ) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE links SET category = ?3, section = ?4 WHERE category = ?1 AND section = ?2",
            params![category, from, to_cat, to],
        )?)
    }

    pub fn rename_category(&mut self, from: &str, to: &str) -> Result<usize> {
        let n = self.conn.execute(
            "UPDATE links SET category = ?2 WHERE category = ?1",
            params![from, to],
        )?;
        self.conn.execute(
            "UPDATE OR IGNORE categories SET name = ?2 WHERE name = ?1",
            params![from, to],
        )?;
        Ok(n)
    }

    pub fn stats(&self) -> Result<Stats> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*), COUNT(DISTINCT category), COUNT(DISTINCT category || char(31) || section), \
             COALESCE(SUM(broken), 0) FROM links",
            [],
            |r| Ok(Stats { links: r.get(0)?, categories: r.get(1)?, sections: r.get(2)?, broken: r.get(3)? }),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn nl(u: &str, c: &str, s: &str) -> NewLink {
        NewLink {
            url: u.into(),
            category: c.into(),
            section: s.into(),
            ..Default::default()
        }
    }
    #[test]
    fn insert_dedupe_delete() {
        let mut st = Store::memory().unwrap();
        let mut r = ImportReport::default();
        st.insert_many(
            vec![
                nl("https://a.org", "A", "x"),
                nl("http://www.a.org/", "B", "y"),
                nl("https://b.org", "A", "z"),
                nl("nonsense", "A", "z"),
            ],
            false,
            &mut r,
        )
        .unwrap();
        assert_eq!((r.added, r.skipped_duplicates, r.invalid), (2, 1, 1));
        assert_eq!(st.sections("A").unwrap().len(), 2);
        let n = st
            .delete(&Scope {
                sections: vec![("A".into(), "z".into())],
                ..Default::default()
            })
            .unwrap();
        assert_eq!(n, 1);
        let (v, t) = st
            .links(&Query {
                q: Some("a.org".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!((v.len(), t), (1, 1));
        assert_eq!(st.stats().unwrap().links, 1);
        let all = Scope {
            all: true,
            ..Default::default()
        };
        assert_eq!(st.select(&all).unwrap().len(), 1);
        assert_eq!(st.count(&all).unwrap(), 1);
        assert_eq!(st.move_to(&all, "C", "D").unwrap(), 1);
        assert_eq!(st.delete(&all).unwrap(), 1);
    }
}
