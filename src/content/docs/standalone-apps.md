---
title: "Export as an app"
heading: "Turn a place into an app"
description: "Windows, macOS, Linux, Android and iOS apps out of a place, no Roblox needed to play them."
order: 55
---

File › Export › Export as App makes your place a program of its own. Whoever plays it needs no Roblox, no account and no internet. {.lead}

## Make one

1. Open the place and pick File › Export › Export as App.
2. Give it a name and an icon. The app id is what the system knows it by. Keep the same one for updates.
3. Pick the system. One app per system, and you can make all of them from the same computer.
4. Pick who plays: one player, friends, or everybody on [your own server](/docs/multiplayer-apps/).
5. Pick the interface: our own look, or the classic one Roblox players know.
6. Check the assets, choose a folder, Export.

The first export for a system downloads the player for it and checks it against our signed checksums.

| System | You get | Good to know |
|---|---|---|
| Windows | A folder with one `.exe` | Not signed, so Windows asks before the first start |
| macOS | A `.app` for Apple chips | Not notarized: right click, then Open, the first time |
| Linux | A folder with one program | Needs a Vulkan or OpenGL driver |
| Android | An `.apk`, or an app bundle for Google Play | Signed with a key in RbxNative's settings folder. Back it up, updates need the same one |
| iOS | An `.ipa` | You sign it with your own Apple developer account |

Keep the `licenses` folder with the game when you share it.

## Which assets go in {#assets}

Being able to use an asset on Roblox doesn't mean you can ship it somewhere else. So an app only carries what's yours:

- **Yours:** made by whoever owns the game. For a group's game that's the group, or the person who owns the group. RbxNative asks Roblox who made each one, you need to be signed in for that. Files you keep on your computer as [local only](/features/asset-manager/) are yours too.
- **Never:** anything of Roblox's. The death sound, the fonts, the sky, smoke, explosions, material textures, the default character and its animations.
- **Left out:** everybody else's. The window lists each one, who made it and what uses it.

What we can replace, we do, with things we made or that are free to ship: our own sky, materials, character, animations and effects, and the Manrope and JetBrains Mono fonts. The rest is missing, and the list says so before you export.

### Our character {#character}

Plain blocks, a round head and a smile, so you can make it yours. It's built like Roblox's own R6 and R15, with the same part, joint and attachment names and sizes, so your scripts, tools, clothes, hats and animations work on it. Your own `StarterCharacter` or `Animate` script still wins.

It comes in three bodies. Pick one in the export window or with `--body`:

- `r15`: fifteen parts, and you can see where they bend.
- `r15classic`: moves like R15, looks like the plain six blocks of R6.
- `r6`: six parts and the R6 animations.

If you don't pick, it follows the avatar type of your place.

Steps, jumps, landing, swimming and the rest have sounds of our own, made in code. They're in `rbxasset://rbxnative/sounds/` if you want one somewhere else, like `jump.wav`. Your own `RbxCharacterSounds` still wins.

### Our sky and materials {#materials}

A daytime sky with clouds, a sun and a moon, and all 39 materials that have a texture on Roblox. Same names, our own pictures: a brick wall is still a brick wall, but its bricks sit elsewhere. You can name them yourself too, like `rbxasset://rbxnative/materials/brick/color` or `rbxasset://rbxnative/sky/up`.

Beams, trails and particles that use one of Roblox's built-in pictures get one of ours with the same job: a glow, a flame, smoke, sparks, a star.

What's saved inside the place itself, like terrain and unions, goes along as it is. That part is on you.

## What the app can do

Scripts, physics, the character, your UI, sounds, gamepads on a computer, touch controls on phones. DataStores are saved on the player's device. F11 is full screen on a computer.

A running app only sees the files packed with it. It doesn't open a Roblox or Studio install, doesn't read your keys and doesn't call Roblox. Phone games can [sell your products through the phone's store and show ads](/docs/shop-and-ads/), if you set that up. On a computer `MarketplaceService` always answers that nothing was bought.

The menu, hotbar and the rest can be restyled from Luau, see [the rbxnative API](/docs/rbxnative-api/).

## From a terminal

```
rbxnative export MyPlace.rbxl --out games --title "My Game" --target windows --universe 123456
```

`--universe` is the experience the place belongs to, so a group's assets count as yours. `--check` only shows what would be left out. `--strict` stops when something would be missing. `--style classic` picks the other interface and `--replace` puts it over an earlier export. `rbxnative export --help` has the rest.

To see how fast a game really runs, start it with `RBXPLAYER_STATS=1`. It prints the pictures it shows a second and what each one costs.
