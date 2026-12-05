---
title: "Local Run"
description: "Play your place right in the editor on our own runtime, no Roblox client needed."
summary: "Play, Run and Server & Clients on our own runtime, offline too."
area: "play"
order: 15
---

Play runs your place in the 3D view on RbxNative's own Roblox runtime, written from scratch. No Roblox client, no Sober, no sandbox publish, and it works with no internet. It's the default Play now, the real client is still there as [Legacy Play](/features/play/) until 1.0.0. {.lead}

<figure class="shot"><img src="/assets/clips/local-run.webp" alt="Play: the noob in a place running on our own runtime, with the Core GUI and player list" width="1920" height="858" loading="lazy"></figure>

## How to use it

- Play (F5) is on the Test tab and in the Test menu. Your character spawns and the game runs in the 3D view.
- Play Here drops your first character where the edit camera is.
- Run (F8) runs just the server, like Studio's Run.
- Server & Clients (F7) starts a server and 1 to 8 players, each in its own tab you can detach. Collaborators can join your run as players over the co-edit room.
- You play as your own avatar when you're signed in, the cached one offline, and the Rig Builder noob otherwise.
- To debug a run there's the Remote Inspector, the Leak Finder, the MicroProfiler, the ScriptProfiler and the Load test dock with bot players. A run can be recorded and replayed, and the [Network Simulator](/features/network-simulator/) shapes it too.
- Whole-game integration specs run from the [test runner](/features/test-runner/).

## What's in it

- A server Luau VM and one per client, on the same Luau version as Studio with Roblox's flags.
- Physics on Rapier, stepped the way Roblox steps it: constraints and movers, terrain collision and water, unions, StreamingEnabled.
- Humanoids (R6 and R15): walk, jump, climb, seats, swimming. Our own PlayerModule and Animate.
- Our own replication: FilteringEnabled, network ownership, the RemoteEvent and RemoteFunction argument rules.
- About three quarters of the API game scripts can reach, DataStores and MemoryStore included (live when you're online, local when not, with a read-only guard for your real games). The full list is in [COVERAGE.md](https://github.com/chteau/rbx-native/blob/dev/docs/research/local-run/COVERAGE.md).
- Lighting, sky, materials, shadows and particles fitted to the real client, a runtime GUI with our own clean-room Core GUI (health, backpack, player list, chat bubbles, menu) and 3D sound.

## Compared to Studio

- Studio's Play runs Roblox's engine. This is a different runtime, checked against about 3,500 goldens recorded from a real Roblox server and client, so a game can still behave differently here. When it matters, switch to Legacy Play and test in the real client.
- Server & Clients works like Studio's Clients and Servers.
- None of it is copied from Roblox code: behaviour is measured on the real client and written down.

## Limits

- Some golden rows are still off: buoyancy, pathfinding, terrain edges, BallSocket drift and the jump apex. They're listed in [CONFORMANCE.md](https://github.com/chteau/rbx-native/blob/dev/docs/research/local-run/CONFORMANCE.md).
- Plugins don't run inside a run yet. Studio loads them into Play.
- `CollectionService:CreateCollection` and `ControllerManager` characters aren't there yet.
- See-through parts blend a bit differently from Studio's.
- A `.rbxnrec` recording can't be opened in the repro viewer yet.

More in the docs: [Playtesting](/docs/playtesting/). {.see}
