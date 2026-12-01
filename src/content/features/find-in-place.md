---
title: "Find in Place"
description: "Search and replace in every script of the place, with one undo."
area: "scripting"
order: 70
---

`Ctrl+Shift+F` (`Ctrl+Shift+H` to replace) opens a dock that searches every script, open or not. {.lead}

<figure class="shot"><img src="../assets/features/find-in-place.webp" alt="Find in Place results grouped per script" width="1280" height="320" loading="lazy"></figure>

## How to use it

- Match case, whole word and regex toggles, and a Where filter on the script name.
- Results are grouped per script, one row per match. Click to open it at that line.
- Replace All writes the whole place as one step.

## Compared to Studio

- `Ctrl+Z` puts every script back after a Replace All, closed ones included. Studio can't undo that for closed scripts.
