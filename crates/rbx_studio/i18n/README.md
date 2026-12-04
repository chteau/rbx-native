# UI translations

The editor's own text, one folder per language: `en/` is the source and the
fallback, `fr/` is French. Roblox's names (classes, properties, enums,
services), Luau and the user's place are never translated.

Each folder holds `.ftl` files in a small subset of
[Project Fluent](https://projectfluent.org/): `# comments`, `key = text`
messages, indented continuation lines (joined with a newline) and
`{ $name }` placeables. Files are split by area of the editor; the file a key
sits in doesn't matter, only the key. `build/i18n.rs` compiles them into the
binary and fails the build on a malformed line or a key defined twice.

In code, `t!("key")` is the text, `t!("key", name = value)` fills in
placeables and `tn!(count, "key")` picks `key-one` or `key-other`
(see `src/i18n.rs`).

## Adding a language

1. Copy `en/` to a folder named after the language's code, the way the OS
   spells it: `de`, `pt-br`. `LANG=pt_BR.UTF-8` picks `pt-br`, and falls back
   to `pt` if only that exists.
2. Set `language-name` in `core.ftl` to the language's own name for itself
   (`Deutsch`). That's what the picker in Settings › Appearance › Language
   lists; nothing in the code needs to change.
3. Translate the values, never the keys, and keep each message's `{ $name }`
   placeables. A message you leave out shows in English.
4. If the language's plural rule isn't English's (one for 1, other for
   everything else), add it to `one_in` in `src/i18n.rs`.
5. Run `cargo test -p rbx_studio i18n`: it fails on a key English doesn't
   have, or on a placeable that doesn't match English's.
6. Run the editor with `LANG=<code>` and look at the ribbon, Settings, Home,
   Properties and a dialog: longer text must not clip.

French puts a no-break space (U+00A0) before `:` `;` `?` `!` and inside
`« »`; a test checks it.

## Adding a string

Add the English message to the area's file in `en/`, name it in code, and
add the French one to the same file in `fr/`. The tests fail if the code
names a key English doesn't have, or if English has one nothing uses.
