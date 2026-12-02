---
title: "Script Sync"
description: "Sync a folder of scripts with .luau files on disk, both ways, like Studio's."
area: "scripting"
order: 135
---

Studio's built-in Script Sync, not Argon or Rojo. Pick a folder of scripts in the Explorer and a directory on disk, and from then on they stay the same both ways, live. No project file, just the directory. {.lead}

<figure class="shot"><img src="/assets/clips/script-sync.webp" alt="Sync with Directory in the Explorer's right-click menu" width="1000" height="624" loading="lazy"></figure>

## How to use it

- Right-click a folder (or any script container) in the Explorer, Sync with Directory, and pick a folder on disk.
- Every script under it gets written out. Type in the editor and the file changes, edit the file and the script in the place updates. Add, rename or delete a file and the tree follows.
- Right-click the synced root again for Stop Sync.

## Studio's naming

- `name.luau` is a ModuleScript.
- `name.server.luau` and `name.client.luau` are Scripts with that RunContext, same for `.legacy.luau` and `.plugin.luau`.
- `name.local.luau` is a LocalScript.
- A script with children becomes a folder with an `init.*.luau` inside, same suffixes.
- Plain directories are Folders.

## Compared to Studio

- Same feature and same file names as [Studio's](https://create.roblox.com/docs/scripting/sync), so a synced folder reads the same in both.
- Like Studio, only Scripts, LocalScripts, ModuleScripts and Folders sync. Anything else in the tree gets left alone.

## Limits

- If the folder already has scripts that differ when you start, Studio asks which side to keep. Here the place wins by default, set `RBX_STUDIO_SYNC_RESOLVE=disk` before launching to keep the folder instead.
- If the same script changes in the editor and on disk before a sync catches up, the file wins and Output says so.
- Want a project file, packages or more than scripts? That's [Argon](/features/argon/).
