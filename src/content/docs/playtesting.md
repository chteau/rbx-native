---
title: "Playtesting"
description: "Hit Play and the game runs right in the editor."
order: 40
---

Play runs the place on our own runtime, [Local Run](/features/local-run/), and needs nothing extra, not even a network. The old way, running it in the real Roblox client, is still there as Legacy until 1.0.0. On Linux that one goes through [Sober](https://sober.vinegarhq.org) or Roséline. {.lead}

## Play

- Play (F5) spawns your character and runs the game in the 3D view.
- Play Here drops your first character where the edit camera is. Respawns go back to a SpawnLocation.
- Run (F8) runs just the server, like Studio's Run.
- Server & Clients (F7) starts a server and 1 to 8 players, each in its own tab.
- Shift+F5 stops.

Same keys as Studio, and you can change them in Keyboard Shortcuts.

## Legacy Play

Settings, Files & recovery, Play client, then pick "Legacy: Sober / Roséline". Play then publishes a copy of your place to a private sandbox experience and opens it in the real client, like before. Invite and the offline lock only show up on the Test tab in that mode. It stays until 1.0.0.

On Linux you need Sober or Roséline, installed separately:

```
flatpak install flathub org.vinegarhq.Sober
```

Roséline works too, its app id is `net.buwryy.Roseline`. On Windows and macOS it's the Roblox app. You also need to be signed in to Roblox, from the first-run setup or Settings, Account.

### Which client runs

- Sober goes first when it's installed.
- No Sober, Play uses Roséline.
- If Sober says it can't join, for example while it's waiting on an update for a new Roblox version, the test opens in Roséline instead when you have it.

Before each Legacy Play the editor checks whether your client has a newer build and installs it. You'll see "Updating Sober…" on the button and a line in Output.

## Good to know

- No Sober installed? Nothing changes, Play never touches Flatpak.
- In Roséline, Roblox's own menus stay the desktop ones. Output says so.
- The Flatpak build of RbxNative leaves out the network simulator, controller emulator and Sober device simulation.
