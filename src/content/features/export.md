---
title: "Export to glTF, FBX and files"
description: "Get your place or selection out as glTF, FBX, .rbxm or .rbxl."
area: "editing"
order: 140
---

## How to use it

<figure class="shot"><img src="../assets/features/export-fbx.webp" alt="A place exported as FBX opened in Blender" width="1280" height="720" loading="lazy"></figure>

- File › Export as FBX (or right-click in the Explorer) writes the selection or place as one binary FBX, ready for Blender, Maya or Studio's 3D Importer.
- File › Export as glTF writes Workspace with the instance tree kept, like Studio's own glTF export.
- Right-click an Explorer row to save it as `.rbxm`/`.rbxmx`, or export its mesh.
- File › Save to File As writes the whole place under a new name and keeps editing that file.

## Compared to Studio

- Exports look like the viewport: unions are carved properly, part colours are baked into textures for FBX, Neon comes out emissive.
- Multi-material parts become one mesh per surface so importers don't grey them out.
