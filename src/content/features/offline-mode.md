---
title: "Offline mode"
description: "No internet? The whole editor keeps working from the cache."
summary: "The whole app works with no network, and Make available offline packs a place's assets."
area: "platform"
order: 50
---

With no internet the editor doesn't hang on requests that can't go through. It says no right away, keeps going from what it has cached, and greys out what needs Roblox. Make available offline downloads everything a place needs ahead of time, so it still plays with no network. {.lead}

## How to use it

- Offline mode turns on by itself when there's no network. You can also force it with the Offline mode switch in Settings › Account, or `RBX_NATIVE_OFFLINE=1`.
- An Offline pill sits in the title bar. Hover it for why, click it for the setting.
- Home, My Games, recent places, Free kits, the Rig Builder, your installed plugins and [Local Run](/features/local-run/) with your cached avatar all work offline.
- Ctrl+S still saves the file on this computer. On a place linked to Roblox it tells you Roblox didn't get it.
- Everything comes back on its own a couple of seconds after the network does.

## Make available offline

- Test › Offline packs the open place's meshes, textures, sounds, animations, fonts and packages, plus the stock animations, the Rig Builder noob and, when you're signed in, your avatar.
- It follows what each asset refers to, so a model's own meshes, textures and sounds come along.
- While it packs, the tile counts what it found and a click cancels. Cancel keeps what was done and the tile offers Resume.
- After that the tile shows the pack's size, with Update and Remove offline data in its menu. Output lists what couldn't be downloaded.
- The pack lives in your user cache folder, never next to the place.

## Compared to Studio

- Offline, an asset that was never cached fails to load the way it does in Studio with no network.
- EditableMesh and EditableImage keep their asset ownership answers on disk, so loads that were checked once still work offline.

## Limits

- Anything that needs Roblox is greyed out with "You're offline": Save and Publish to Roblox, Version History, Game Settings, Data Stores, the imports (they're uploads), Upload Item, and real-client [Play](/features/play/).
- Creator Store searches in the Toolbox and Popular plugins, plugin installs and your key's status on Home say they need the network.
- The pack only sees asset ids written in the place. Ids a script builds at run time (from a DataStore, or glued from strings) aren't found.
- Built-in content like the sky, studs and fonts comes from Studio's content packages, which get downloaded the first time the editor renders anything online.
- Packages in a pack don't auto-update, it keeps the version it downloaded.
