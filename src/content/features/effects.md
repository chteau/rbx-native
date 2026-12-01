---
title: "Effects, adornments and Highlight"
description: "Particles, beams, trails, fire, smoke, Highlight and the adornment family."
area: "renderer"
order: 20
---

## What draws

- `ParticleEmitter`, `Beam`, `Trail`, and the classic `Fire`, `Smoke` and `Sparkles`.
- `Highlight`, with its fill and outline, matched against Studio.
- `SelectionBox`, `SelectionSphere`, `Handles`, `ArcHandles` and the `*HandleAdornment` shapes, depth-tested or `AlwaysOnTop` like the docs say.
- Lights: `PointLight`, `SpotLight` and `SurfaceLight`, with shadows.

## Limits

- `WireframeHandleAdornment`, `ParabolaAdornment` and `SelectionLasso` save no geometry, so there's nothing to draw from a file.
