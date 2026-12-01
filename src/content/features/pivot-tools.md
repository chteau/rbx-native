---
title: "Pivot tools"
description: "Edit Pivot and Reset Pivot from the Model tab, like Studio."
area: "editing"
order: 50
---

Edit Pivot moves and turns a part's or model's pivot without moving its geometry. Move and Rotate then work around that pivot. {.lead}

## How to use it

- Model tab › Edit Pivot. Use the arrows, rings and free-drag ball to place the pivot.
- With Snap on, the pivot snaps to the selection's corners, edge middles, face middles and centre, shown as magenta points.
- Reset puts the pivot back on the bounding box's centre.
- Scaling a model works from its pivot box. Hold `Ctrl` to scale about the pivot itself.

## Compared to Studio

- Same rules as Studio's pivot docs: dragging a model carries its `WorldPivot`, deleting a `PrimaryPart` leaves the pivot where it was, and the Snap checkbox is remembered between sessions.
