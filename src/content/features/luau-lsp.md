---
title: "Autocomplete and Script Analysis"
description: "luau-lsp built in, with a Script Analysis dock for the whole place."
area: "scripting"
order: 20
---

Autocomplete, hover docs and error squiggles come from `luau-lsp`, which ships inside RbxNative. Nothing to install, it starts the first time you open a script. {.lead}

<figure class="shot"><img src="../assets/features/script-analysis.webp" alt="Script Analysis listing warnings for a script" width="1100" height="150" loading="lazy"></figure>

## How it works

- It sees the whole place through a Rojo-style sourcemap, so `require(script.Parent.Module)` and `workspace.Baseplate` both resolve.
- Roblox's API types and docs are cached per Studio release, so completion knows every class, member, service and Enum, with descriptions.
- The Script Analysis dock lists problems in every script, open or not. Click one to jump to it.
- It warns when a script indexes a name two siblings share (`workspace.Part` with two Parts), since which one you get can change.

## Compared to Studio

- Same engine Rojo users already run in VS Code, but with the live place as the sourcemap instead of a file tree.
