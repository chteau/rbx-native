---
title: "Format with StyLua"
description: "Shift+Alt+F formats the open script, no install needed."
area: "scripting"
order: 60
---

`Shift+Alt+F` (or the wand in the script toolbar) runs StyLua on the open script as one undo step. It uses StyLua's defaults with Luau syntax, so it matches what a Rojo project's StyLua gives you. {.lead}

<figure class="shot"><img src="../assets/features/stylua.webp" alt="A script after Format Document" width="970" height="460" loading="lazy"></figure>

The Command Bar gets Luau highlighting and formatting too.

## Limits

- Code that doesn't parse is left alone, and the status bar says which line is wrong.
- No per-project `stylua.toml` settings yet, it's StyLua's defaults.
