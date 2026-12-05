---
title: "Controller Emulator"
description: "A virtual gamepad that the real client sees."
area: "play"
order: 50
---

Test › Controller opens an emulator for a Generic Gamepad, PS4, PS5, Xbox or Generic Handheld. Click and drag the drawn pad, or drive it from the keyboard with mappings you can edit. {.lead}

## How it works

- In Play the game sees it as Gamepad1.
- No script can fake gamepad input in the real client, so in Legacy Play it plugs in a real virtual controller (Linux uinput) with the ids and layout of the real pad, while the window is open.
- On Windows it's a ViGEmBus Xbox 360 or DualShock 4 pad, through a `ViGEmClient.dll` you put next to the editor.

## Limits

- Not in the Flatpak build.
- The Windows side hasn't been tried on a real PC yet.

More in the docs: [Playtesting](/docs/playtesting/). {.see}
