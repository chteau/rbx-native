---
title: "Select by query"
description: "Select every part that matches a query, then edit them all at once."
area: "editing"
order: 90
---

The Explorer's search field has a query mode (the `</>` toggle). Write what you want and Enter selects every match. {.lead}

<figure class="shot"><img src="../assets/features/select-by-query.webp" alt="A query in the Explorer search selecting matching parts" width="1280" height="721" loading="lazy"></figure>

## How to use it

- `Part where Material = Plastic and Anchored = false`
- `BasePart where Size.Y < 1`
- `* where Name ~ "Door" under Workspace.Map`
- `has tag Lava`, `attr Health > 50`
- Classes match their subclasses, components like `Size.Y` and `Color.R` work, and the tree shows a match count.
- The Command Bar takes `:select <query>` too.

## Compared to Studio

- Studio has no query selection. One Properties edit then changes every match as a single undo step.
- A query that doesn't parse says where, and a misspelled enum item suggests the closest one.
