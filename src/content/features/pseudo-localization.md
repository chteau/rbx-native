---
title: "Pseudo-localization"
description: "Catch UI that only fits in English, and pull strings into a LocalizationTable."
area: "ui"
order: 40
beta: true
---

**Beta.** Switch it on in File › Beta Features (or Settings › Beta). Expect rough edges. {.experimental}

A Pseudo-loc tile beside Show UI draws every GUI text longer, bracketed and accented, or right to left, in the 3D view and the UI Editor. Text objects that no longer fit get outlined. {.lead}

## How to use it

- The Localization dock lists the overflows, click one to jump to it.
- It also lists the place's user-facing strings (GUI text with `AutoLocalize` on, and literals client scripts set on `.Text`) and writes them into a `LocalizationTable` in Studio's own format, as one undo step.

## Limits

- The preview never touches the place, so save and undo are untouched.
- It measures overflow, it doesn't suggest fixes yet.
