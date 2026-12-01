---
title: "Security Audit"
description: "Find remote handlers that trust the client too much."
area: "scripting"
order: 100
summary: "Find remote handlers that trust the client too much, plus a pre-publish check for broken ids, deprecated calls and more."
---

View › Security Audit (also a ribbon toggle) checks every script in the place. {.lead}

<figure class="shot"><img src="../assets/features/security-audit.webp" alt="The Security Audit dock listing findings" width="1280" height="721" loading="lazy"></figure>

## What it flags

- Remote handlers that let a client's arguments reach currency, `Health`, `CFrame`, `Parent`, `:Destroy()`, `Instance.new`, DataStore writes, `MarketplaceService`, `require` or `loadstring` without a check.
- Handlers that treat the Player argument as data.
- Remotes nothing on the server listens to, and calls on remotes the place doesn't have.
- `require` targets that aren't ModuleScripts, and server-only services reached from the client.

Each finding has a severity and opens its script at the line. `rbxaudit` runs the same checks from a terminal for CI.

## Compared to Studio

- Studio has nothing like it.

## Limits

- It's static analysis. Type checks, `tonumber`, `math.clamp`, whitelist lookups and early returns count as checks, and a number only counts as checked with both bounds.
