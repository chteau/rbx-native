---
title: "Network Simulator"
description: "Make your playtest really lag, on purpose."
area: "play"
order: 40
---

The Network tile on the Test ribbon opens a popover shaped like Studio's: Studio's five presets (Ideal Fiber to Bad Connection 3G) plus your own, inbound and outbound latency, jitter and packet loss. {.lead}

<figure class="shot"><img src="/assets/features/network-simulator.webp" alt="The Network simulation popover with latency, jitter and packet loss" width="424" height="580" loading="lazy"></figure>

## How it works

- In Play it shapes the traffic between Local Run's server and its players, so the game itself lags.
- In Legacy Play, on Linux the client runs in its own unprivileged network namespace, so the game's UDP traffic is really delayed and dropped. Apply changes a running test right away.
- On Windows it shapes the client's UDP traffic through WinDivert and asks for admin approval the first time. On macOS it uses pf's dummynet and asks for your password.

## Limits

- TCP downloads aren't slowed.
- The Flatpak build leaves the network simulator out.

More in the docs: [Playtesting](/docs/playtesting/). {.see}
