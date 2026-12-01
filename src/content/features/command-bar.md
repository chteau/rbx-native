---
title: "Command Bar and Output"
description: "Run Luau against the live place, and read Output like in Studio."
area: "scripting"
order: 80
---

## Command Bar

<figure class="shot"><img src="../assets/clips/console.webp" alt="The Command Bar and the Output dock" width="1280" height="720" loading="lazy"></figure>

- Multi-line: `Enter` adds a line, `Ctrl+Enter` runs, `Ctrl+Up`/`Down` walk the history, and the text stays after a run.
- It yields: `task.wait`, `spawn` and `delay` resume on later frames while the editor stays usable.
- `require`, attributes, `.Changed`, Bindables, HttpService JSON and require-by-string (`./x`, `@game/...`) work.
- A run is one undo step, and a run that changes nothing isn't one.

## Output

- Filter by kind (errors, warnings, info) and by context (Edit, Server, Client), search, timestamps, optional colours.
- Printed tables open as expandable trees, from the Command Bar and from game scripts during Play.
- Errors print Studio's stack block, and clicking a `Script:line` opens it.
