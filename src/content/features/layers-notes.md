---
title: "Layers and 3D notes"
description: "Hide, lock and solo groups of instances, and pin notes in the 3D view."
area: "editing"
order: 110
---

View › Layers opens a dock that groups instances into named, coloured layers. {.lead}

<figure class="shot"><img src="../assets/features/layers-notes.webp" alt="The Layers dock next to notes floating in the viewport" width="1280" height="458" loading="lazy"></figure>

## How to use it

- Assign instances from the dock, the Explorer's right-click menu or `Ctrl+Alt+L`.
- Hide, lock, solo or isolate a layer. Hidden parts aren't drawn or clickable, locked ones can't be clicked or dragged.
- Pin Note sticks a note to a point or an instance. Notes float over the viewport and are listed in the dock, click one to fly the camera there.

## Compared to Studio

- Studio has nothing like it. Hiding and locking only affect your edit view and never write `Transparency`, `Locked` or `Parent`.
- Layers and notes travel with the place (both file formats, co-editing and merge), but who hides what stays in your own editor data.
- Save and Publish to Roblox upload a copy without them by default, and File › Export Clean Copy writes one to disk.
