//! OpenWeb Directory desktop app.
//!
//! Starts the same local server as the command-line program on a random 127.0.0.1 port and shows
//! it in a native window. Exports use the system "Save as" dialog; links open in the default browser.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use openweb_directory::{db::Store, default_db_path, web};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let db: PathBuf = std::env::var_os("OPENWEB_DB")
                .map(PathBuf::from)
                .unwrap_or_else(default_db_path);
            let store = Store::open(&db)?;

            // Bind first so the port is known before the window opens.
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
            listener.set_nonblocking(true)?;
            let port = listener.local_addr()?.port();

            let handle = app.handle().clone();
            let save: web::SaveHook = Arc::new(move |name: String| {
                let mut dlg = handle
                    .dialog()
                    .file()
                    .set_title("Export bookmarks")
                    .set_file_name(&name);
                if let Ok(dir) = handle.path().download_dir() {
                    dlg = dlg.set_directory(dir);
                }
                dlg.blocking_save_file().and_then(|p| p.into_path().ok())
            });
            let router = web::router_with(
                store,
                web::Options {
                    desktop: true,
                    save: Some(save),
                    db_path: db,
                },
            );
            tauri::async_runtime::spawn(async move {
                match tokio::net::TcpListener::from_std(listener) {
                    Ok(l) => {
                        if let Err(e) = axum::serve(l, router).await {
                            eprintln!("server stopped: {e}");
                        }
                    }
                    Err(e) => eprintln!("could not start the local server: {e}"),
                }
            });

            let url = format!("http://127.0.0.1:{port}/");
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse()?))
                .title("OpenWeb Directory")
                .inner_size(1280.0, 860.0)
                .min_inner_size(420.0, 480.0)
                .background_color(tauri::webview::Color(13, 17, 23, 255))
                // Let the page handle dropped files itself (Import dialog).
                .disable_drag_drop_handler()
                // The window only ever shows the local app; everything else opens in the browser.
                .on_navigation(move |u| u.host_str() == Some("127.0.0.1") && u.port() == Some(port))
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenWeb Directory");
}
