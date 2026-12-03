---
title: "Live co-editing"
description: "Share edits live between RbxNative editors and with Studio."
area: "collab"
order: 20
beta: true
---

**Beta.** Switch it on in File › Beta Features (or Settings › Beta). Expect rough edges. {.experimental}

For places that don't use Team Create (for those, [join the real session](/features/team-create/)). With the beta on in RbxNative, and the Co-edit toggle on in the Team Presence plugin for people in Studio, edits travel live through the presence relay. {.lead}

## What it shares

- Property changes, inserts, deletes, reparenting, renames and script text.
- Remote edits are undo steps of their own.
- Concurrent script edits are merged, with conflicts kept side by side.
- Late joiners catch up from the relay's log, and a team of only Studio users can co-edit too.

## Limits

- Hosted relay only, and end-to-end encrypted like presence.
- It's beta. Keep a saved copy of your work outside the live session.

More in the docs: [Team Create](/docs/team-create/). {.see}
