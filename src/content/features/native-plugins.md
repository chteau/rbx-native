---
title: "Native plugins (Luau and WebAssembly)"
description: "Write plugins for RbxNative itself, in Luau or WebAssembly."
area: "plugins"
order: 30
---

Besides Studio plugins, RbxNative has its own plugin API. A plugin is a folder with a `plugin.toml` in the plugins folder, written in Luau or compiled to WebAssembly. {.lead}

## How to use it

- Put it in `~/.config/rbx-native/plugins` (or `RBX_STUDIO_PLUGINS_DIR`).
- There are examples in [`examples/plugins`](https://github.com/chteau/rbx-native/tree/dev/examples/plugins) and a full reference in [`docs/plugins.md`](https://github.com/chteau/rbx-native/blob/dev/docs/plugins.md).
- Plugins can also drive the debugger and show colour pickers.

More in the docs: [Plugins](../docs/plugins.html). {.see}
