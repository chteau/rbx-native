#!/usr/bin/env python3
"""Writes the notices of the libraries in an Android template, which an export
puts in the game's `licenses` folder.

Usage: android-licenses.py <gradle's list of dependencies> <gradle home>

What a library says about itself is taken from the files Gradle fetched for
the build: the name of the licence from its .pom, the texts from its .aar or
.jar. A library that says nothing stops the script, for a person to look at.
"""

import glob
import json
import re
import sys
import zipfile

# These say it in their parent's .pom, which Gradle doesn't always keep.
KNOWN = {"com.google.guava": ("Apache License, Version 2.0", "http://www.apache.org/licenses/LICENSE-2.0.txt")}


def main(listed, home):
    cache = f"{home}/caches/modules-2/files-2.1"
    found = set()
    for line in open(listed, encoding="utf-8"):
        # `group:name:asked -> got`, where only the last one is in the app.
        match = re.search(r"([\w.-]+):([\w.-]+)(?::([\w.-]+))?(?: -> ([\w.-]+))?", line.lstrip("+\\-| "))
        if match and (match[4] or match[3]) and line[:1] in "+\\| ":
            found.add((match[1], match[2], match[4] or match[3]))
    if not found:
        sys.exit("Gradle listed no libraries")

    rows, texts = [], {}
    for group, name, version in sorted(found):
        here = f"{cache}/{group}/{name}/{version}/*/*"
        licences = []
        for pom in glob.glob(f"{here}.pom"):
            text = open(pom, encoding="utf-8", errors="replace").read()
            for one in re.findall(r"<license>(.*?)</license>", text, re.S):
                part = lambda tag: (re.findall(rf"<{tag}>\s*(.*?)\s*</{tag}>", one, re.S) or [""])[0]
                licences.append((part("name"), part("url")))
        licences = licences or [KNOWN[group]] if group in KNOWN else licences
        if not licences:
            sys.exit(f"{group}:{name}:{version} names no licence")
        rows.append(f"{group}:{name}:{version}\n" + "".join(f"    {n} <{u}>\n" for n, u in licences))
        for file in glob.glob(f"{here}.aar") + glob.glob(f"{here}.jar"):
            for title, text in inside(zipfile.ZipFile(file)):
                texts.setdefault(text.strip(), set()).add(title or name)

    apache = [text for text in texts if "Apache License" in text[:200] and "Version 2.0, January 2004" in text[:300]]
    if not apache:
        sys.exit("no library had the text of the Apache License with it")
    print("Libraries of Google's and others that are in this app for its store and ads.\n")
    print("\n".join(rows))
    print("The texts that came with them:")
    for text, titles in sorted(texts.items(), key=lambda pair: sorted(pair[1])):
        print(f"\n{'=' * 78}\n{', '.join(sorted(titles))}\n{'=' * 78}\n\n{text}")


def inside(package):
    names = package.namelist()
    if "third_party_licenses.json" in names:
        # Where each library's text is in the other file, in bytes.
        whole = package.read("third_party_licenses.txt")
        for title, at in json.loads(package.read("third_party_licenses.json")).items():
            yield title, whole[at["start"] : at["start"] + at["length"]].decode("utf-8", "replace")
    for name in names:
        if re.search(r"(^|/)(LICENSE|NOTICE)(\.txt|\.md)?$", name, re.I):
            yield None, package.read(name).decode("utf-8", "replace")


main(*sys.argv[1:])
