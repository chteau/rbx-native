---
title: "Freeze Rotation"
description: "Zero out an instance's rotation without it moving, like Blender's Apply Rotation."
area: "editing"
order: 150
---

Right-click in the Explorer › Freeze Rotation sets the instance's `Orientation` to `0, 0, 0` while it keeps looking exactly the same. {.lead}

## How it works

- A model's pivot loses its turn, no part moves.
- A block turned by quarter turns is re-described unturned, with its size axes swapped and decals moved to the right faces.
- A `MeshPart`'s triangles get baked into a new mesh, uploaded as a real asset and checked before it's swapped in.

## Compared to Studio

- Asked for on the DevForum since 2021. Studio has nothing for it.

## Limits

- Baking a MeshPart needs your Open Cloud key, since it uploads a new mesh.

More in the docs: [Roblox key](../docs/open-cloud.html). {.see}
