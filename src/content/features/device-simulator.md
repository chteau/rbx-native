---
title: "Device Simulator"
description: "Preview phones, tablets, consoles and headsets, in Edit and in Play."
area: "play"
order: 30
---

The Test ribbon's Device menu letterboxes the 3D view to a device in a bezel and lays out every `ScreenGui` at its logical size, clear of notches and home indicators like `ScreenInsets` asks. Rotate swaps the orientation. {.lead}

## How to use it

- Play starts the game in touch or console mode to match the device. In Legacy Play the embedded client also takes the device's size 1:1, so `ViewportSize` really is the device's.
- Show an on-screen keyboard (iPhone, iPad or Gboard style, QWERTY or AZERTY) that types into the game and rises on its own when a TextBox has focus.
- Send Android's back button to the game.
- Scale the Edit preview to fit, to actual resolution or to the device's physical size.

## Limits

- Pixel density isn't simulated, the client has no way to report one.
- The Flatpak build leaves out device simulation in Sober.

More in the docs: [Playtesting](/docs/playtesting/). {.see}
