---
title: "Themes"
description: "Restyle the whole editor."
order: 70
---

A theme can change the palette, sizes, the toolkit's widgets, the class icons and a few effects. Default, Light, High contrast, Roblox Studio Dark and Roblox Studio Light are built in. {.lead}

## Installing one

Themes live in the config folder, one folder each:

```
~/.config/rbx-native/themes/<id>/
~/.config/rbx-native/appearance.json    {"theme": "<id>"}
```

Put the folder in `themes/` and name it in `appearance.json`, `"default"` goes back to Default. The editor picks it up within a second, no restart.

## Making one

The [theme builder](/theme-builder/) does it in the browser: pick colours, sizes, fonts and effects on a live copy of the editor, then download a .zip with the theme's folder inside, preview image included. Unzip it into `themes/` and pick it in Settings › Appearance. It can open a theme .zip too, to change one.

## Writing one by hand

A theme only has to name what it changes, everything else comes from Default. `"icons": "colour"` swaps the ribbon's outline glyphs for RbxNative's full-colour set, the way both Roblox Studio themes do (Settings › Appearance › Icon style can still override it). The editor re-applies the active theme whenever one of its files is saved, so you can write it with the editor open. [`THEMES.md`](https://github.com/chteau/rbx-native/blob/dev/THEMES.md) has the folder layout, the manifest and every token.
