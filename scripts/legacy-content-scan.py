#!/usr/bin/env python3
"""Builds crates/rbx_assets/src/legacy/content_ids.tsv from Roblox's public asset details.

In June 2009 Roblox uploaded the files of its old built-in content folder
(`fonts\\sword.mesh`, `textures\\SwordTexture.png`, `sounds\\swordlunge.wav`, ...)
from its own account (user 1) as public assets, each with the old path as its
description. Those uploads sit in short runs of consecutive ids. This script walks
id windows, asks `economy.roblox.com/v2/assets/{id}/details` (public, no sign-in)
about each id, and keeps every asset whose creator is user 1 and whose description
looks like a content path. Nothing but the id, type and path is recorded.

usage: legacy-content-scan.py [--cache FILE] [--out FILE] START-END [START-END ...]

The list in the crate was made with
    legacy-content-scan.py 12221000-12226000 11899000-11915000

Each window grows by --grow ids at either edge for as long as hits keep turning up
within --edge ids of it. Responses are kept in --cache (JSON lines), so a rerun
picks up where the last one stopped. Requests go out at most --rate per second and
back off 2, 4, 8 ... s on a 429.
"""

import argparse
import datetime
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

URL = "https://economy.roblox.com/v2/assets/{}/details"
# `\fonts\sword.mesh`, `\textures\Shirt.png`, `sounds/collide.wav`: a folder, a file
# name with an extension, nothing else.
PATH = re.compile(r"^[\\/]?[A-Za-z0-9_ .-]+(?:[\\/][A-Za-z0-9_ .()-]+)+\.[A-Za-z0-9]{2,5}$")
TYPES = {1: "Image", 3: "Audio", 4: "Mesh", 10: "Model", 13: "Decal", 38: "Plugin", 39: "Material"}


def fetch(asset_id, rate, last):
    delay = 2.0
    while True:
        wait = 1.0 / rate - (time.monotonic() - last[0])
        if wait > 0:
            time.sleep(wait)
        last[0] = time.monotonic()
        req = urllib.request.Request(URL.format(asset_id), headers={"User-Agent": "legacy-content-scan"})
        try:
            with urllib.request.urlopen(req, timeout=20) as r:
                d = json.load(r)
            return {
                "id": asset_id,
                "creator": (d.get("Creator") or {}).get("Id"),
                "type": d.get("AssetTypeId"),
                "description": d.get("Description") or "",
            }
        except urllib.error.HTTPError as e:
            if e.code == 429 or e.code >= 500:
                print(f"{asset_id}: HTTP {e.code}, waiting {delay:.0f} s", file=sys.stderr)
                time.sleep(delay)
                delay = min(delay * 2, 120)
                continue
            return {"id": asset_id, "creator": None, "type": None, "description": "", "status": e.code}
        except (urllib.error.URLError, TimeoutError) as e:
            print(f"{asset_id}: {e}, waiting {delay:.0f} s", file=sys.stderr)
            time.sleep(delay)
            delay = min(delay * 2, 120)


def is_hit(row):
    return row["creator"] == 1 and PATH.match(row["description"].strip()) is not None


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("windows", nargs="+")
    p.add_argument("--cache", default="legacy-content-scan.jsonl")
    p.add_argument("--out", default="crates/rbx_assets/src/legacy/content_ids.tsv")
    p.add_argument("--rate", type=float, default=4.0)
    p.add_argument("--edge", type=int, default=100)
    p.add_argument("--grow", type=int, default=200)
    a = p.parse_args()

    seen = {}
    if os.path.exists(a.cache):
        with open(a.cache) as f:
            for line in f:
                row = json.loads(line)
                seen[row["id"]] = row
    last = [0.0]
    cache = open(a.cache, "a")

    def scan(ids):
        for i in ids:
            if i not in seen:
                seen[i] = fetch(i, a.rate, last)
                cache.write(json.dumps(seen[i]) + "\n")
                cache.flush()

    final = []
    for w in a.windows:
        lo, hi = map(int, w.split("-"))
        scan(range(lo, hi + 1))
        while True:
            hits = [i for i in range(lo, hi + 1) if is_hit(seen[i])]
            grew = False
            if hits and hits[0] - lo < a.edge:
                scan(range(lo - a.grow, lo))
                lo -= a.grow
                grew = True
            if hits and hi - hits[-1] < a.edge:
                scan(range(hi + 1, hi + a.grow + 1))
                hi += a.grow
                grew = True
            if not grew:
                break
        final.append((lo, hi))
        print(f"window {lo}-{hi}: {len(hits)} hits", file=sys.stderr)

    rows = {}
    for lo, hi in final:
        for i in range(lo, hi + 1):
            r = seen[i]
            if is_hit(r):
                path = r["description"].strip().replace("\\", "/").lstrip("/")
                # One upload run wrote `content\sounds\x.wav`, the other `\sounds\x.wav`.
                if path.lower().startswith("content/"):
                    path = path[len("content/"):]
                # A file uploaded in two runs keeps the id from the window listed first.
                rows.setdefault(path.lower(), (path, i, TYPES.get(r["type"], str(r["type"]))))

    windows = ", ".join(f"{lo}-{hi}" for lo, hi in final)
    with open(a.out, "w") as f:
        f.write(
            "# Roblox's (user 1) public uploads of its old built-in content, observed with\n"
            "# scripts/legacy-content-scan.py from economy.roblox.com/v2/assets/{id}/details\n"
            f"# on {datetime.date.today()}, id windows {windows}. Ids only; the bytes are\n"
            "# fetched from Roblox at run time. Columns: path, asset id, asset type.\n"
        )
        for _, (path, i, t) in sorted(rows.items()):
            f.write(f"{path}\t{i}\t{t}\n")
    print(f"{len(rows)} paths -> {a.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
