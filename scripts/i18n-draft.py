#!/usr/bin/env python3
"""Drafts a new UI language for rbx-native through a LibreTranslate server.

Translates every message of crates/rbx_studio/i18n/en/*.ftl and writes the
result to crates/rbx_studio/i18n/<code>/, file for file, in the subset of
Fluent the build accepts. The draft is a starting point for a human
translator, never a finished catalog: its `language-name` ends in
"(machine translated)", which is what the language picker shows, and every
file starts with a comment saying so. The editor itself never talks to
LibreTranslate.

What the machine must not touch is swapped for a numbered tag before a message
is sent and put back after: `{ $name }` placeables, Roblox's names (anything in
CamelCase or with a `:`/`.`/`_` inside a word, like `LocalScript`,
`Animator:LoadAnimation`, `asset:read`), backticked code, shortcuts
(`Ctrl+Shift+S`), URLs and the product names in KEEP. A message whose tags
don't all come back stays in English, and is listed at the end, so the draft
always builds.

usage: i18n-draft.py [--url URL] [--api-key KEY] [--name NAME] [--code CODE]
                     [--force] LANG
       i18n-draft.py [--url URL] --languages

LANG is LibreTranslate's code for the target (`de`, `it`; Brazilian Portuguese
is `pt-BR`, `pb` on older servers); CODE is the catalog folder, LANG by default.
URL defaults to $LIBRETRANSLATE_URL, then http://localhost:5000; the key to
$LIBRETRANSLATE_API_KEY. `--languages` lists what the server can translate
English into, and which of the editor's catalogs that covers.
"""
import argparse
import json
import os
import pathlib
import re
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent / "crates" / "rbx_studio" / "i18n"
DRAFT_NOTE = "# Draft: machine translated from English by LibreTranslate. Needs a human review."
SUFFIX = " (machine translated)"
BATCH = 40

# Names the glossary keeps as they are in every language.
KEEP = [
    "Roblox Studio", "Team Create", "Creator Hub", "Open Cloud", "Roblox",
    "Studio", "Luau", "luau-lsp", "StyLua", "Argon", "Wally", "Rojo",
    "Sober", "Vinegar", "Figma", "Blender", "GitHub", "MCP", "rbx-native",
    # Roblox names that are never ordinary words; `Part` or `Model` can be.
    "Workspace", "Lighting", "Players", "Humanoid", "Attachment", "Decal",
]

PROTECT = re.compile(
    # A placeable with its brackets: models tend to shuffle a lone `(`.
    r"\(?\{\s*\$[A-Za-z0-9_]+\s*\}\)?"
    r"|`[^`]*`"  # code
    r"|https?://\S+"  # URLs
    r"|\b(?:Ctrl|Shift|Alt|Cmd|Super)(?:\+\w+)+"  # shortcuts
    r"|\b\w+[:._]\w[\w:._]*"  # Animator:LoadAnimation, asset:read, file.rbxl
    r"|\b[A-Z][a-z0-9]+(?:[A-Z][A-Za-z0-9]*)+\b"  # LocalScript, CFrame-like
    r"|\b[A-Z]{2,}[a-z]\w*"  # CFrame, UIStroke
    r"|" + "|".join(r"\b" + re.escape(name) + r"\b" for name in KEEP)
)
TAG = re.compile(r"<\s*x\s+i\s*=\s*\"?(\d+)\"?\s*>\s*<\s*/\s*x\s*>")


def protect(text):
    """`text` with each protected span replaced by `<x i="N"></x>`, and the spans."""
    spans = []

    def swap(match):
        spans.append(match.group(0))
        return f'<x i="{len(spans) - 1}"></x>'

    escaped = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    return PROTECT.sub(swap, escaped), spans


def restore(text, spans):
    """The translation with its spans put back, or None if one went missing."""
    seen = set()

    def back(match):
        at = int(match.group(1))
        if at >= len(spans) or at in seen:
            raise KeyError(at)
        seen.add(at)
        return spans[at]

    try:
        out = TAG.sub(back, text)
    except KeyError:
        return None
    if len(seen) != len(spans) or "<x" in out:
        return None
    out = out.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    return " ".join(out.split())


def parse(text):
    """The catalog's lines, as ("key", key, value) or ("raw", line)."""
    lines = []
    for line in text.splitlines():
        if line.strip() and not line.startswith("#") and "=" in line and line[0] not in " \t":
            key, value = line.split("=", 1)
            lines.append(("key", key.strip(), value.strip()))
        else:
            lines.append(("raw", line))
    return lines


