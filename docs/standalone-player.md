# Standalone games

You can turn a place into an app that runs by itself. Whoever plays it needs no Roblox, no Roblox account and no internet. It's early, and it's a command for now. There's no button in the editor yet.

## Make one

You need a player built for the system the game is for:

```
cargo build --release -p rbx_player
```

Then:

```
rbxplayer export MyPlace.rbxl --out games --title "My Game"
```

Add `--target windows --player path/to/rbxplayer.exe` to make a Windows game on Linux, and so on for `linux` and `macos`.

- **Linux and Windows:** a folder with one program in it, the game included.
- **macOS:** a `.app`. It isn't signed, so sign it yourself before you hand it out.

`--check` only tells you what would be left out. `--strict` stops when the place needs something that has nothing in its place. `--report file.json` saves the whole list.

## Which assets go in

Being able to use an asset on Roblox doesn't mean you can ship it outside Roblox. So the export only packs what you hand it.

- **Ours:** the character, its face and its animations, made for RbxNative and MIT like the rest of it. Also Manrope and JetBrains Mono, both under the SIL Open Font License. Their licenses go in the `licenses` folder. Keep that folder with the game.
- **Yours:** files you give with `--mine 123456=picture.png`, or `--mine-dir folder` with files named by their asset id. Only do that for things you made or are allowed to give away. An asset id in your place proves nothing, so ids alone are never packed.
- **Blocked:** everything else. That's all `rbxasset://` files, Roblox's materials, sky, sounds, animations and fonts, and any asset nobody said was theirs. The report lists each one and what uses it.

A file you hand over for an id we know is Roblox's is refused too. We can't know who really made a file, so that part is on you. Same for what is saved inside the place itself, like terrain and unions: it goes along as it is.

A game that runs only sees the files packed with it. It never opens a Roblox or Studio install, never downloads anything, never calls Roblox, and never reads your keys or your sign-in. The network is off for the whole program, so `HttpService` fails too.

## What you get instead

| Roblox's | In an exported game |
| --- | --- |
| Material textures | A plain surface in the part's color |
| Default sky, sun and moon | A gradient, drawn by code |
| Default character | RbxNative's own, R15 or R6 like the place asks, with a face that blinks |
| Walk, run, jump, fall, climb, swim, sit, tool | RbxNative's own animations |
| Wave, point, cheer, laugh and the three dances | RbxNative's own animations |
| Fonts | Manrope, or JetBrains Mono for code |
| Default particles, spawn pad, scroll bars | Simple shapes, drawn by code |
| Default sounds | Silence |

These still need a real free replacement: material textures (terrain too), character sounds, the round head mesh, the images on touch controls, and fonts that take as much room as Roblox's. Until then, text can wrap in another spot than on Roblox.

### The character

It has the standard part, joint and attachment names and sizes, so scripts, tools, hats and animations made for R15 or R6 work on it. Each part's `Color` changes its skin or clothes, and so does `BodyColors`.

- A place with its own `StarterCharacter` or its own `Animate` script keeps them.
- `--look classic` gives players plain blocks with simple animations instead.
- A place can also use our files by name, in Local Run too. The animations are at `rbxasset://rbxnative/animations/r15/walk.rbxm` (or `r6`, and `run`, `idle`, `dance2` and so on, `dance2-3` for the third version of one). The meshes are at `rbxasset://rbxnative/character/Head.mesh` and so on, and their picture is `Character.png` next to them. On Roblox itself those paths lead nowhere.

## What works

Scripts, physics, the character, the camera, your own GUI, sounds you packed, keyboard and mouse. F11 is full screen. DataStores are saved on the player's computer.

## What doesn't yet

- Multiplayer. It's one player, on their own.
- Gamepads. The game understands them, but the window doesn't read them yet.
- Roblox's own screens: chat, player list, health bar, backpack and the Escape menu. Close the window to leave.
- Purchases (always answered "not bought") and teleports.
- An icon on the file itself. `--icon` sets the window's icon, which macOS doesn't show.
- Android and iOS. The part that runs and draws the game doesn't know about windows, so a phone app can use it, but nobody wrote that app yet.

Before you sell or share a game: this folder doesn't include the licenses of the Rust libraries in the player yet. The editor's own packages have them in `THIRD-PARTY-LICENSES.html`.
