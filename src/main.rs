//! OpenWeb Directory — a small offline web directory.
//!
//! Run without arguments to open the web UI in your browser. Every action in the UI is also
//! available on the command line (`openweb-directory --help`).

use openweb_directory::{db, export, model, web};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use db::Store;
use model::{NewLink, Scope, DEFAULT_CATEGORY, DEFAULT_SECTION};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "openweb-directory",
    version,
    about = "A small offline web directory: import, browse, prune and export links."
)]
struct Cli {
    /// Library file (SQLite). Defaults to your user data folder.
    #[arg(long, global = true, env = "OPENWEB_DB")]
    db: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Start the web UI (the default when no command is given).
    Serve {
        #[arg(long, default_value_t = 7878)]
        port: u16,
        /// Do not open a browser window.
        #[arg(long)]
        no_open: bool,
    },
    /// Import one or more files: OpenWeb JSON, bookmarks HTML, Firefox/Chrome JSON, Fraidycat JSON, OPML, CSV or URL lists.
    Import {
        files: Vec<PathBuf>,
        /// Category for links that do not say which one they belong to.
        #[arg(long, default_value = DEFAULT_CATEGORY)]
        category: String,
        /// Section for links that do not say which one they belong to.
        #[arg(long, default_value = DEFAULT_SECTION)]
        section: String,
        /// Move links that are already in the library to the category/section in the file.
        #[arg(long)]
        update: bool,
    },
    /// Add a single link.
    Add {
        url: String,
        #[arg(long, default_value = "")]
        title: String,
        #[arg(long, default_value = "")]
        description: String,
        #[arg(long, default_value = DEFAULT_CATEGORY)]
        category: String,
        #[arg(long, default_value = DEFAULT_SECTION)]
        section: String,
        /// Comma-separated tags.
        #[arg(long, default_value = "")]
        tags: String,
    },
    /// Remove links: by URL, by whole section (--category X --section Y), or by whole category.
    Remove {
        #[arg(long)]
        url: Vec<String>,
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        section: Option<String>,
        /// Remove everything.
        #[arg(long)]
        all: bool,
        /// Do not ask for confirmation.
        #[arg(long, short)]
        yes: bool,
    },
    /// Export all links, or only some categories/sections.
    Export {
        /// html, firefox-json, fraidycat, opml, csv, md, txt or json
        #[arg(long, short, default_value = "html")]
        format: String,
        /// Limit to these categories (repeatable).
        #[arg(long)]
        category: Vec<String>,
        /// Limit to these sections, written "Category/Section" (repeatable).
        #[arg(long)]
        section: Vec<String>,
        /// Output file ("-" for standard output).
        #[arg(long, short, default_value = "-")]
        output: String,
        #[arg(long, default_value = "OpenWeb Directory")]
        title: String,
    },
    /// List categories, or the sections of one category.
    List { category: Option<String> },
    /// Search titles, descriptions, URLs and sections.
    Search {
        words: Vec<String>,
        #[arg(long, default_value_t = 50)]
        limit: i64,
    },
    /// Show how many links, categories and sections are stored, and where.
    Stats,
}

fn db_path(p: Option<PathBuf>) -> PathBuf {
    p.unwrap_or_else(openweb_directory::default_db_path)
}

