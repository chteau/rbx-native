---
title: "Auto-rig"
description: "Turn an unrigged mesh or Roblox model into an R15 rig."
area: "animation"
order: 40
---

Animation Editor › Rigging › Auto-rig a mesh takes an FBX, OBJ, glTF, `.rbxm` or `.rbxmx` and makes an R15 rig out of it. {.lead}

## How it works

- It fits the skeleton and cuts the mesh into the 15 body parts.
- Smooth bends skins each part to its neighbours so elbows and knees bend without cracks.
- You preview the rig, adjust its joints, then Publish uploads it through Open Cloud.
- Bodies get outer cages, so layered clothing fits them.
- A skeleton view shows the rig's bones, the way Blender does.

## Limits

- An empty model, an already rigged one, or one with unions is refused with a clear message.

More in the docs: [Roblox key](../docs/open-cloud.html). {.see}
