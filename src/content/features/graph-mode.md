---
title: "Graph mode"
description: "See and edit any script as a node graph, Blueprint style."
area: "scripting"
order: 40
---

A Code | Graph toggle above each script shows it as a node graph, in the spirit of Unreal Blueprint. It's meant for people new to scripting and for accessibility. {.lead}

<figure class="shot"><img src="../assets/features/graph-mode.webp" alt="A script shown as a node graph" width="1030" height="450" loading="lazy"></figure>

## How it works

- The Luau stays the only copy. Places still save plain Luau, and the graph is drawn from the code each time you open it.
- Every Luau construct becomes nodes (functions, loops, tables, operators, types, comments as notes), and familiar calls get friendly plain-language nodes.
- Graph edits rewrite only the statements they touch, as one undo step.
- Optimize graph tidies the layout. The layout is kept locally and never written to the place.

## Limits

- A script with a syntax error opens as one code block under a warning.
