---
title: "Bytecode dock"
description: "See what Luau compiles your script into, live as you type."
area: "scripting"
order: 50
---

Script › Bytecode opens a dock with the bytecode listing for the open script, the compiler's remarks (what got inlined, what didn't) and the native codegen's IR and assembly. {.lead}

## How to use it

- Pick the optimization and debug level like `luau-compile`'s `-O` and `-g`.
- Pick the target: x64 Windows, x64 Linux/macOS, ARM64 or this machine.
- Click a source line in the listing to jump to it.

## Compared to Studio

- Studio has no bytecode view. Roblox mode treats `Vector3` as Luau's native vector, so `Vector3.new(1, 2, 3)` folds into a constant like it does in game, unlike the online playground.
- Idea from a DevForum feature request.
