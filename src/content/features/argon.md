---
title: "Argon live sync"
description: "Sync with your code editor through Argon, built in."
area: "scripting"
order: 130
---

RbxNative speaks Argon's protocol natively, so you can keep writing code in VS Code (or anything else) and have it land in the open place. {.lead}

## How to use it

- Run `argon serve` in your project, then hit Connect in the Argon dock (next to Output while the Script Editor is open).
- Changes from disk apply as one undo step. Big batches ask first with a review prompt and a GitHub-style diff window.
- Edits you make in RbxNative sync back out.
- Argon's settings work per level, like in its Studio plugin.

## Compared to Studio

- No plugin to install, it's part of the editor.

## Limits

- You still need the `argon` CLI installed.
