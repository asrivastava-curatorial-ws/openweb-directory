#!/usr/bin/env python3
"""Turn a spreadsheet (CSV) into an OpenWeb Directory JSON file.

Columns (header names, any order): url, title, description, category, section, tags.
Only `url` is required. `tags` may be comma-separated. Rows keep their order.

    python3 tools/csv_to_openweb.py my-links.csv my-links.json --title "My links"

Uses only the Python standard library.
"""
import argparse
import csv
import json
import sys

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("csv")
ap.add_argument("json")
ap.add_argument("--title", default="My link collection")
ap.add_argument("--description", default="")
ap.add_argument("--category", default="Unsorted", help="category for rows that have none")
ap.add_argument("--section", default="General", help="section for rows that have none")
a = ap.parse_args()

cats = {}
with open(a.csv, newline="", encoding="utf-8-sig") as f:
    for i, row in enumerate(csv.DictReader(f), start=2):
        row = {(k or "").strip().lower(): (v or "").strip() for k, v in row.items()}
        url = row.get("url") or row.get("link")
        if not url:
            print(f"line {i}: no url, skipped", file=sys.stderr)
            continue
        link = {"url": url}
        for k in ("title", "description"):
            if row.get(k):
                link[k] = row[k]
        if row.get("tags"):
            link["tags"] = [t.strip() for t in row["tags"].split(",") if t.strip()]
        cat = row.get("category") or a.category
        sec = row.get("section") or a.section
        cats.setdefault(cat, {}).setdefault(sec, []).append(link)

doc = {
    "format": "openweb-directory",
    "version": 1,
    "title": a.title,
    "description": a.description,
    "categories": [
        {"name": c, "sections": [{"name": s, "links": ls} for s, ls in secs.items()]}
        for c, secs in cats.items()
    ],
}
with open(a.json, "w", encoding="utf-8") as f:
    json.dump(doc, f, ensure_ascii=False, indent=1)
n = sum(len(ls) for secs in cats.values() for ls in secs.values())
print(f"wrote {n} links in {len(cats)} categories to {a.json}")
