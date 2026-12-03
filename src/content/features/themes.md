---
title: "Themes and theme builder"
description: "Restyle the whole editor, live, and build themes in your browser."
area: "themes"
order: 10
---

A theme can change every colour, the spacing, the type scale, the widgets, the class icons and the viewport's overlays. It can make the window see-through or blurred, add hover glows and put an image behind the chrome. Default, Light, High contrast, Roblox Studio Dark and Roblox Studio Light are built in. {.lead}

<figure class="shot"><img src="/assets/features/theme-builder.webp" alt="The theme builder on the website" width="1280" height="880" loading="lazy"></figure>

## How to use it

- Settings › Appearance › Theme shows a card per theme. Install from GitHub with a progress bar, uninstall, and switch with no restart.
- The [theme builder](/theme-builder/) on this site lets you pick colours, sizes, fonts and effects on a live copy of the editor, then download the theme as a `.zip`. It starts from any built-in theme, Studio ones included.
- Themes can ship their own fonts for the interface and the code.
- A theme only names what it changes, the rest comes from Default.

## Roblox Studio Dark

<figure class="shot"><img src="/assets/clips/studio-dark.webp" alt="The editor in the Roblox Studio Dark theme" width="1280" height="720" loading="lazy"></figure>

Studio in dark mode down to the byte. Every colour was read out of real Studio 0.748 through its documented `Settings().Studio.Theme:GetColor` call, all 130 style-guide colours in every state, and mapped onto the editor: panels and the menu bar are #191A1F, fields #282931, borders #202227, text #BCBEC8, the accent #335FFF, and the script editor gets Studio's own syntax colours. Side by side with real Studio, the panel, field and menu-bar backgrounds come out pixel for pixel the same. Pick it in Settings › Appearance › Theme.

Roblox Studio Light is the same work on Studio's light mode, read from Studio 0.749. Both also take Studio's measured sizes (the 36px ribbon tab strip with 80x24 tab plates, 24px ribbon icons, 12px Explorer indents, 4px corners) and draw the ribbon with RbxNative's own full-colour icon set.

## Compared to Studio

- Studio has light and dark. That's it, and the two Roblox Studio themes are those.

More in the docs: [Themes](/docs/themes/). {.see}
