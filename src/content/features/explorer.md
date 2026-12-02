---
title: "Explorer"
description: "The place's tree, with more editing straight from the rows than Studio gives you."
area: "editing"
order: 10
---

The Explorer works like Studio's: services in Studio's order, the tree, selection, drag to reparent. On top of that you can insert, rename and reorganise without ever touching Properties. {.lead}

<figure class="shot"><img src="/assets/features/explorer.webp" alt="The Explorer tree with Workspace expanded" width="330" height="420" loading="lazy"></figure>

## How to use it

- Hover a row and hit the `+` (or `Ctrl+I`) to insert any browsable class under it. Classes that parent can't take are greyed out, not hidden.
- Right-click a row for Cut, Copy, Duplicate, Paste Into, Rename (`F2`), Insert Object, Group, Ungroup, Delete, Copy Path, Select Children, Expand All, Collapse All, Copy Properties, Paste Properties, Change Class and Freeze Rotation.
- Drag one row, or any row of a multi-selection, onto another to reparent. `Escape` cancels the drag.
- The search field filters the tree as you type. Switch it to query mode for [Select by query](/features/select-by-query/).
- Select a `Folder` and give it an Explorer Colour in Properties to colour-code it.
- `Ctrl`/`Shift`-click to multi-select, and the whole tree is keyboard driven (arrows, `Home`/`End`, type-ahead).

## Compared to Studio

- Search results can still be expanded and browsed without clearing the search, and searching keeps your selection.
- Folder colours live in a local file next to your editor data, not in the place, so Studio never sees an invented property.
- Deleting a service is refused everywhere, so you can't end up with a place without `Workspace`.

## Limits

- A folder colour is keyed by its path, so renaming or moving the folder drops the colour.
