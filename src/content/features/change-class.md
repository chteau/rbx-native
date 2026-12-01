---
title: "Change Class"
description: "Turn a Part into a WedgePart or a Script into a LocalScript without rebuilding it."
area: "editing"
order: 70
---

Right-click an Explorer row and pick Change Class. The whole selection can change at once, in one undo step. {.lead}

## How to use it

- The picker lists related classes and your recent picks first. Search ranks prefixes first, so `tl` finds `TextLabel`.
- Before you pick, it tells you which properties the new class would drop.

## Compared to Studio

- Studio has no built-in Change Class, plugins do it by destroying and recreating the instance. Here the instance changes in place, so anything pointing at it (a `Weld.Part0`, a `PrimaryPart`, an open script tab) still does.
- Tags and attributes always survive.

## Limits

- Services can't change class.
