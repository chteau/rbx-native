---
title: "EditableMesh and EditableImage"
description: "Scripts build and change meshes and images at run time, and the 3D view keeps up."
area: "scripting"
order: 160
---

Scripts can make EditableMesh and EditableImage in [Play (local)](/features/local-run/), the [Command Bar](/features/command-bar/) and plugins. The 3D view redraws whatever a script changes, live. {.lead}

## How to use it

- Call `AssetService` from a script like you would in Studio. Every constructor is there: `CreateEditableMesh` and `CreateEditableImage`, the `Async` ones from an asset id, another editable or DataModel content, `CreateMeshPartAsync` and `CreateDataModelContentAsync`.
- EditableMesh has every vertex, face, normal, UV, colour, bone and FACS method, the batch calls, raycasts and closest-point queries.
- EditableImage has its pixel buffers and draw calls, with every supported `ImageCombineType`.
- For a published game to use them in real Play, turn on Allow Mesh / Image APIs in [Game Settings](/features/game-settings/) › Security.

## Compared to Studio

- The ids, the errors, how a quad gets split and the blend maths are checked against goldens recorded from a real Roblox server and client.
- In Edit they work like Studio's: no beta, no memory budget, and a fixed-size mesh can still grow. Play (local) has the client memory budget.
- The asset ownership check is real, like Studio's: you, a group your key can manage, or the experience's owner. The answer is kept on disk so offline still knows it.
- MeshParts and SpecialMeshes inside a ViewportFrame draw as their real meshes.

## Limits

- In a game, editables run on [Local Run](/features/local-run/), so its limits apply.
- Offline, loading from an asset id whose ownership was never checked fails, like Studio with no network.
