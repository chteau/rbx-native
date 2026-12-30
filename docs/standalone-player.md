# Standalone games

File > Export > Export as App turns a place into an app that runs by itself. Whoever plays it needs no Roblox, no Roblox account and no internet. How to change the interface from Luau is in [rbxnative-api.md](rbxnative-api.md).

## From a terminal

```
rbxnative export MyPlace.rbxl --out games --title "My Game" --target windows --universe 123456
```

It uses the sign-in stored by the editor to find out which assets are yours. `--universe` is the experience the place belongs to, so its group's assets count.

`rbxplayer export` takes the same options but can't sign in, so everything uploaded to Roblox stays out unless you hand it over with `--mine`. The list at the end says why each asset is left out: not looked up, not downloaded, made by somebody else, made by Roblox, or something Roblox says nothing about.

- `--target` is `windows`, `linux`, `macos`, `android` or `ios`.
- `--check` only tells you what would be left out. `--strict` stops when the place needs something that has nothing in its place. `--report file.json` saves the whole list.
- `--style classic` picks the other interface.
- `--replace` puts it over an earlier export.
- `--version-name 1.2.0` and `--version-code 7` are the version players see and the number the stores compare.
- `--format aab` makes an app bundle for Google Play instead of an `.apk`. `--products`, `--test-store`, `--ads` and `--for-kids` are for selling things and showing ads. All of that is in [shop-and-ads.md](shop-and-ads.md).
- `--offline` looks nothing up. Hand over your files with `--mine 123456=picture.png` or `--mine-dir folder`, named by asset id.

## The players

An app is a player with your game attached. Released versions of the editor download the one for each system the first time you need it, and check it against the signed `SHA256SUMS`. If you build from source, build the player too:

```
cargo build --release -p rbx_player
```

The editor finds it next to itself. For other systems, put players in a folder and point `RBXNATIVE_PLAYERS` at it: `windows-x64/rbxplayer.exe`, `linux-x64/rbxplayer`, `macos-arm64/rbxplayer`, `android/*.so`, `ios-arm64/rbxplayer`. `.github/release/android-env.sh` prints what cargo needs for Android. App bundles and phone games that sell something or show ads need a bit more, see [Building the templates yourself](shop-and-ads.md#building-the-templates-yourself).

## Which assets go in

Being able to use an asset on Roblox doesn't mean you can ship it outside Roblox.

- **Ours:** the sky, materials, character, animations, sounds, icons and effects we made, plus Manrope and JetBrains Mono under the SIL Open Font License. Their licenses go in the `licenses` folder. Keep that folder with the game.
- **Yours:** made by whoever owns the game, by its group, or by the person who owns the group. Roblox says who made each one. Files you keep beside the place are yours too, see [Local only](asset-manager.md#local-only-or-on-roblox).
- **Blocked:** everything else. That's all of Roblox's own files (`rbxasset://`, its materials, sky, sounds, animations and fonts) and everybody else's uploads. The report lists each one, who made it and what uses it.

A file you hand over for an id we know is Roblox's is refused too. What's saved inside the place itself, like terrain and unions, goes along as it is, so that part is on you.

A game that runs only sees the files packed with it. It never opens a Roblox or Studio install, never downloads anything, never calls Roblox, and never reads your keys or your sign-in.

## Our character

Plain blocks, a round head and a smile, so you can make it yours. It has the standard part, joint and attachment names and sizes, so scripts, tools, clothes, hats and animations made for R15 or R6 work on it. Color it with each part's `Color` or with `BodyColors`, dress it with a `Shirt` and `Pants`, and swap the smile with the `face` decal in its head.

- It comes in three bodies, and you pick one in the export window or with `--body`:
  - `r15`: fifteen parts, and you can see where they bend.
  - `r15classic`: R15 that looks like R6. Same parts, joints and animations as R15, but the body is the plain six blocks.
  - `r6`: six parts and the R6 animations.
- If you don't pick, it follows the avatar type of your place. You can also set it in the place, with a string attribute `RbxNativeBody` on `StarterPlayer`: `R15`, `R15Classic` or `R6`.
- `Players:CreateHumanoidModelFromDescription` gives you one of ours too, in the colors of the description. Clothes and accessories stay with Roblox.
- A place with its own `StarterCharacter` or its own `Animate` script keeps them.
- A place can also use our files by name, in Local Run too. The animations are at `rbxasset://rbxnative/animations/r15/walk.rbxm` (or `r6`, and `run`, `idle`, `dance2` and so on, `dance2-3` for the third version of one). The R15 limbs are at `rbxasset://rbxnative/character/UpperArm.mesh` and so on, one file for left and right, and the ones that show their joints in `character/jointed/`. On Roblox itself those paths lead nowhere.
- Steps, jumping, landing, falling, swimming, splashing, getting up and dying have sounds of our own, made in code. They're `steps.wav`, `jump.wav`, `land.wav`, `fall.wav`, `swim.wav`, `splash.wav`, `get_up.wav` and `out.wav` in `rbxasset://rbxnative/sounds/`. A place with its own `RbxCharacterSounds` keeps it.

## Our sky and materials

They have the same names as Roblox's, not the same pictures, so a brick wall is still a brick wall but its bricks sit elsewhere. Loose ones like asphalt, grass, sand and concrete are shifted from patch to patch so you don't see them repeat, like `MaterialPattern.Organic`. A material tints with the part's color like on Roblox. `Plastic`, `SmoothPlastic`, `Neon` and `ForceField` never had a picture and look as they did.

Beams, trails and particles that use one of Roblox's built-in pictures (`rbxasset://textures/particles/...`) get one of ours with the same job: a glow, a flame, smoke, sparks, a star. A name we don't know becomes a soft glow.

A place can use them on purpose, in the editor too:

- `rbxasset://rbxnative/materials/brick/color`, and `normal`, `roughness` or `metalness` for the other maps. Any material name in lower case works. Only metals have `metalness`.
- `rbxasset://rbxnative/sky/up`, `dn`, `lf`, `rt`, `ft` and `bk`, plus `sun` and `moon`. They fit the properties of a `Sky`.

In the editor and in Local Run you still see Roblox's sky and materials. Ours only fill in when Roblox's can't be had, for example offline with nothing downloaded yet.

## Playing with others

A game is for one player unless you say otherwise. `--play friends` lets a player open their game to friends, `--play server` is for servers you run yourself. Both are in [multiplayer.md](multiplayer.md).

## How fast it runs

Start a game with `RBXPLAYER_STATS=1` and it prints how many pictures it really shows a second, the longest wait between two, what a picture costs and the graphics level it's at:

```sh
RBXPLAYER_STATS=1 "./My Game"
```

## What doesn't work yet

- Gamepads on a phone are written but nobody has tried one yet. The touch controls go away while you play with one and come back when you touch the screen.
- Purchases on a computer and in games with friends (always answered "not bought"). On phones they're written but nobody has tried them in a real store yet, see [shop-and-ads.md](shop-and-ads.md).
- Teleports outside of `rbxserver`.
- Text can wrap in another spot than on Roblox, our font isn't as wide.
