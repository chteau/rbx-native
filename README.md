# rbxnative.chteau.bzh

The RbxNative website, built with [Astro](https://astro.build). Pages are
static HTML; the only React is the extruded logo on the home page and the
theme builder.

## Run it

```sh
npm ci
npm run dev       # http://localhost:4321
npm run build     # writes dist/
npm run preview   # serves dist/
```

Node 22.23 or newer.

## Where things are

- `src/pages/`: one file per URL. `docs/[slug].astro` and
  `features/[slug].astro` build a page per Markdown file. Output keeps the
  old URLs (`docs/install.html`, `features/toolbox.html`, `theme-builder/`).
- `src/content/docs/`, `src/content/features/`: the docs and feature pages,
  as Markdown. The schema is in `src/content.config.ts`.
- `src/layouts/`: `Base.astro` (the HTML shell) and `DocPage.astro` (sidebar,
  article, pager: docs and features).
- `src/components/`: the nav, footer, sidebar, pager, contributor wall, and
  the two React islands (`logo3d/`, `theme-builder/`).
- `src/data/`: nav and footer links (`site.ts`), the feature areas
  (`areas.ts`), the people on the contributor wall (`contributors.json`).
- `src/scripts/`: the plain JS the pages load (downloads dialog, reveals,
  changelog, docs copy buttons).
- `public/`: copied as is. `install.sh` and `install.ps1` live here, so
  they stay at `/install.sh` and `/install.ps1`.

## Add a page

A doc: add `src/content/docs/<slug>.md`.

```md
---
title: "Themes"          # <title>, sidebar and pager
description: "..."       # meta description and the line under the title
order: 70                # place in the sidebar
---

The first paragraph. {.lead}

## A section {#an-anchor}
```

A feature: add `src/content/features/<slug>.md` with the same fields plus
`area` (an id from `src/data/areas.ts`), and `beta: true` if it's behind
Beta Features. `order` sorts it inside its area. The features index, the
sidebar, the pager and the count update on their own. `summary` overrides
the line on the index when it should differ from `description`.

`{.class}` after a paragraph or `{#id}` after a heading sets it. Anything
Markdown can't say (figures, tables with links that need attributes) can be
plain HTML.

A link in the top bar or the footer: `src/data/site.ts`.

## Deploy

Pushing to `website` runs `.github/workflows/pages.yml`, which also runs
every day: it installs, runs `.github/scripts/contributors.py` to write
`src/data/wall.json` (GitHub contributors plus `contributors.json`), builds,
and uploads `dist/` to GitHub Pages. Without `wall.json`, a local build just
has no contributor wall.
