---
title: "Roblox key"
description: "Optional. Only for the stuff Roblox requires auth for."
order: 30
---

Most of RbxNative works without a Roblox account. A key is for publishing, My Games, version history, DataStores, and downloading plugins from the store. {.lead}

## Making a key

1. Sign in to the [Creator Dashboard](https://create.roblox.com/dashboard/credentials) and open **API Keys**, under Open Cloud. Click **Create API Key** and name it RbxNative.
2. Under **Access Permissions**, pick an API from the dropdown, click **Add API System**, then pick its operations in the box on the right. Do that for each API below.
3. Under **Security** you can type your IP address and pick an expiration date. Both are optional. With an IP set, the key only works from that internet connection, so a stolen key is useless. But if your IP changes (new Wi-Fi, VPN, a router reboot on some providers), RbxNative gets refused until you add the new one.
4. Click **Save & Generate Key**, then **Copy Key To Clipboard**. Roblox only shows it once.

## Which scopes

Three are needed for the basics. Everything else switches one feature on, and the editor tells you which scope is missing when a feature needs it.

| API on the dashboard | Operations | What it's for |
|---|---|---|
| universe-places | `universe-places:write` | Save and publish places. **Required** |
| legacy-assets | `legacy-asset:manage` | Open private places, download avatar clothing and heads. **Required** |
| inventory | `user.inventory-item:read` | List your private experiences on Home. **Required** |
| universe | `universe.place:read`, `universe.place:write`, `universe:write` | Version history, place settings, game settings |
| legacy-groups | `legacy-group:manage` | Group experiences on Home |
| legacy-universes | `legacy-universe:manage` | Swapping the game icon in update planning |
| game-passes | `game-pass:read`, `game-pass:write` | View and edit game passes |
| developer-products | `developer-product:read`, `developer-product:write` | View and edit developer products |
| universe-datastores | the `control`, `objects` and `versions` operations | The DataStore browser |
| ordered-data-stores | `universe.ordered-data-store.scope.entry:read`, `:write` | Ordered data stores |
| memory-stores | all five | The MemoryStore browser |
| luau-execution-sessions | `universe.place.luau-execution-session:read`, `:write` | Running Luau in the cloud |
| assets | `asset:read`, `asset:write` | Uploading meshes and images |
| messaging-service | `universe-messaging-service:publish` | Publishing to MessagingService |

Want everything to just work? Add every API like this. You can leave the Restrict toggles off, or turn them on and pick your games so the key can't touch anything else.

<details class="shots"><summary>Scopes screenshots</summary>
<figure class="shot"><img src="/assets/docs/key-scopes-1.webp" width="1291" height="799" loading="lazy" alt="Creator Dashboard key permissions: assets, developer-products, game-passes, groups, legacy-assets and legacy-groups with their operations added"></figure>
<figure class="shot"><img src="/assets/docs/key-scopes-2.webp" width="1295" height="879" loading="lazy" alt="Key permissions continued: legacy-universes, memory-stores, universe-datastores and messaging-service with their operations added"></figure>
<figure class="shot"><img src="/assets/docs/key-scopes-3.webp" width="1295" height="904" loading="lazy" alt="Key permissions continued: universe-places, ordered-data-stores, universe-place-instances, luau-execution-sessions, universe and inventory with their operations added"></figure>
</details>

## Adding it

Paste it in the first-run setup or later under Home, Manage key. It goes in your OS keyring.

For scripts and CI, `rbxcloud` and the editor also read these, in this order:

1. The `RBX_API_KEY` environment variable.
2. A plain text file at `~/.config/rbx-native/api_key`. Run `chmod 600` on it, the loader warns you if other users can read it.

Never commit a key, in this repo or any other.

## Signing in

Separate from the key. Legacy Play, Team Create and presence use a Roblox sign-in, done by code from the first-run setup or Settings, Account.
