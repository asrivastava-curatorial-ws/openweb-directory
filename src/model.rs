//! Shared data types and URL normalisation.

use serde::{Deserialize, Serialize};
use url::Url;

pub const DEFAULT_CATEGORY: &str = "Unsorted";
pub const DEFAULT_SECTION: &str = "General";
/// Separator used when a section is made of several nested folder names.
pub const PATH_SEP: &str = " › ";

/// A link stored in the library.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Link {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub section: String,
    pub tags: Vec<String>,
    pub broken: bool,
    pub added_at: i64,
}

/// A link that is about to be added (from an import or the "Add link" form).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct NewLink {
    pub url: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub section: String,
    pub tags: Vec<String>,
    pub broken: bool,
}

impl NewLink {
    /// Fill empty category/section with defaults and trim whitespace everywhere.
    pub fn tidy(mut self, def_cat: &str, def_sec: &str) -> Self {
        let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        self.url = self.url.trim().to_string();
        self.title = clean(&self.title);
        self.description = clean(&self.description);
        self.category = clean(&self.category);
        self.section = clean(&self.section);
        if self.category.is_empty() {
            self.category = def_cat.to_string();
        }
        if self.section.is_empty() {
            self.section = def_sec.to_string();
        }
        self.tags = self
            .tags
            .iter()
            .map(|t| clean(t))
            .filter(|t| !t.is_empty())
            .collect();
        self
    }
}

/// Which links an export or bulk removal applies to. Everything listed is combined (union).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Scope {
    pub all: bool,
    pub categories: Vec<String>,
    /// Pairs of [category, section].
    pub sections: Vec<(String, String)>,
    pub ids: Vec<i64>,
}

impl Scope {
    pub fn is_empty(&self) -> bool {
        !self.all && self.categories.is_empty() && self.sections.is_empty() && self.ids.is_empty()
    }
}

const TRACKING: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
    "fbclid",
    "gclid",
    "mc_cid",
    "mc_eid",
    "ref_src",
    "igshid",
    "si",
];

/// Query parameters that carry credentials. They are removed so that exports never share someone's keys.
const CREDENTIALS: &[&str] = &[
    "access_token",
    "token",
    "api_key",
    "apikey",
    "auth",
    "auth_token",
    "client_secret",
    "secret",
    "signature",
    "sig",
    "password",
    "passwd",
    "casa_token",
    "jwt",
    "session",
    "sessionid",
    "sid",
];

/// Values shaped like well-known API keys or signed tokens (Mapbox, Google, AWS, GitHub, Slack, Stripe, JWT).
fn looks_secret(v: &str) -> bool {
    [
        concat!("sk", ".eyJ"),
        concat!("pk", ".eyJ"),
        concat!("tk", ".eyJ"),
        "AIza",
        "AKIA",
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "ghr_",
        "xoxb-",
        "xoxp-",
        "sk_live_",
        "rk_live_",
        "glpat-",
    ]
    .iter()
    .any(|p| v.starts_with(p))
        || (v.starts_with("eyJ") && v.matches('.').count() == 2)
}

/// Parse and normalise a URL. Returns (clean URL to store, de-duplication key).
/// The key ignores the scheme, a leading `www.`, a trailing slash, the fragment,
/// tracking parameters and the order of query parameters.
pub fn url_key(raw: &str) -> Option<(String, String)> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.starts_with("javascript:")
        || raw.starts_with("place:")
        || raw.starts_with("data:")
    {
        return None;
    }
    let mut u = match Url::parse(raw) {
        Ok(u) => u,
        Err(_) => {
            if raw.contains(' ') || !raw.contains('.') {
                return None;
            }
            Url::parse(&format!("https://{raw}")).ok()?
        }
    };
    if !matches!(
        u.scheme(),
        "http" | "https" | "ftp" | "ftps" | "gopher" | "gemini" | "ipfs" | "ipns"
    ) {
        return None;
    }
    let host = u.host_str()?.to_lowercase();
    if host.is_empty() {
        return None;
    }
    let mut pairs: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, v)| {
            let k = k.to_lowercase();
            !TRACKING.contains(&k.as_str())
                && !CREDENTIALS.contains(&k.as_str())
                && !looks_secret(v)
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if pairs.is_empty() {
        u.set_query(None);
    } else {
        let q = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs.iter())
            .finish();
        u.set_query(Some(&q));
    }
    u.set_fragment(None);
    let clean = u.to_string();
    let path = u.path().trim_end_matches('/').to_lowercase();
    let mut key = format!("{}{}", host.trim_start_matches("www."), path);
    if let Some(p) = u.port() {
        key = format!("{}:{}{}", host.trim_start_matches("www."), p, path);
    }
    if !pairs.is_empty() {
        pairs.sort();
        let q = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs.iter())
            .finish();
        key.push('?');
        key.push_str(&q.to_lowercase());
    }
    Some((clean, key))
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_ignore_noise() {
        let a = url_key("https://www.Example.com/Path/?b=2&a=1&utm_source=x#frag").unwrap();
        let b = url_key("http://example.com/path?a=1&b=2").unwrap();
        assert_eq!(a.1, b.1);
        assert!(!a.0.contains("utm_source"));
        assert!(url_key("javascript:alert(1)").is_none());
        assert_eq!(url_key("example.org").unwrap().1, "example.org");
        let u = format!(
            "https://api.example.com/map?style=x&access_token={}&key={}",
            ["pk", "eyJabc"].join("."),
            ["AI", "zaSyB21"].concat()
        );
        let (clean, _) = url_key(&u).unwrap();
        assert_eq!(clean, "https://api.example.com/map?style=x");
    }
}
