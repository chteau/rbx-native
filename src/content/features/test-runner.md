---
title: "Luau test runner"
description: "Run a place's TestEZ specs headlessly, in the editor or in CI."
area: "scripting"
order: 90
---

ModuleScripts named `*.spec` or `*.test` show up in the Script Editor's Tests dock as a tree. Run all or one, see what each test printed and how it failed, and jump to the failing line. {.lead}

<figure class="shot"><img src="../assets/features/test-runner.webp" alt="The Tests dock with TestEZ specs" width="1280" height="800" loading="lazy"></figure>

## How it works

- Each spec file runs over its own fresh copy of the place, on a simulated clock, so `task.wait(30)` takes no time.
- `describe`, `it`, `expect` with TestEZ's matchers, hooks, `SKIP` and `FOCUS`, plus Jest-Lua style names like `toBe`.
- From a terminal: `rbxlua test <place or project folder> [--filter] [--format json] [--junit]` exits 1 on failure, so CI can run it.

## Compared to Studio

- Studio has no built-in test runner.
