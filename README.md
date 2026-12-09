# OpenWeb Directory

A small, offline, open-source web directory. Collect links from many places, then browse, search, prune and export them, all on your own computer.

- **Starts empty.** Add links one at a time, or import thousands at once.
- **Imports** OpenWeb Directory JSON, bookmarks HTML from any browser, Firefox JSON backups, Chrome/Edge/Brave `Bookmarks` files, Fraidycat exports, OPML, CSV (including Raindrop.io) and plain URL lists. Categories and subcategories come along automatically.
- **Removes** single links, whole sections, whole categories or any selection.
- **Exports** everything or just what you select, for Firefox, Chrome, Edge, Safari and Brave, for Fraidycat, feed readers, Raindrop.io, spreadsheets, Markdown or plain text.
- **Desktop app or command line:** a native window (Tauri) for Linux, Windows and macOS, plus a ~6 MB command-line program that can also serve the same UI to your browser. Your library is one SQLite file shared by both. Nothing is sent anywhere.

A ready-made collection of **79,500 links in 89 categories** is in [`data/openweb-directory.json`](data/openweb-directory.json). It spans OSINT, security, programming, AI, science, medicine, law, education, arts, crafts, travel, survival and much more, and you can import it in one step.

## Install

Download from the [Releases](../../releases) page:

| System | Desktop app | Command line |
|---|---|---|
| Linux | `.deb` (Debian, Ubuntu, Mint), `.rpm` (Fedora, openSUSE) or `.AppImage` (any distro) | `openweb-directory-cli-x86_64-unknown-linux-gnu.tar.gz` |
| Windows | `…_x64-setup.exe` or `…_x64_en-US.msi` | `openweb-directory-cli-x86_64-pc-windows-msvc.zip` |
| macOS | `…_aarch64.dmg` (Apple silicon) or `…_x64.dmg` (Intel) | `openweb-directory-cli-aarch64-apple-darwin.tar.gz` |

From the terminal (Linux, replace the version):

```sh
V=0.2.0
curl -LO "https://github.com/asrivastava-curatorial-ws/openweb-directory/releases/download/v$V/OpenWeb.Directory_${V}_amd64.deb"
sudo apt install "./OpenWeb.Directory_${V}_amd64.deb"

# or the portable AppImage
curl -LO "https://github.com/asrivastava-curatorial-ws/openweb-directory/releases/download/v$V/OpenWeb.Directory_${V}_amd64.AppImage"
chmod +x OpenWeb.Directory_*.AppImage && ./OpenWeb.Directory_*.AppImage
```

The builds are not code-signed, so the first launch may show a warning. On Windows, choose **More info → Run anyway**. On macOS, right-click the app → **Open**, or run `xattr -dr com.apple.quarantine "/Applications/OpenWeb Directory.app"`.

### Build from source

Rust 1.80+ for the command line. For the desktop app you also need Node.js (for the Tauri CLI) and, on Linux, the WebKitGTK headers:

```sh
git clone https://github.com/asrivastava-curatorial-ws/openweb-directory.git
cd openweb-directory

cargo build --release -p openweb-directory          # command line → target/release/openweb-directory

# desktop app (Linux packages shown; on Windows/macOS skip the apt line)
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf
cd desktop && npx --yes @tauri-apps/cli@^2 build    # installers → target/release/bundle/
```

During development, `cargo run -p openweb-directory-desktop` opens the window without packaging.

## Use

Start **OpenWeb Directory** from your applications menu. Or run `openweb-directory` in a terminal, which opens the same interface in your browser at `http://127.0.0.1:7878` (another free port if that one is busy; stop it with Ctrl+C).

In the desktop app, links open in your default browser, and exports go through the system **Save as** dialog.

