---
title: "Module require graph"
description: "Draw every require in the place, and spot cycles and broken ones."
area: "scripting"
order: 110
beta: true
---

**Beta.** Switch it on in File › Beta Features (or Settings › Beta). Expect rough edges. {.experimental}

View › Require Graph draws every script and ModuleScript with an edge for each `require` it can follow: services, `WaitForChild`, `FindFirstChild`, dot chains, `script.Parent`, locals and require-by-string paths. {.lead}

## What it shows

- Cycles in red.
- A client script requiring something in ServerScriptService or ServerStorage in amber, since that fails at run time.
- A require it can't follow (a dynamic path, an asset id) as a dashed edge with its text and line.
- A side list with all of those plus modules nothing requires.

Click a box to open its script, or an edge's line badge to open the `require`.
