---
title: "Windows and macOS"
description: "Experimental builds for Windows 10/11 and Apple Silicon Macs."
area: "platform"
order: 20
---

The same editor builds for Windows (x64) and macOS (Apple Silicon). Both are experimental: expect crashes and missing bits, and please report what breaks. {.lead}

## Good to know

- Windows: a per-user setup or `install.ps1`, opens `.rbxl` and `.rbxlx` files. Legacy Play runs the Roblox client inside the 3D view.
- macOS: a `.dmg` or `install.sh`. Legacy Play runs the game in the Roblox app. The app is signed but not notarized, so the first open needs right-click, Open.
- No GPU that can draw (like some Windows on ARM VMs) falls back instead of crashing.

More in the docs: [Install](/docs/install/). {.see}
