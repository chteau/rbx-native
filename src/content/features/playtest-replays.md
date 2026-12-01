---
title: "Recorded playtests"
description: "Every playtest is recorded, then replayed in Edit mode."
area: "play"
order: 60
summary: "Every playtest is recorded, then replayed in Edit mode. Export one to send a teammate the exact repro."
---

Play records each player's position and camera, plus joins, deaths, respawns, damage, chat, warnings and errors. Sessions are saved as small `.rbxrec` files in your editor's config folder, never in the place. {.lead}

<figure class="shot"><img src="../assets/features/playtest-replays.webp" alt="The Playtests dock with a recorded session on the timeline" width="1280" height="721" loading="lazy"></figure>

## How to use it

- The Playtests dock (View menu, Home ribbon) lists sessions with date, length, players and deaths. Rename or delete them.
- Replay a session over the place in Edit mode, with a timeline and heatmaps for deaths and presence.
- Call `shared.rbxnative.mark(name, data)` from game code to drop your own markers. It's a no-op in a published game.
- Recording rate is Off, 5, 10 or 20 Hz (10 by default).

## Compared to Studio

- Studio doesn't record playtests.
