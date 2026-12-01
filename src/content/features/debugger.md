---
title: "Script debugger"
description: "Breakpoints, stepping, Watch and Call Stack, in Edit and during Play."
area: "scripting"
order: 30
---

## How to use it

- Click the gutter to set a breakpoint. Right-click for conditional, logpoint and temporary ones, and Edit Breakpoint for the condition and log message.
- The Debug button (`F5`) runs the open script against the place. During Play, breakpoints stop server and client scripts of the running test.
- When it pauses, step into, over or out, continue or stop.
- The Watch dock shows the paused function's variables and your own watch expressions. The Call Stack dock shows how it got there.
- Each breakpoint has Studio's Trigger At contexts (Client, Server, Edit).

## Limits

- During Play, only the stopped thread waits, not the whole game. New conditions, log messages and breakpoints in scripts that had none apply from the next Play.
