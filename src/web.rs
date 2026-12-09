//! Local web UI and JSON API (bound to 127.0.0.1 only).

use crate::db::{ImportReport, Query, Store};
use crate::export::{self, FORMATS};
use crate::import;
use crate::model::{NewLink, Scope, DEFAULT_CATEGORY, DEFAULT_SECTION};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query as Q, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type Shared = Arc<Mutex<Store>>;

/// Asks the user where to save a file (desktop app); returns None when cancelled.
pub type SaveHook = Arc<dyn Fn(String) -> Option<std::path::PathBuf> + Send + Sync>;

/// How the server is being used: in a normal browser, or inside the desktop window.
#[derive(Clone, Default)]
pub struct Options {
    pub desktop: bool,
    pub save: Option<SaveHook>,
    pub db_path: std::path::PathBuf,
}

const INDEX: &str = include_str!("../assets/index.html");
const FONT_R: &[u8] = include_bytes!("../assets/JetBrainsMono-Regular.woff2");
const FONT_B: &[u8] = include_bytes!("../assets/JetBrainsMono-Bold.woff2");

struct ApiError(anyhow::Error);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": format!("{:#}", self.0)})),
        )
            .into_response()
    }
}
impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(e: E) -> Self {
        ApiError(e.into())
    }
}
type R<T> = Result<T, ApiError>;

async fn blocking<T: Send + 'static>(
    st: &Shared,
    f: impl FnOnce(&mut Store) -> anyhow::Result<T> + Send + 'static,
) -> R<T> {
    let st = st.clone();
    let out = tokio::task::spawn_blocking(move || {
        let mut g = st.lock().map_err(|_| anyhow::anyhow!("library is busy"))?;
        f(&mut g)
    })
    .await
    .map_err(|e| anyhow::anyhow!(e))??;
    Ok(out)
}

pub fn router(store: Store) -> Router {
    router_with(store, Options::default())
}

pub fn router_with(store: Store, opts: Options) -> Router {
    let st: Shared = Arc::new(Mutex::new(store));
    Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/font/regular.woff2", get(|| async { font(FONT_R) }))
        .route("/font/bold.woff2", get(|| async { font(FONT_B) }))
        .route("/api/env", get(env))
        .route("/api/open", post(open_external))
        .route("/api/stats", get(stats))
        .route("/api/formats", get(|| async { Json(FORMATS) }))
        .route("/api/categories", get(categories))
        .route("/api/sections", get(sections))
        .route("/api/links", get(links).post(add))
        .route(
            "/api/links/{id}",
            axum::routing::put(update).delete(delete_one),
        )
        .route("/api/delete", post(delete))
        .route("/api/count", post(count))
        .route("/api/move", post(move_to))
        .route("/api/rename", post(rename))
        .route("/api/import", post(import_file))
        .route("/api/export", post(export_file))
        .layer(DefaultBodyLimit::max(512 * 1024 * 1024))
        .layer(Extension(Arc::new(opts)))
        .layer(middleware::from_fn(local_only))
        .with_state(st)
}

/// Only answer requests addressed to this machine and made by this app's own page. This blocks
/// other websites open in the browser from reading or changing the library (CSRF, DNS rebinding).
async fn local_only(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
        .to_string();
    let host_ok = host.starts_with("127.0.0.1:")
        || host.starts_with("localhost:")
        || host == "127.0.0.1"
        || host == "localhost";
    let origin_ok = match req
        .headers()
        .get(header::ORIGIN)
        .and_then(|o| o.to_str().ok())
    {
        None => true,
        Some(o) => {
            o == format!("http://{host}") || o == "null" && req.method() == axum::http::Method::GET
        }
    };
    if !host_ok || !origin_ok {
        return (
            StatusCode::FORBIDDEN,
            "OpenWeb Directory only accepts requests from its own window.",
        )
            .into_response();
    }
    next.run(req).await
}

async fn env(Extension(o): Extension<Arc<Options>>) -> impl IntoResponse {
    Json(
        json!({"desktop": o.desktop, "version": env!("CARGO_PKG_VERSION"), "library": o.db_path.display().to_string()}),
    )
}

