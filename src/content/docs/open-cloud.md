---
title: "Signing in"
description: "Optional. Sign in with Roblox for your games, saving and Team Create."
order: 30
---

Most of RbxNative works without a Roblox account. Signing in is for My Games, opening and saving your Roblox places, version history, game settings, the Toolbox, uploads, plugins from the store, Team Create and Legacy Play. {.lead}

## Signing in

The first run shows one step: a code, a link and a QR. Open the link on a phone or computer that's already signed in to Roblox, check the code matches and approve it. That's it, no password typed into RbxNative, no cookie to paste, no API key to make.

Skipped it? Sign in later from Settings, Account. That page also shows who you're signed in as, switches between accounts you signed in with before, and signs out.

## Where it's kept

- Only in your OS keyring (Keychain on macOS, Credential Manager on Windows, the Secret Service on Linux), one entry per account. Never in settings files, logs or crash reports.
- Only ever sent to `roblox.com` over https. Plugins, AI assistants, game scripts and Local Run never see it.
- Signing out wipes it from the keyring and from memory.

When Roblox stops accepting the sign-in (you signed out everywhere, changed your password, or it expired), RbxNative notices and asks you to sign in again.

## Publishing live and data stores

Publishing live, data stores, ordered data stores and memory stores all go through the sign-in, on the same routes Studio uses. Like in Studio, the DataStore browser needs **Studio access to API services** turned on for the game: if it's off, the browser says so and offers to turn it on. The memory stores you see signed in are the game's Studio test ones, kept apart from live servers, same as Studio.

## The two things that still need an Open Cloud key

Roblox has no signed-in route for these, outside a live game server:

| Feature | Key scopes |
|---|---|
| Publishing to MessagingService from Local Run | `universe-messaging-service:publish` |
| Running Luau in the cloud | `universe.place.luau-execution-session:read`, `:write` |

Make one on the [Creator Dashboard](https://create.roblox.com/dashboard/credentials) under Open Cloud, API Keys, with only the scopes you need. Restrict it to your experiences or IP if you can.

RbxNative has no screen for it any more. It reads, in this order:

1. The `RBX_API_KEY` environment variable.
2. A key an older version of RbxNative stored in your keyring. Settings, Account offers to remove it.
3. A plain text file at `~/.config/rbx-native/api_key`. Run `chmod 600` on it, the loader warns you if other users can read it.

Never commit a key, in this repo or any other.
