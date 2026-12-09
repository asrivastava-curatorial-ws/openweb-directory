# Publishing OpenWeb Directory on GitHub

These steps push the app and the starter collection (`data/openweb-directory.json`, about 11 MB) to a public repository. Pushing a version tag then makes GitHub build the desktop installers and command-line binaries for Linux, Windows and macOS and attach them to a Release. Commands are for a Linux/macOS terminal; they also work in Git Bash on Windows.

The examples use the account `asrivastava-curatorial-ws`. Replace it with yours.

## 1. One-time setup

```sh
git config --global user.name  "Your Name"
git config --global user.email "you@example.org"

# GitHub CLI: https://cli.github.com  (Ubuntu/Debian: sudo apt install gh)
gh auth login            # GitHub.com → HTTPS → log in with a browser
```

## 2a. First upload (new repository)

```sh
cd ~/Downloads && unzip -o openweb-directory.zip && cd openweb-directory

git init -b main
git add .
git commit -m "OpenWeb Directory 0.2.0: desktop app, CLI and starter collection"
gh repo create asrivastava-curatorial-ws/openweb-directory --public \
  --description "Offline web directory: import, browse, prune and export bookmarks (desktop + CLI)" \
  --source . --remote origin --push

gh repo edit asrivastava-curatorial-ws/openweb-directory \
  --add-topic bookmarks --add-topic web-directory --add-topic rust --add-topic tauri \
  --add-topic osint --add-topic startpage --add-topic offline-first
```

## 2b. Updating a repository you already pushed

Unzip the new version over your existing clone, review the changes, then push:

```sh
cd ~/projects                      # the folder that contains your clone
unzip -o ~/Downloads/openweb-directory.zip
cd openweb-directory
git status --short                 # see what changed
git add -A
git commit -m "v0.2.0: desktop app (Tauri), Save dialog, safer local server, updated collection"
git push
```

## 3. Create a release

The workflow `.github/workflows/build.yml` runs on every push (tests and test builds, kept as workflow artifacts for 14 days). A tag starting with `v` also creates the Release and attaches:

- desktop installers: `.deb`, `.rpm` and `.AppImage` (Linux x64 and ARM64), `.msi` and `-setup.exe` (Windows), `.dmg` (macOS Apple silicon and Intel)
- command-line binaries for the same platforms
- `openweb-directory.json` and `openweb-directory.json.gz`

```sh
git tag -a v0.2.0 -m "OpenWeb Directory 0.2.0"
git push origin v0.2.0

gh run watch                       # follow the build (about 15–20 minutes)
gh release view v0.2.0             # list the attached files
gh release view v0.2.0 --web       # open the release page
```

Edit the release notes afterwards if you like:

```sh
gh release edit v0.2.0 --notes-file - <<'EOF'
Desktop app for Linux, Windows and macOS, plus the command-line tool.
Import bookmarks and link collections, remove what you don't need, export for any browser, Fraidycat or feed readers.
Includes a starter collection of ~79,500 links in 89 categories.
EOF
```

### If a build fails

```sh
gh run list --limit 5
gh run view --log-failed           # log of the failed step
```

Fix, commit and push, then move the tag to the new commit and push it again:

```sh
git tag -fa v0.2.0 -m "OpenWeb Directory 0.2.0"
git push origin v0.2.0 --force
```

### Next versions

Change the version in three places, then commit and tag:

```sh
V=0.2.1
sed -i "0,/^version = .*/s//version = \"$V\"/" Cargo.toml desktop/Cargo.toml
sed -i "s/\"version\": \"[0-9.]*\"/\"version\": \"$V\"/" desktop/tauri.conf.json
git commit -am "v$V" && git tag -a "v$V" -m "OpenWeb Directory $V" && git push && git push origin "v$V"
```

(On macOS use `sed -i ''` instead of `sed -i`.)

## 4. Updating the collection only

```sh
python3 -c "import json; json.load(open('data/openweb-directory.json')); print('valid JSON')"
git add data/openweb-directory.json
git commit -m "Update collection: <what changed>"
git push
```

Anyone can import the latest collection straight from GitHub:

```sh
curl -LO https://raw.githubusercontent.com/asrivastava-curatorial-ws/openweb-directory/main/data/openweb-directory.json
openweb-directory import openweb-directory.json
```

Extra collections (a museum-only set, say) can live next to it in `data/`. GitHub accepts files up to 100 MB and warns above 50 MB. If a collection ever grows past 50 MB, split it by category, or attach it to a release (release files can be up to 2 GB).

## Signing (optional, later)

Release builds are unsigned, so Windows SmartScreen and macOS Gatekeeper warn on first launch. To remove the warnings you would need a Windows code-signing certificate and an Apple Developer ID. Tauri reads both from repository secrets; see https://v2.tauri.app/distribute/sign/ .
