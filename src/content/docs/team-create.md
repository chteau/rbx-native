---
title: "Team Create"
description: "Work next to people in Studio, through a plugin."
order: 50
---

Real Team Create isn't happening, that part belongs to Roblox. What exists is a Studio plugin that talks to RbxNative through a relay. {.lead}

## Setting it up

RbxNative has its side built in, only people in Studio need the plugin.

<a class="primary" href="https://create.roblox.com/store/asset/96675894010955">Get the Studio plugin</a> <a class="secondary" href="../assets/TeamPresence.rbxmx" download>Download .rbxmx</a> {.get}

1. Install it from the [Creator Store](https://create.roblox.com/store/asset/96675894010955) (it shows up in Studio's Toolbox, Plugins), or drop TeamPresence.rbxmx in Studio's plugins folder (Plugins tab, Plugins Folder) and restart Studio.
2. Switch on Share my presence in the plugin's Collaborators panel. It opens by itself the first time, after that it's Plugins tab, Presence. In RbxNative it's View, Collaborators.
3. Allow the HTTP requests when it asks.
4. Everyone opens the same place. Each side needs to be signed in to Roblox.

## Someone has to be in RbxNative

The session runs on the computer of whoever has the place open in RbxNative. Studio can't host it on its own, so with only Studio users the plugin just says it's waiting for someone in RbxNative to open the place.

Turning on Share my presence saves the place's key and relay by itself, there's no button to press. If Studio and RbxNative each made a key, RbxNative picks up the one saved on Roblox within a minute and you're in the same room. On a place without Team Create, that just means saving once from Studio (File, Save to Roblox).

## What you get

Each side sees the other's camera, selection and open script. Presence is end-to-end encrypted with the place's key, so the relay only ever sees ciphertext.

## Live co-editing (beta)

Off by default. Turn on Beta Features, Live co-editing in RbxNative, and the Co-edit toggle in the plugin for people in Studio.

It shares property changes, inserts, deletes, reparenting, renames and script text. Remote edits are their own undo steps, concurrent script edits merge with conflicts kept side by side, and someone joining late catches up from the relay's log.

It's beta. Save your work somewhere that isn't only the live session.
