---
title: "Unions and CSG"
description: "Unions from Studio draw carved, not as boxes."
area: "renderer"
order: 30
---

Unions made in Studio show up properly: the editor runs its own CSG boolean over the union's original parts, and reads Roblox's baked mesh data where a union has no tree to carve. {.lead}

## How it works

- Nested unions, negates and the inline parts Studio writes today are followed.
- When the boolean fails, the recovered pieces still draw in their own colours.
- Exports to glTF and FBX carve unions the same way.

## Limits

- There's no Union or Negate tool to make new unions yet.
- CSG with MeshPart operands isn't supported yet.
