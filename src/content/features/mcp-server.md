---
title: "MCP server for AI assistants"
description: "Let Claude, Cursor or VS Code read and edit the place you have open."
area: "ai"
order: 10
summary: "Let Claude, Cursor or VS Code read and edit the place you have open, set up from Settings, with building skills."
---

RbxNative has an MCP server like the one built into Roblox Studio. Point your AI client at `rbxnative --mcp` and it can work in the place you have open right now. {.lead}

## What it can do

- The same 28 tools as Studio's MCP server, same names and arguments, so a prompt or client made for Studio works unchanged.
- Search the tree, inspect instances, read, grep and edit scripts.
- Run Luau on Edit, the playtest's Server or its Client.
- Start and stop Play, read the console, grab screenshots of the viewport or the running game.
- Walk the character and send real mouse and keyboard input during Play.
- Search and insert Creator Store assets, upload images, read Roblox's docs and pull best-practice skills.
- Snapshot the place or a running Local Run, try something, and restore it to try something else.
- With several editors open, each one gets a studio ID so the client can pick.

## Compared to Studio

- It only listens on your own machine, and every edit is a normal undo step, so `Ctrl+Z` works on it.

## How to turn it on

In 0.2.1 it's under File › Beta Features › MCP server. From 0.2.2 it's a normal setting, on by default, with its own AI assistants page in Settings. The docs page has the setup for each client.

More in the docs: [AI assistants](/docs/ai-assistants/). {.see}