#[derive(Deserialize)]
struct OpenReq {
    url: String,
}
/// Open a link in the system browser (used by the desktop window).
async fn open_external(Json(r): Json<OpenReq>) -> R<impl IntoResponse> {
    let u = url::Url::parse(&r.url)?;
    if !matches!(u.scheme(), "http" | "https" | "ftp" | "gemini") {
        return Err(anyhow::anyhow!("only web addresses can be opened").into());
    }
    webbrowser::open(u.as_str())?;
    Ok(Json(json!({"opened": true})))
}

fn font(b: &'static [u8]) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "font/woff2"),
            (header::CACHE_CONTROL, "max-age=31536000"),
        ],
        b,
    )
}

async fn stats(State(st): State<Shared>) -> R<impl IntoResponse> {
    Ok(Json(blocking(&st, |s| s.stats()).await?))
}
async fn categories(State(st): State<Shared>) -> R<impl IntoResponse> {
    Ok(Json(blocking(&st, |s| s.categories()).await?))
}

#[derive(Deserialize)]
struct CatQ {
    category: String,
}
async fn sections(State(st): State<Shared>, Q(q): Q<CatQ>) -> R<impl IntoResponse> {
    Ok(Json(blocking(&st, move |s| s.sections(&q.category)).await?))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LinksQ {
    category: Option<String>,
    section: Option<String>,
    q: Option<String>,
    offset: i64,
    limit: i64,
}
async fn links(State(st): State<Shared>, Q(q): Q<LinksQ>) -> R<impl IntoResponse> {
    let query = Query {
        category: q.category,
        section: q.section,
        q: q.q,
        offset: q.offset,
        limit: q.limit,
    };
    let (items, total) = blocking(&st, move |s| s.links(&query)).await?;
    Ok(Json(json!({"total": total, "items": items})))
}

async fn add(State(st): State<Shared>, Json(l): Json<NewLink>) -> R<impl IntoResponse> {
    let l = l.tidy(DEFAULT_CATEGORY, DEFAULT_SECTION);
    let r = blocking(&st, move |s| s.add(l)).await?;
    Ok(match r {
        Some(link) => Json(json!({"added": true, "link": link})),
        None => {
            Json(json!({"added": false, "reason": "This address is already in your directory."}))
        }
    })
}

async fn update(
    State(st): State<Shared>,
    Path(id): Path<i64>,
    Json(l): Json<NewLink>,
) -> R<impl IntoResponse> {
    let l = l.tidy(DEFAULT_CATEGORY, DEFAULT_SECTION);
    Ok(Json(blocking(&st, move |s| s.update(id, l)).await?))
}

async fn delete_one(State(st): State<Shared>, Path(id): Path<i64>) -> R<impl IntoResponse> {
    let n = blocking(&st, move |s| {
        s.delete(&Scope {
            ids: vec![id],
            ..Default::default()
        })
    })
    .await?;
    Ok(Json(json!({"removed": n})))
}

async fn delete(State(st): State<Shared>, Json(sc): Json<Scope>) -> R<impl IntoResponse> {
    let n = blocking(&st, move |s| s.delete(&sc)).await?;
    Ok(Json(json!({"removed": n})))
}

async fn count(State(st): State<Shared>, Json(sc): Json<Scope>) -> R<impl IntoResponse> {
    Ok(Json(
        json!({"count": blocking(&st, move |s| s.count(&sc)).await?}),
    ))
}

#[derive(Deserialize)]
struct MoveReq {
    scope: Scope,
    category: String,
    section: String,
}
async fn move_to(State(st): State<Shared>, Json(m): Json<MoveReq>) -> R<impl IntoResponse> {
    let n = NewLink {
        category: m.category,
        section: m.section,
        ..Default::default()
    }
    .tidy(DEFAULT_CATEGORY, DEFAULT_SECTION);
    let moved = blocking(&st, move |s| s.move_to(&m.scope, &n.category, &n.section)).await?;
    Ok(Json(json!({"moved": moved})))
}

#[derive(Deserialize)]
struct RenameReq {
    category: String,
    section: Option<String>,
    new_category: String,
    new_section: Option<String>,
}
async fn rename(State(st): State<Shared>, Json(r): Json<RenameReq>) -> R<impl IntoResponse> {
    let n = blocking(&st, move |s| match (&r.section, &r.new_section) {
        (Some(sec), Some(ns)) => {
            s.rename_section(&r.category, sec, r.new_category.trim(), ns.trim())
        }
        _ => s.rename_category(&r.category, r.new_category.trim()),
    })
    .await?;
    Ok(Json(json!({"changed": n})))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ImportQ {
    filename: String,
    category: String,
    section: String,
    update: bool,
}
async fn import_file(
    State(st): State<Shared>,
    Q(q): Q<ImportQ>,
    body: Bytes,
) -> R<impl IntoResponse> {
    let text = String::from_utf8_lossy(&body).into_owned();
    let rep = blocking(&st, move |s| {
        import_text(s, &q.filename, &text, &q.category, &q.section, q.update)
    })
    .await?;
    Ok(Json(rep))
}

/// Parse a file's text and add its links. Shared by the web UI and the CLI.
pub fn import_text(
    s: &mut Store,
    name: &str,
    text: &str,
    cat: &str,
    sec: &str,
    update: bool,
) -> anyhow::Result<ImportReport> {
    let p = import::parse(name, text)?;
    let def_cat = if cat.trim().is_empty() {
        DEFAULT_CATEGORY
    } else {
        cat.trim()
    };
    let def_sec = if sec.trim().is_empty() {
        DEFAULT_SECTION
    } else {
        sec.trim()
    };
    let links: Vec<NewLink> = p
        .links
        .into_iter()
        .map(|l| l.tidy(def_cat, def_sec))
        .collect();
    let mut rep = ImportReport {
        format: p.format.to_string(),
        ..Default::default()
    };
    s.insert_many(links, update, &mut rep)?;
    s.set_category_descriptions(&p.category_descriptions)?;
    Ok(rep)
}

#[derive(Deserialize)]
struct ExportReq {
    format: String,
    scope: Scope,
    #[serde(default)]
    title: Option<String>,
}
async fn export_file(
    State(st): State<Shared>,
    Extension(o): Extension<Arc<Options>>,
    Json(r): Json<ExportReq>,
) -> R<Response> {
    let f =
        export::format(&r.format).ok_or_else(|| anyhow::anyhow!("unknown format {}", r.format))?;
    let title = r
        .title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "OpenWeb Directory".into());
    let (links, descs) = blocking(&st, move |s| {
        Ok((s.select(&r.scope)?, s.category_descriptions()?))
    })
    .await?;
    if links.is_empty() {
        return Err(anyhow::anyhow!(
            "nothing to export — select some links, sections or categories first"
        )
        .into());
    }
    let descs: HashMap<String, String> = descs.into_iter().collect();
    let n = links.len();
    let body = tokio::task::spawn_blocking(move || export::render(f.id, &links, &descs, &title))
        .await
        .map_err(|e| anyhow::anyhow!(e))?;
    let file_name = format!("openweb-directory-{}.{}", f.id, f.ext);
    // Desktop window: ask where to save with the system dialog, then write the file ourselves.
    if let Some(save) = o.save.clone() {
        let name = file_name.clone();
        let picked = tokio::task::spawn_blocking(move || save(name))
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        return Ok(match picked {
            Some(path) => {
                tokio::fs::write(&path, body).await?;
                Json(json!({"saved": path.display().to_string(), "count": n})).into_response()
            }
            None => Json(json!({"cancelled": true})).into_response(),
        });
    }
    let mut h = HeaderMap::new();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&format!("{}; charset=utf-8", f.mime))?,
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{file_name}\""))?,
    );
    h.insert("x-link-count", HeaderValue::from(n));
    Ok((h, body).into_response())
}
