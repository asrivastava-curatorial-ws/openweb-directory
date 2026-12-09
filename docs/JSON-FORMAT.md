# Creating OpenWeb Directory JSON collections

A collection is one UTF-8 JSON file. The app reads it with **Import** (or `openweb-directory import file.json`) and files every link under its category and section automatically.

## The format

```json
{
  "format": "openweb-directory",
  "version": 1,
  "title": "Science museum resources",
  "description": "Optional: what this collection is for.",
  "license": "CC0-1.0",
  "categories": [
    {
      "name": "Science & Space",
      "description": "Optional: shown under the category heading.",
      "sections": [
        {
          "name": "Simulations",
          "links": [
            { "url": "https://phet.colorado.edu", "title": "PhET", "description": "Interactive simulations", "tags": ["physics"] },
            { "url": "https://stellarium-web.org" }
          ]
        },
        { "name": "Space agencies › India", "links": [ { "url": "https://www.isro.gov.in", "title": "ISRO" } ] }
      ]
    }
  ]
}
```

| Field | Required | Notes |
|---|---|---|
| `format`, `version` | recommended | `"openweb-directory"` and `1`. They identify the file. |
| `title`, `description`, `license` | no | For people reading the file. |
| `categories[].name` | yes | Top-level group (the sidebar). |
| `categories[].description` | no | Shown under the category heading. |
| `sections[].name` | yes | Sub-group. Use ` › ` (space, ›, space) for deeper levels: `"Space agencies › India"`. Browsers get nested folders on export. |
| `links[].url` | yes | Must be a web address (`http`, `https`, `ftp`, `gemini`, `ipfs` …). `example.org` without a scheme is read as `https://example.org`. |
| `links[].title` | no | Falls back to the address. |
| `links[].description` | no | One or two sentences. |
| `links[].tags` | no | List of words. |
| `links[].broken` | no | `true` shows a "may be broken" tag. |

A link can also carry its own `"category"` and `"section"`; they override the enclosing ones.

**Simpler flat layout.** The importer also accepts a plain list, which is often easier to generate:

```json
{ "links": [
  { "url": "https://phet.colorado.edu", "title": "PhET", "category": "Science & Space", "section": "Simulations" },
  { "url": "https://www.isro.gov.in", "category": "Science & Space", "section": "Space agencies › India" }
] }
```

`[ "https://a.org", "https://b.org" ]` (a list of strings) works too. Those links go to the category and section you pick in the import dialog.

## Four ways to make one

**1. Build it in the app, then export.** Import bookmarks, paste URLs, add links, and arrange them with Move and Rename. Then choose **Export → OpenWeb Directory JSON**, with *Everything* or just a selection. This is the easiest route and always produces a valid file.

**2. From a spreadsheet.** Make a sheet with the columns `url, title, description, category, section, tags`, save it as CSV, and either import the CSV directly or convert it to a shareable JSON:

```sh
python3 tools/csv_to_openweb.py my-links.csv data/my-links.json --title "My links"
```

**3. From browser bookmarks or other tools.** Export bookmarks as HTML from your browser, or OPML from a feed reader, or a JSON export from Fraidycat. Import that file, tidy up in the app, and export as OpenWeb JSON. Folder names become categories, and sub-folders become sections. Container folders such as "Bookmarks Menu", "Bookmarks bar" and "Other bookmarks" are skipped.

**4. By hand or with a script.** Any language that writes JSON can produce the format above. A minimal Python example:

```python
import json
links = {"Tools": {"Converters": [{"url": "https://cloudconvert.com", "title": "CloudConvert"}]}}
doc = {"format": "openweb-directory", "version": 1, "title": "My tools",
       "categories": [{"name": c, "sections": [{"name": s, "links": l} for s, l in secs.items()]}
                      for c, secs in links.items()]}
json.dump(doc, open("my-tools.json", "w", encoding="utf-8"), ensure_ascii=False, indent=1)
```

## Good practice

- **Check it parses** before sharing: `python3 -m json.tool my.json > /dev/null && echo ok`, or simply import it into a test library: `openweb-directory --db /tmp/test.sqlite3 import my.json`. The report shows how many links were added and how many were not valid web addresses.
- **Reuse category names** from the starter collection (`openweb-directory list` shows them). Collections then merge neatly instead of creating near-duplicate categories.
- **Keep sections small**, roughly 5–60 links, and name them by what the links do ("Flight trackers", not "Misc").
- **Write descriptions in your own words.** Don't paste text from the sites themselves.
- **Duplicates are harmless.** On import, a link you already have is skipped. Matching ignores `http`/`https`, `www.`, trailing slashes and tracking parameters.
- **Licensing:** a list of links is easiest to share under CC0. Say so in `license`.
- **Large collections:** a single file of 80,000 links (≈11 MB) imports in about a second. Beyond ~50 MB, split by category so GitHub accepts it comfortably.
