---
title: "Getting started"
description: "From nothing to a place open in the editor."
order: 10
---

RbxNative is a Roblox editor that runs natively on Linux. It's pre-alpha, so here's the short way in and where to look when something breaks. {.lead}

## The quick version

1. [Install it](/docs/install/). One command in a terminal, or the installer for your system.
2. Go through the first-run setup. Signing in to Roblox and adding a key are both skippable.
3. Pick a template on Home (Baseplate, Classic Baseplate, Flat Terrain) or open your own `.rbxl` or `.rbxlx`.

You can also go straight to a file:

```
rbxnative path/to/place.rbxl
```

## What needs what

| Feature | You need |
|---|---|
| Open, edit, script, animate, save files | Nothing, no account |
| Public meshes, textures and materials | Nothing, they download anonymously |
| My Games, saving and publishing, version history | [A Roblox sign-in](/docs/open-cloud/) |
| Installing plugins from the store | [A Roblox sign-in](/docs/open-cloud/) |
| Publishing live, DataStores, MemoryStores | [An Open Cloud key](/docs/open-cloud/#the-few-things-that-still-need-an-open-cloud-key), for now |
| Playtesting with Play | Nothing, it's our own runtime |
| Legacy Play in the real Roblox client | [Sober or Roséline](/docs/playtesting/) on Linux, and a Roblox sign-in |
| Claude or another AI assistant editing your place | The MCP server switched on ([setup](/docs/ai-assistants/)) |
| Team Create with people in Studio | A Roblox sign-in ([how](/docs/team-create/)), nothing on their side |

## When something breaks

It will. Run `rbxnative --verbose` from a terminal, then [open an issue](https://github.com/chteau/rbx-native/issues) with the output and what you were doing. The [roadmap](https://github.com/chteau/rbx-native/blob/dev/ROADMAP.md) lists what's done, what's faked and what's out of scope on purpose, worth a look before reporting something missing.
