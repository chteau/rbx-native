#!/usr/bin/env python3
"""Writes the contributor wall's data from GitHub and contributors.json.

GitHub gives everyone with a commit on rbx-native, contributors.json adds
roles, the maintainer mark and the people who never commit (testers,
design). Maintainers come first, then everyone else by commits. The output,
src/data/wall.json, is what src/components/Wall.astro draws: everyone on
contributors.html, the first four on the home page. Runs in pages.yml before
the build, so the published pages are plain HTML and nobody's browser calls
the GitHub API. Without GITHUB_TOKEN it still works, just under the anonymous
rate limit.
"""
import json
import os
import sys
import urllib.request

REPO = "chteau/rbx-native"


def github(path):
    request = urllib.request.Request(f"https://api.github.com/{path}")
    request.add_header("Accept", "application/vnd.github+json")
    token = os.environ.get("GITHUB_TOKEN")
    if token:
        request.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(request, timeout=30) as reply:
        return json.load(reply)


def code_contributors():
    people, page = [], 1
    while True:
        batch = github(f"repos/{REPO}/contributors?per_page=100&page={page}")
        people += [p for p in batch if p.get("type") == "User"]
        if len(batch) < 100:
            return people
        page += 1


def main(list_path, out_path):
    listed = json.load(open(list_path))
    skip = {s.lower() for s in listed.get("skip", [])}
    people, by_login = [], {}
    try:
        commits = code_contributors()
    except Exception as error:  # the wall still has the hand-kept people
        print(f"contributors: GitHub didn't answer ({error}), hand-kept list only", file=sys.stderr)
        commits = []
    for c in commits:
        if c["login"].lower() in skip:
            continue
        person = {"name": c["login"], "url": c["html_url"], "avatar": c["avatar_url"],
                  "roles": ["code"], "weight": c["contributions"]}
        by_login[c["login"].lower()] = person
        people.append(person)
    for entry in listed["people"]:
        login = (entry.get("github") or "").lower()
        person = by_login.get(login)
        if person is None:
            person = {"name": entry.get("name") or entry.get("github"), "weight": 0, "roles": []}
            if login:
                person["url"] = f"https://github.com/{entry['github']}"
                person["avatar"] = f"https://avatars.githubusercontent.com/{entry['github']}?v=4"
            people.append(person)
        if entry.get("name"):
            person["name"] = entry["name"]
        if entry.get("url"):
            person["url"] = entry["url"]
        if entry.get("note"):
            person["note"] = entry["note"]
        person["roles"] = list(dict.fromkeys(entry.get("roles") or person["roles"]))
        person["maintainer"] = bool(entry.get("maintainer"))
    people.sort(key=lambda p: (not p.get("maintainer"), -p["weight"], p["name"].lower()))
    keep = ("name", "url", "avatar", "note", "maintainer", "roles")
    wall = [{"maintainer": False, **{k: p[k] for k in keep if k in p}} for p in people]
    with open(out_path, "w") as out:
        json.dump(wall, out, indent=1)
    print(f"contributors: {len(people)} on the wall")


if __name__ == "__main__":
    main(*(sys.argv[1:] or ["src/data/contributors.json", "src/data/wall.json"]))
