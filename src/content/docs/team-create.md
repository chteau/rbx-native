---
title: "Team Create"
description: "Join a place's real Team Create session, no Studio and no plugin needed."
order: 50
---

RbxNative joins Roblox's own Team Create session, the same one Studio uses. People in Studio see you like any other collaborator, they don't need to install anything. {.lead}

## Joining

1. Sign in to Roblox (first-run setup, or Settings, Account).
2. Open the place from My Games, or link the file to its Roblox place, so RbxNative knows which session to join.
3. File, Place, Join Team Create. A place with Team Create on also says so in the Output when you open it.

Joining replaces the open copy with the server's place, so save what you want to keep first. File, Place, Leave Team Create lets go.

## What you get

- Everyone's edits show up as they happen, each as its own undo step, and yours go to the others: creates, deletes, moves, renames, property changes, script text key by key, and terrain both ways.
- Everyone in the session shows as an avatar on the title bar, and in the Collaborators dock with the script they're in.
- Studio shows your camera, your selection and the script you have open, in its Live Collaborators panel and its viewport.
- Experience Settings, Basic Info, Team Create lists who's in the session and who the experience is shared with. You can add people as editors or players there.

## Good to know

- Roblox only lets friends edit a shared place, that's their rule, not ours.
- One session per account: joining from Studio with the same account kicks the other one out. After leaving, give it a minute before rejoining.
- If the server drops the session, the Output says why. A Roblox update that changes the handshake needs a new RbxNative.

## The Studio plugin (optional)

The [Team Presence plugin](https://create.roblox.com/store/asset/96675894010955) is still around for places that don't use Team Create. It connects people in Studio with people in RbxNative through a relay instead.

<a class="secondary" href="https://create.roblox.com/store/asset/96675894010955">Get the Studio plugin</a> <a class="secondary" href="/assets/TeamPresence.rbxmx" download>Download .rbxmx</a> {.get}

1. Install it from the [Creator Store](https://create.roblox.com/store/asset/96675894010955), or drop TeamPresence.rbxmx in Studio's plugins folder (Plugins tab, Plugins Folder) and restart Studio.
2. Switch on Share my presence in the plugin's Collaborators panel (Plugins tab, Presence). In RbxNative it's View, Collaborators.
3. Allow the HTTP requests when it asks, and everyone opens the same place, signed in to Roblox.

Someone has to have the place open in RbxNative, Studio can't host the relay session on its own. Presence through the relay is end-to-end encrypted with the place's key, so the relay only ever sees ciphertext.

### Live co-editing (beta)

Off by default. Turn on Beta Features, Live co-editing in RbxNative, and the Co-edit toggle in the plugin for people in Studio. It shares the same kinds of edits through the relay, and someone joining late catches up from the relay's log. Keep a saved copy somewhere that isn't only the live session.