class Server:
    def __init__(self, url, api_key=None):
        self.url = url.rstrip("/")
        self.api_key = api_key

    def call(self, path, body=None):
        data = None
        if body is not None:
            if self.api_key:
                body["api_key"] = self.api_key
            data = json.dumps(body).encode()
        request = urllib.request.Request(
            self.url + path, data=data, headers={"Content-Type": "application/json"}
        )
        with urllib.request.urlopen(request, timeout=300) as response:
            return json.load(response)

    def targets(self):
        """The codes English translates into."""
        for language in self.call("/languages"):
            if language["code"] == "en":
                return set(language.get("targets", []))
        return set()

    def translate(self, texts, target):
        reply = self.call(
            "/translate", {"q": texts, "source": "en", "target": target, "format": "html"}
        )
        out = reply["translatedText"]
        return out if isinstance(out, list) else [out]


def translate_catalog(server, target, lines):
    """`lines` with every message translated, and the keys left in English."""
    jobs = []
    for at, line in enumerate(lines):
        if line[0] == "key" and line[2]:
            masked, spans = protect(line[2])
            # A message that is nothing but protected spans has nothing to translate.
            if TAG.sub("", masked).strip(" .,:;·…()-–/|›"):
                jobs.append((at, masked, spans))
    out = list(lines)
    kept = []
    for start in range(0, len(jobs), BATCH):
        batch = jobs[start : start + BATCH]
        for (at, _, spans), done in zip(batch, server.translate([m for _, m, _ in batch], target)):
            text = restore(done, spans)
            if text is None:
                kept.append(lines[at][1])
            else:
                out[at] = ("key", lines[at][1], text)
    return out, kept


def render(lines, name):
    rows = [DRAFT_NOTE]
    for line in lines:
        if line[0] == "raw":
            rows.append(line[1])
        elif line[1] == "language-name":
            rows.append(f"language-name = {name}{SUFFIX}")
        else:
            rows.append(f"{line[1]} = {line[2]}")
    return "\n".join(rows) + "\n"


def draft(server, target, code, name, force=False, root=ROOT):
    out_dir = root / code
    if out_dir.exists() and not force:
        sys.exit(f"{out_dir} exists; pass --force to overwrite it")
    out_dir.mkdir(parents=True, exist_ok=True)
    kept_all = []
    for source in sorted((root / "en").glob("*.ftl")):
        lines, kept = translate_catalog(server, target, parse(source.read_text(encoding="utf-8")))
        (out_dir / source.name).write_text(render(lines, name), encoding="utf-8")
        kept_all += kept
        print(f"{source.name}: {len(kept)} kept in English" if kept else source.name)
    return kept_all


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("lang", nargs="?", help="LibreTranslate target code")
    parser.add_argument("--url", default=os.environ.get("LIBRETRANSLATE_URL", "http://localhost:5000"))
    parser.add_argument("--api-key", default=os.environ.get("LIBRETRANSLATE_API_KEY"))
    parser.add_argument("--code", help="catalog folder (default: LANG)")
    parser.add_argument("--name", help="the language's own name for itself (default: LANG)")
    parser.add_argument("--force", action="store_true", help="overwrite an existing folder")
    parser.add_argument("--languages", action="store_true", help="list what the server translates English into")
    args = parser.parse_args()
    server = Server(args.url, args.api_key)
    if args.languages:
        targets = {code.lower() for code in server.targets()}
        print("English translates into:", " ".join(sorted(targets - {"en"})))
        for catalog in sorted(p.name for p in ROOT.iterdir() if p.is_dir() and p.name != "en"):
            if "-x-" in catalog:
                print(f"  {catalog}: not a real language")
                continue
            # Older servers call Brazilian Portuguese `pb`.
            names = {catalog, catalog.split("-")[0], "pb" if catalog == "pt-br" else ""}
            print(f"  {catalog}: {'yes' if names & targets else 'no'}")
        return
    if not args.lang:
        parser.error("LANG is required")
    if args.lang not in server.targets():
        sys.exit(f"{args.url} can't translate English into {args.lang!r} (see --languages)")
    kept = draft(server, args.lang, (args.code or args.lang).lower(), args.name or args.lang, args.force)
    if kept:
        print(f"{len(kept)} message(s) kept in English, their protected names didn't survive:")
        print("  " + "\n  ".join(kept))


if __name__ == "__main__":
    main()
