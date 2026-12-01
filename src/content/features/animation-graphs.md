---
title: "Animation Graphs"
description: "Author and preview Animation Graph state machines natively."
area: "animation"
order: 20
---

The Animation Editor also authors Animation Graphs, with the same file layout as Roblox's Studio plugin, so a graph made here plays when the place opens in Studio. {.lead}

## How it works

- State machines, blends, selects, masks, trims and Clip nodes, previewed on the rig.
- Clip nodes that name a published animation id download it before the preview.
- Where Roblox's docs are silent, the behaviour was measured in real Studio and matched: RandomSequence picks what Studio picks for the same seed, Blend2D weights, interrupted blends and the rest.
