---
title: "Script Editor"
description: "Tabs, Luau highlighting, multi-cursor, folding and Go to Definition."
area: "scripting"
order: 10
---

Double-click a `Script`, `LocalScript` or `ModuleScript` to open it in a Script Editor tab. Highlighting understands real Luau: type annotations, `continue`, `export type`, compound assignment and string interpolation. {.lead}

<figure class="shot"><img src="/assets/features/script-editor-folds.webp" alt="The Script Editor with collapsed folds in the gutter" width="960" height="440" loading="lazy"></figure>

## How to use it

- `Ctrl+F` and `Ctrl+H` for Find and Replace in the script, `Alt+F` for Studio's function filter.
- `Ctrl`-click or right-click › Go to Definition jumps to where a name was declared, even into another module.
- Multi-cursor: `Ctrl+D` adds a cursor at the next match, `Shift+Alt+L` at every match, plus column select.
- Fold functions, branches, loops, tables and long comments from the gutter.
- Script font size is in Studio Settings › Appearance.

## Compared to Studio

- Folds you collapsed come back when you reopen the script.
- Each script has a Code | Graph toggle for [Graph mode](/features/graph-mode/), and the toolbar has [Format with StyLua](/features/stylua/) and the [Bytecode dock](/features/bytecode/).