| To… | In the UI | On the command line |
|---|---|---|
| Import a collection or bookmarks | **Import** → drop files (several at once) | `openweb-directory import data/openweb-directory.json bookmarks.html` |
| Paste a few URLs | **Import** → paste box (`URL` or `URL \| Title` per line) | `openweb-directory import links.txt --category Reading` |
| Add one link | **+ Add link** | `openweb-directory add https://example.org --title Example --category Tools --section Web` |
| Edit, rename or move | ✎ on a link, section or category; **Move…** for a selection | |
| Remove one link | ✕ on the link | `openweb-directory remove --url https://example.org` |
| Remove a section | ✕ on the section header | `openweb-directory remove --category "Travel" --section "Flights"` |
| Remove a category | **Remove category** | `openweb-directory remove --category "Travel"` |
| Remove a selection | tick links, sections or a category → **Remove selected** | |
| Export everything | **Export** → *Everything* | `openweb-directory export -f html -o bookmarks.html` |
| Export some | tick what you want → **Export selected** | `openweb-directory export -f fraidycat --category "News & Current Affairs" -o follows.json` |
| Search | type in the search box, or press `/` | `openweb-directory search osint india` |
| See what's stored | sidebar counts | `openweb-directory list`, `openweb-directory list "Travel"`, `openweb-directory stats` |

Links you already have are skipped on import (matching ignores `http`/`https`, `www.`, trailing slashes and tracking parameters). Tick **Move links I already have…** (or pass `--update`) to re-file them under the categories in the new file.

Removal cannot be undone. Export first if you might want the links back.

### Export formats

| Format | `-f` | Use it for |
|---|---|---|
| Bookmarks HTML | `html` | **Any browser**: Firefox (Library → Import and Backup → Import Bookmarks from HTML), Chrome/Edge/Brave/Vivaldi/Opera (Bookmarks → Import), Safari (File → Import From). Also Raindrop.io, linkding, Linkwarden, Floccus, Pinboard and Shiori. Categories and sections become folders. |
| Firefox JSON backup | `firefox-json` | Firefox → Restore. **Restore replaces all existing Firefox bookmarks**; use HTML to add instead. |
| Fraidycat JSON | `fraidycat` | Fraidycat → Settings → Import. Each category becomes a tag. |
| OPML | `opml` | Feed readers (Fraidycat, FreshRSS, Miniflux, Feedly, Inoreader, NetNewsWire, Thunderbird). Readers discover the feed from the site URL. |
| CSV | `csv` | Spreadsheets and Raindrop.io (`url,title,note,folder,tags,created,category,section`). |
| Markdown | `md` | READMEs, Obsidian, Logseq, awesome-lists. |
| URL list | `txt` | Scripts, `wget -i`, link checkers, archivers. |
| OpenWeb JSON | `json` | Sharing, Git, or importing into another copy of this app. |

### Where your library is stored

| OS | Path |
|---|---|
| Linux | `~/.local/share/openwebdirectory/library.sqlite3` |
| Windows | `%APPDATA%\OpenWeb\OpenWeb Directory\data\library.sqlite3` |
| macOS | `~/Library/Application Support/org.OpenWeb.OpenWeb-Directory/library.sqlite3` (run `stats` to confirm) |

Use `--db path/to/file.sqlite3` (or the `OPENWEB_DB` environment variable) to keep separate libraries, for example one per project. `openweb-directory stats` prints the path in use.

## Make your own collections

See [docs/JSON-FORMAT.md](docs/JSON-FORMAT.md). In short: write the JSON by hand, convert a spreadsheet with `tools/csv_to_openweb.py`, or build the collection in the app and export it as *OpenWeb JSON*.

## Publish on GitHub

See [docs/GITHUB.md](docs/GITHUB.md) for creating the repository, pushing the app and the JSON, and making releases.

## Project layout

```
src/lib.rs       library shared by the command line and the desktop app
src/main.rs      command line
src/web.rs       local web server and JSON API (only answers its own page)
src/db.rs        SQLite storage
src/import.rs    importers (format detection)
src/export.rs    exporters
src/model.rs     data types, URL normalisation
assets/          web UI (one HTML file) and the JetBrains Mono font
data/            the starter collection
desktop/         Tauri desktop app (window, Save dialog, installers, icons)
docs/            guides
examples/        a small example JSON
tools/           csv_to_openweb.py
```

`cargo test` runs the tests, including round-trips through every export format.

## License

GPL-3.0-or-later. JetBrains Mono is under the SIL Open Font License (`assets/JetBrainsMono-OFL.txt`). The starter collection is offered under CC0; the linked sites belong to their owners.