fn confirm(msg: &str) -> bool {
    use std::io::Write;
    print!("{msg} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    std::io::stdin().read_line(&mut s).is_ok() && matches!(s.trim(), "y" | "Y" | "yes")
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = db_path(cli.db);
    let mut store = Store::open(&path)?;
    match cli.cmd.unwrap_or(Cmd::Serve {
        port: 7878,
        no_open: false,
    }) {
        Cmd::Serve { port, no_open } => {
            let listener = match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                Ok(l) => l,
                Err(_) => tokio::net::TcpListener::bind(("127.0.0.1", 0))
                    .await
                    .context("could not open a local port")?,
            };
            let url = format!("http://{}", listener.local_addr()?);
            eprintln!(
                "OpenWeb Directory is running at {url}\nLibrary: {}\nPress Ctrl+C to stop.",
                path.display()
            );
            if !no_open {
                let _ = webbrowser::open(&url);
            }
            axum::serve(
                listener,
                web::router_with(
                    store,
                    web::Options {
                        db_path: path.clone(),
                        ..Default::default()
                    },
                ),
            )
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await?;
        }
        Cmd::Import {
            files,
            category,
            section,
            update,
        } => {
            anyhow::ensure!(!files.is_empty(), "give at least one file to import");
            for f in files {
                let bytes =
                    std::fs::read(&f).with_context(|| format!("reading {}", f.display()))?;
                let text = String::from_utf8_lossy(&bytes);
                let name = f
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let r = web::import_text(&mut store, &name, &text, &category, &section, update)?;
                println!(
                    "{}: {} ({} read, {} added, {} updated, {} already present, {} invalid)",
                    f.display(),
                    r.format,
                    r.read,
                    r.added,
                    r.updated,
                    r.skipped_duplicates,
                    r.invalid
                );
            }
        }
        Cmd::Add {
            url,
            title,
            description,
            category,
            section,
            tags,
        } => {
            let l = NewLink {
                url,
                title,
                description,
                category,
                section,
                tags: tags.split(',').map(String::from).collect(),
                broken: false,
            }
            .tidy(DEFAULT_CATEGORY, DEFAULT_SECTION);
            match store.add(l)? {
                Some(l) => println!(
                    "Added #{}: {} → {} / {}",
                    l.id, l.url, l.category, l.section
                ),
                None => println!("Already in the directory."),
            }
        }
        Cmd::Remove {
            url,
            category,
            section,
            all,
            yes,
        } => {
            let mut sc = Scope {
                all,
                ..Default::default()
            };
            match (category, section) {
                (Some(c), Some(s)) => sc.sections.push((c, s)),
                (Some(c), None) => sc.categories.push(c),
                (None, Some(_)) => anyhow::bail!("--section needs --category too"),
                _ => {}
            }
            for u in &url {
                let (items, _) = store.links(&db::Query {
                    q: Some(u.clone()),
                    limit: 5000,
                    ..Default::default()
                })?;
                let key = model::url_key(u).map(|k| k.1);
                sc.ids.extend(
                    items
                        .iter()
                        .filter(|l| model::url_key(&l.url).map(|k| k.1) == key)
                        .map(|l| l.id),
                );
            }
            let n = store.count(&sc)?;
            if n == 0 {
                println!("Nothing matched.");
            } else if yes || confirm(&format!("Remove {n} link(s)?")) {
                println!("Removed {} link(s).", store.delete(&sc)?);
            }
        }
        Cmd::Export {
            format,
            category,
            section,
            output,
            title,
        } => {
            let f = export::format(&format).with_context(|| {
                format!(
                    "unknown format; use one of: {}",
                    export::FORMATS
                        .iter()
                        .map(|f| f.id)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?;
            let mut sc = Scope {
                categories: category,
                ..Default::default()
            };
            for s in section {
                let (c, x) = s
                    .split_once('/')
                    .context("write sections as Category/Section")?;
                sc.sections.push((c.to_string(), x.to_string()));
            }
            sc.all = sc.is_empty();
            let links = store.select(&sc)?;
            let descs: HashMap<String, String> =
                store.category_descriptions()?.into_iter().collect();
            let body = export::render(f.id, &links, &descs, &title);
            if output == "-" {
                print!("{body}");
            } else {
                std::fs::write(&output, body)?;
                eprintln!("Wrote {} links to {output} ({})", links.len(), f.name);
            }
        }
        Cmd::List { category } => match category {
            None => {
                for c in store.categories()? {
                    println!("{:>7}  {}  ({} sections)", c.count, c.name, c.sections);
                }
            }
            Some(c) => {
                for s in store.sections(&c)? {
                    println!("{:>7}  {}", s.count, s.name);
                }
            }
        },
        Cmd::Search { words, limit } => {
            let (items, total) = store.links(&db::Query {
                q: Some(words.join(" ")),
                limit,
                ..Default::default()
            })?;
            for l in &items {
                println!(
                    "{}\n    {}  [{} / {}]",
                    if l.title.is_empty() { &l.url } else { &l.title },
                    l.url,
                    l.category,
                    l.section
                );
            }
            eprintln!("{} of {total} shown", items.len());
        }
        Cmd::Stats => {
            let s = store.stats()?;
            println!(
                "{} links, {} categories, {} sections ({} flagged as possibly broken)\nLibrary: {}",
                s.links,
                s.categories,
                s.sections,
                s.broken,
                path.display()
            );
        }
    }
    Ok(())
}
