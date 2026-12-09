//! OpenWeb Directory core: storage, importers, exporters and the local web server.
//! Used by the command-line program (`src/main.rs`) and the desktop app (`desktop/`).

pub mod db;
pub mod export;
pub mod import;
pub mod model;
pub mod web;

use std::path::PathBuf;

/// The library file used when no `--db` / `OPENWEB_DB` is given.
pub fn default_db_path() -> PathBuf {
    directories::ProjectDirs::from("org", "OpenWeb", "OpenWeb Directory")
        .map(|d| d.data_dir().join("library.sqlite3"))
        .unwrap_or_else(|| PathBuf::from("openweb-library.sqlite3"))
}
