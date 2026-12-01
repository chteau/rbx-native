---
title: "ViewportFrame editing"
description: "Set up a ViewportFrame's camera and contents visually."
area: "ui"
order: 30
---

Select a `ViewportFrame` in the UI Editor and a sheet opens over the canvas that draws its contents large. {.lead}

## How to use it

- Fly, orbit and pan a camera. Its pose is written to the frame's `CurrentCamera`, created for you if missing.
- Fit, reset and top views.
- A Workspace picker clones models and parts into the frame.
- The frame's lighting and image fields sit beside it and update live. A whole camera flight is one undo step.

## Compared to Studio

- In Studio you set this up with scripts or by hand-placing a camera and guessing.
