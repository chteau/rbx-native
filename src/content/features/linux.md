---
title: "Native on Linux"
description: "No Wine, no VM. Installs in one line and updates itself."
area: "platform"
order: 10
---

RbxNative is written from scratch in Rust and runs natively on Linux. Linux is the main target and what it's built and used on every day. {.lead}

<figure class="shot"><img src="../assets/features/updates.webp" alt="The automatic updates setting" width="760" height="175" loading="lazy"></figure>

## Installing

- One line: `curl -fsSL https://rbxnative.chteau.bzh/install.sh | sh`, checked against signed checksums.
- Or an AppImage, a tarball, or a Flatpak.

## Updates

- It checks GitHub for a new release on launch, verifies the signature and swaps it in for the next launch, then shows an "Updated to" note.
- Settings › Files & recovery › Updates has the switch and Check now. Flatpak updates come from Flathub instead.

## When it breaks

- A crash writes a log in the config folder's `logs`, and the next launch offers to open or copy it. Keys and tokens are masked.
- The crash notice has Report on GitHub and Discord buttons, and `rbxnative --verbose` prints more.

More in the docs: [Install](../docs/install.html). {.see}
