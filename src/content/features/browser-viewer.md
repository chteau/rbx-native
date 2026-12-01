---
title: "Viewer in the browser"
description: "The same renderer, running on WebGPU in a browser tab."
area: "platform"
order: 40
---

The 3D viewer builds for WebAssembly and runs on WebGPU with the same renderer, loader, quality levels and camera as `rbxview`, plus a read-only Explorer and click selection. {.lead}

## How to use it

- `rbxview --serve` hosts the page and fetches assets for it, on your own machine only (Roblox's CDNs don't allow a page to fetch assets itself).
- Switches for GUIs, lights, shadows, bloom, colour correction, decals, materials, particles, beams and trails.

## Limits

- Needs a browser with WebGPU. It's a viewer, not the editor.

More in the docs: [Command line](../docs/command-line.html). {.see}
