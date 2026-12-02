---
title: "Command line"
description: "The tools that come with a source build."
order: 80
---

Releases ship the editor as `rbxnative` (`RbxNative.exe` on Windows, inside `RbxNative.app` on macOS). `cargo build --release` from a [source checkout](/docs/install/#source) builds the rest, and names the editor `rbxstudio`. {.lead}

| Binary | What it does |
|---|---|
| `rbxnative` | The editor. `rbxnative [--select <name-or-path>] [--run <script.luau>] [--verbose] <place>`, `--help` for the rest |
| `rbxview` | Standalone 3D viewer, `rbxview place.rbxl [--screenshot out.png]` |
| `rbxdump` | Prints a file's instance tree. `--roundtrip <file>` writes it back and diffs it |
| `rbxlua` | Runs Luau against a place, or its TestEZ specs with `rbxlua test place.rbxl` |
| `rbxaudit` | Checks scripts for remote security problems, exits 1 on any High so it fits in CI |
| `rbxcloud` | Small Open Cloud CLI: `whoami`, `list`, `download`, `asset` |

## MCP server {#mcp}

The MCP server is on by default (Settings, AI assistants). Point your AI client at `rbxnative --mcp`. It can read and edit the place the editor has open, through the same tools Roblox's Studio MCP server names. [Setup for Claude, Cursor and VS Code](/docs/ai-assistants/).
