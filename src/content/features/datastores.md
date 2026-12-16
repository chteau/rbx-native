---
title: "DataStore browser"
description: "Browse and edit DataStores and MemoryStores from the editor."
area: "cloud"
order: 50
---

File › Data Stores (also on Home's ribbon) browses the experience's data through Open Cloud. {.lead}

## How to use it

- Stores, scopes and keys, each entry with its metadata and version history.
- Create, edit, increment, delete and roll back entries.
- Ordered data stores sorted by value.
- MemoryStore sorted maps and queues (the game's Studio test ones, like in Studio).

## Safety

- Every write is confirmed by name, and live experiences need an explicit tick.
- A stale edit shows you the newer copy instead of overwriting it.
- Needs you signed in and Studio access to API services on for the game, like in Studio. If it's off, the browser offers to turn it on.

## Compared to Studio

- Studio has no DataStore browser, you'd need a plugin or the Creator Hub.

More in the docs: [Signing in](/docs/open-cloud/#the-few-things-that-still-need-an-open-cloud-key). {.see}
