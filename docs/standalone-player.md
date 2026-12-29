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

- **Ours:** Manrope and JetBrains Mono, both under the SIL Open Font License. Their licenses go in the `licenses` folder. Keep that folder with the game. Our sky and materials are made by RbxNative's own code and are under its MIT license.
- **Yours:** files you give with `--mine 123456=picture.png`, or `--mine-dir folder` with files named by their asset id. Only do that for things you made or are allowed to give away. An asset id in your place proves nothing, so ids alone are never packed.
- **Blocked:** everything else. That's all `rbxasset://` files, Roblox's materials, sky, sounds, animations and fonts, and any asset nobody said was theirs. The report lists each one and what uses it.

A file you hand over for an id we know is Roblox's is refused too. We can't know who really made a file, so that part is on you. Same for what is saved inside the place itself, like terrain and unions: it goes along as it is.

A game that runs only sees the files packed with it. It never opens a Roblox or Studio install, never downloads anything, never calls Roblox, and never reads your keys or your sign-in. The network is off for the whole program, so `HttpService` fails too.

## What you get instead

| Roblox's | In an exported game |
| --- | --- |
| Material textures, terrain too | Our own for every material, with color, relief, gloss and metal. Painted by code when a place uses one |
| Default sky, sun and moon | Our own daytime sky with clouds, and our own sun and moon |
| Default character | Plain blocks with a simple face |
| Walk, run, jump, climb, swim, sit, tool | Simple swinging arms and legs, made by code |
| Fonts | Manrope, or JetBrains Mono for code |
| Default particles, spawn pad, scroll bars | Simple shapes, drawn by code |
| Default sounds | Silence |

These still need a real free replacement: character sounds, emotes and moods, the round head mesh, the images on touch controls, and fonts that take as much room as Roblox's. Until then, text can wrap in another spot than on Roblox.

### Our sky and materials

They have the same names as Roblox's, not the same pictures, so a brick wall is still a brick wall but its bricks sit elsewhere. A material tints with the part's color like on Roblox. `Plastic`, `SmoothPlastic`, `Neon` and `ForceField` never had a picture and look as they did.

A place can use them on purpose, in the editor too:

- `rbxasset://rbxnative/materials/brick/color`, and `normal`, `roughness` or `metalness` for the other maps. Any material name in lower case works. Only metals have `metalness`.
- `rbxasset://rbxnative/sky/up`, `dn`, `lf`, `rt`, `ft` and `bk`, plus `sun` and `moon`. They fit the properties of a `Sky`.

In the editor and in Local Run you still see Roblox's sky and materials. Ours only fill in when Roblox's can't be had, for example offline with nothing downloaded yet.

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
