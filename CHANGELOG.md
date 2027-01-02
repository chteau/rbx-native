# Changelog

## Unreleased

- **Rock looks like rock, and planks like planks.** All terrain was as round as sand. Rock, Basalt, Ice, Slate and Cracked Lava are rough now, Cobblestone, Pavement and Concrete are cut in steps, and Brick and Wood Planks come in cubes, with the sizes I measured in Studio. Players walk on that shape and rays hit it, so they stand where they do on Roblox on planks (they were 2 studs too high) and cobblestone. The bumps of rock are as big as Roblox's but not in the same places, so a prop set right on a rock can sit a little high or low (@chteau)
- **Grass blades have the right color in places with the old materials.** They took the grass color as it is, while Roblox turns the whole picture toward it, so red grass is pink there and bright green leans to yellow. The ground already did that, now the blades on it do too. And a screenshot has all of its grass, not just the patch closest to the camera (@chteau)
- **Dig under something and it falls.** In Play, a part that had gone to sleep on terrain stayed in the air when a script dug the ground out from under it. It wakes up now and drops, like on Roblox (@chteau)
- **Custom terrain materials.** `Terrain:SetMaterialSlot`, `GetMaterialSlot` and `ResetMaterialSlot` work like in Studio, and ground made of a place's own slots is drawn: each in its material or variant, in its own colour, with its own grass when it's made of Grass. Before this, a place that had some opened with no terrain at all. Raycasts and footsteps find the material a slot is made of, `WriteVoxelChannels` takes `SolidMaterialIndex` up to 63, and the terrain tools list the place's slots after the usual materials (@chteau)
- **`Player.Presence` works in Local Run and exported multiplayer games.** Roblox wants rounds to wait for it now that ads can play while somebody joins, and here it was an unknown property. A player is `Loading` from `PlayerAdded` until their game has the place, then `Connected` for good. There's no fake ad to keep them waiting longer yet, like Studio's Player Emulator has (@chteau)
- **Places saved as Roblox Archives open.** Studio starts saving to Roblox as `.rbx` in mid-January, and every download that wasn't an `.rbxl` inside was "not a place". A place or model that arrives that way is unpacked now, and you can open an `.rbx` from your computer too: it opens as a copy, so Save makes an `.rbxl` and your archive stays as it was. Studio keeps the text of every script apart from the place in there, which Roblox's page doesn't mention: they're put back where they belong. Tried on files saved by Studio itself (@chteau)

## v0.5.1

- **Export a place as an app of its own.** File › Export › Export as App… makes a Linux, Windows, macOS or Android game out of a place, and whoever plays it needs no Roblox and no account. Only files that are yours go in: made by the game's owner, by its group, or by the person who owns the group. Everything of Roblox's stays out, with our own in its place, and a report says what was left out and what uses it. `rbxnative export` does the same from a terminal, and gamepads work: see `docs/standalone-player.md` (@chteau)
- **The export says why each asset is left out.** Everything it couldn't check was "not confirmed as yours", so your own pictures looked like somebody else's when you just weren't signed in. It now counts them by reason: not looked up, didn't download, made by somebody else, made by Roblox, or nothing known about it. When it's only the sign-in it tells you so, and Look again asks again for what failed (@chteau)
- **Exported games can be multiplayer.** Pick it when you export: `--play friends` lets a player open their own game and send an invite, `--play server` gives you a server program (`rbxserver`) to run yourself. It's our own engine and our own network, never Roblox's, and nothing goes through a server of mine. Same scripts in both. [How it works](docs/multiplayer.md) (@chteau)
- **A "Play together" page in the menu of exported games.** Host, paste an invite, see who plays on your Wi-Fi, pick a server, and mute, block or report somebody. Scripts can do the same with `rbxnative.Multiplayer` (@chteau)
- **Players in an exported multiplayer game can talk.** There are ready-made phrases from the start. Writing your own text only works once the game has a filter (`rbxnative.Chat:SetFilter`) or the server has a word list, so nobody ships an open chat by accident (@chteau)
- **Your server code stays yours.** With `--play server` the players' copy has no ServerScriptService, no ServerStorage and no server script source in it. Only the server's folder has them (@chteau)
- **Players can log in, so they're the same player on every device.** For games on your own server: Google, Apple or Discord, in the player's own browser. Everybody starts as a guest and nobody has to. Somebody with progress in both places picks which one to keep, and the server only ever stores an id, no name and no email. There's an Account page in the menu, a page to delete the account from the web, and `rbxnative.Account` for scripts. `docs/accounts-and-ai.md` has the setup step by step and a privacy policy to start from. I haven't tried it against the real companies yet, only a made-up one (@chteau)
- **`TextGenerator` works in games on your own server.** Your scripts stay the same as on Roblox. The server asks Anthropic, OpenAI or anything with an API like theirs, with your key and limits from `server.toml`. Players are asked once before their words go there, can change their mind, and can report an answer. `rbxnative.AI:IsAvailable()` tells you when to use your written lines instead (@chteau)
- **Exporting stops when there's a key in your place.** API keys, tokens, webhooks and private keys left in a script, a value or an attribute: it says which script and which line, never the key itself. If it isn't one, say so with This is no key, or `--not-a-key` in a terminal (@chteau)
- **Local Run: `AudioTextToSpeech` speaks more than English.** The Spanish, German, Italian, French, Chinese, Hindi, Japanese, Arabic, Korean and Portuguese voice ids use your system's own voices when it has them. On Linux that's speech-dispatcher with eSpeak NG. Windows, macOS and phones are in but untested. Windows, Linux and iOS also go by whether the voice id is a man's or a woman's, as far as the system has both (@chteau)
- **Exported phone games can sell things.** Your developer products, game passes and subscriptions go through the App Store or Google Play, and `MarketplaceService` stays the same for your scripts. Say what is what in a `products.toml`. What was paid is written down before your script hears of it, so a crash in the middle never eats a purchase or gives it twice. There's a test store to try it out, where nothing is paid. I don't have a developer account at either store, so nobody has bought anything for real yet: test it well before you publish (@chteau)
- **`rbxserver` checks every purchase itself.** For a game on your own servers, the player's app sends the store's proof, and the server looks at it with Apple's certificate or asks Google before anything is given. A proof only works once (@chteau)
- **Ads in exported phone games, if you want them.** `rbxnative.Ads` shows an ad a player asks for and tells you if they watched it to the end. They're off by default, ask for consent first, aren't personalized unless you say so, and a game made for children has none at all (@chteau)
- **Export for Google Play.** `--format aab`, or App bundle in the export window, makes what Play wants, signed with your upload key. Apps target Android 16 now, and you can set the version and its number for every system (@chteau)
- **Exported Android games have the whole screen.** The status bar and the home bar are gone, swipe from the edge to get them back for a moment. Buttons, the thumbstick and the rest of the interface stay clear of the camera's hole and of round corners. Not tried on a phone yet (@chteau)
- **iOS exports have your icon at the sizes iPhones and iPads want**, and the asset catalog for the App Store beside the `.ipa`. The picture you picked went in as it was, so an iPad had none of its own. What's left to do on a Mac is in [shop-and-ads.md](docs/shop-and-ads.md) (@chteau)
- **Gamepads in exported phone games.** Connect one to an Android phone, an iPhone or an iPad and it works like on a computer, for your scripts and for the default controls. The thumbstick, the jump button and the buttons of `ContextActionService` go away while it's in use, and touching the screen brings them back. Not tried on a phone yet (@chteau)
- **`UserInputService.GamepadEnabled` is true while a gamepad is connected.** It stayed false in Local Run and exported games when you plugged one in (@chteau)
- **Our own interface for exported games, and an API for it.** A docked game menu, a hotbar, health, a player list and notices, in RbxNative's style or a Classic one. Scripts change it through `rbxnative.CoreGui`: title, colours, menu pages, buttons, settings that are remembered. Pick it for Local Run in the settings to try your scripts before exporting: see `docs/rbxnative-api.md` (@chteau)
- **Names over heads in exported games.** NPCs and other players have their name and health bar over them, the way each `Humanoid` asks for it: how far away, only when hurt, hidden behind walls or never. Only Local Run in the editor had them (@chteau)
- **Exported games have a real sky and real materials.** They had a flat gradient and plain colored surfaces. There's now a daytime sky with clouds, a sun and a moon, and all 39 materials that have a texture on Roblox have one here: brick, wood, grass, rock, metal and the rest, on parts and on terrain. I made them all with my own code, so they're free to ship with your game. Shadows are less blue too, close to what the real client shows (@chteau)
- **No more flat colors when Roblox's textures can't be had.** Open a place offline with nothing downloaded yet and you get my own materials and sky instead. Once you're back online, Roblox's take over in the place you have open (@chteau)
- **Ground isn't white offline anymore.** In places with the materials from before 2022, terrain lost its color when its textures had never been downloaded. It keeps it now, with my textures until the real ones are there (@chteau)
- **Our sky and materials are as bright as Roblox's.** The sky was too white, so shade looked flat and warm, and some materials came out up to five times too bright. I fitted their overall brightness and color to captures of the real client. The pictures are still all mine (@chteau)
- **Beams and particles have pictures in exported games.** An effect that uses one of Roblox's built-in particle pictures can't take it along, so every beam turned into a solid bright sheet. There are now glows, flames, smoke, sparks and stars of our own in their place (@chteau)
- **Sun rays look like Roblox's.** They were orange at every hour, in the editor and Local Run too. I measured them in the real client: pale blue by day, orange toward sunset, and the same way round in the morning. How far they reach and what blocks them match now as well (@chteau)
- **The sun has its soft glow, and shiny parts shine like on Roblox.** The halo around the sun was too small, and plastic and smooth plastic had the same highlights when they shouldn't. Both are measured in the real client, for the editor, Local Run and exported games. With an `Atmosphere` the sun is ten times brighter, also like Roblox. Graphics levels low enough to skip normal maps keep the old, cheaper highlights (@chteau)
- **Dusk and dawn follow Roblox's sky.** Ours started going dark at 17:00 and stayed too blue. It now holds until 17:30, turns orange and is dark by 18:20, and mornings have their own curve (@chteau)
- **`MaterialPattern` works.** Organic on a `MaterialVariant` now slides between shifted copies of the texture, the same way Roblox does it, so big floors don't show the same tile over and over. We ignored it and drew everything Regular. Terrain is drawn like that too, as on Roblox. Graphics levels low enough to skip normal maps still draw Regular (@chteau)
- **Terrain is drawn where Roblox draws it.** Ours sat 2 studs too low and 2 studs too narrow, while characters already walked on the right height, so feet floated over the ground and things half sunk in it on Roblox stood free here. The Terrain Editor's brush lands on the new surface too (@chteau)
- **Grass looks like Roblox's.** Broad blades in your ground's own color that shade each other and the ground, as tall, as dense and as far as in the real client. Ours was thin, sparse and bright green (@chteau)
- **Materials take their color like on Roblox.** The 2022 materials only tint where their picture says so: the mortar between bricks stays pale now. A place that never turned `Use2022MaterialsXml` on shows the materials from before 2022, as it does on Roblox (@chteau)
- **Terrain has its own sides and undersides.** Grass cliffs show earth, and places with the materials from before 2022 get the ground of that time, colored the way Roblox colors it. All 21 are measured in the real client (@chteau)
- **Clouds look like Roblox's.** `Cover`, `Density` and `Color` were all off. I filmed the real client at 76 settings and matched the shapes, how thick they get and how the sun lights them at every hour. The sun and the stars go behind them now (@chteau)
- **Everything see-through blends like it does on Roblox.** Parts, beams, trails, particles, decals, labels in the world, highlights, even the sun over the sky: they were mixed in another color space, so soft glows came out way too strong and milky. On average they're 1 to 2 steps of 255 from the real client now, where some were off by 100 (@chteau)
- **Glass and `ForceField` are Roblox's.** Glass tints what's behind it with its own color and only shines at an angle, and a force field is a faint shell with a bright rim. Both used to be a guess (@chteau)
- **`LightInfluence` works on beams, trails, `SurfaceGui` and `BillboardGui`**, so a sign goes dark at night, and `Brightness` on beams and trails does too. Neither did anything before (@chteau)
- **Accessories stay on after `Humanoid:ApplyDescription`.** Hats, vests and the rest ended up beside the body when a script changed a character's look while it was turned or moving (@chteau)
- **With Jump held, characters jump again one frame after they land**, like on Roblox. It was the same frame, so they could squeeze in one hop too many (@chteau)
- **Characters walk slopes and steps like Roblox's.** They look for the ground with the same spread of rays, so they climb steep slopes at the right speed, slide back off the ones over `MaxSlopeAngle` and step up without a jolt. I checked it frame by frame against recordings of the real thing (@chteau)
- **Balls roll as far as on Roblox after they land.** They kept too much speed when they hit the ground and went 8% too far on average. Over 16 drops it's now within 1% of Studio. Falling blocks bounce on the right frame too, and one that tumbles off a ramp lies still in the end instead of rocking in place for good. It stops about 10% short of Studio's on average (@chteau)
- **The first start downloads much less.** Sky, fonts and interface pictures come in packages from Roblox, and with an empty cache up to six downloads of the same package ran at once. It's one now, and the rest wait for it (@chteau)
- **A lift moved by a script carries you smoothly far from the middle of the map.** Physics only noticed it every 0.1 stud at 1,000 studs out, and every 2 studs at 24,000 (@chteau)
- **Exported games and Local Run do less work for the same picture.** The interface isn't drawn again when only something hidden changed, decals out of view are skipped, and parts that stream in are built once (@chteau)
- **Labels in the world aren't washed out anymore.** Anything half see-through on a `SurfaceGui` or a `BillboardGui` was faded twice, and `AlwaysOnTop` ones went through the tone curve when Roblox shows them as they are (@chteau)
- **Particles fade where they touch something** instead of being cut by it (@chteau)
- **Lamps light like Roblox's.** A `PointLight` is even almost all the way to its `Range` and then fades softly, spots and `SurfaceLight`s follow their angle and the size of the face they're on, and none of them leaves a shiny spot. Ours were up to three times too bright in the middle. That's for every place that isn't on Future (@chteau)
- **Metal isn't black anymore.** With `EnvironmentSpecularScale` at 0, Metal, Foil and DiamondPlate were three times too dark. `Reflectance` mixes the sky into the part's color like on Roblox, so a mirror in a dark room is dark (@chteau)
- **Colors light up like Roblox's.** Roblox squares a color before it lights it, we used the usual sRGB curve, so dark parts came out too dark and bright ones off by a few shades. Now both do the same, and the sun, sky and `Ambient` were measured again on the real client (@chteau)
- **Nights match Roblox's.** The moon and `EnvironmentDiffuseScale` were up to a fifth too bright (@chteau)
- **Color correction does what it does on Roblox.** Two `ColorCorrectionEffect`s at once add up, and so do two blooms or two sun rays. We only looked at the first one, so a game that sets the mood from a script beside its own effects looked pale. The order of saturation, contrast, brightness and tint was wrong too. All of it is measured in the real client (@chteau)
- **Shade gathers at the foot of walls.** The sky's light thins toward a wall, a little beside a low one and close to half beside a tower, so streets between buildings have the depth they have on Roblox (@chteau)
- **It's dark under terrain.** Caves, tunnels and overhangs were lit as if the ground above them wasn't there (@chteau)
- **New places from Home have the 2022 materials.** The setting was missing, so Roblox opened them with the old ones (@chteau)
- **Our own materials know both of Roblox's sets.** With and without `Use2022MaterialsXml`, ours are now as bright as Roblox's to a level or two out of 255, on parts and on terrain (@chteau)
- **No more repeating ground in exported games.** Our own asphalt, concrete, grass, ground, sand, snow, rock and a few more are drawn that way too, and the asphalt has a finer grain (@chteau)
- **The Asset Manager is a real browser now.** Home › Assets shows everything your place uses with pictures, in folders by kind, plus the ones worth a look: not yours, unused, missing, large. Pick one to see who made it, what uses it and if it can go in an exported app, play sounds right there, search with things like `t:sound by:me used:0`, drag assets into the view, the Explorer or a property, and swap an asset everywhere in one undo step. Your inventory, your groups' uploads and your places are in there too (@chteau)
- **Assets that never touch Roblox.** Making a game that only lives outside Roblox? Add your images, sounds, meshes, animations and models in the Asset Manager as local only. They sit in a folder beside your place, work in the editor and Local Run, and go in your exported app. Changed your mind? Upload one and the place uses the upload, or make one of your uploads local again. The check before you publish warns you about any that are still local (@chteau)
- **Exported games get their own character.** Players used to be boxes with swinging arms. They're still plain blocks, like classic Roblox, but now with a round head, a smile, knees and elbows that bend cleanly, and RbxNative's own animations: idle, walk, run, jump, fall, climb, swim, sit, tools, and the wave, point, cheer, laugh and dance emotes. It has its own sounds too: steps, jumping, landing, swimming and the rest. Nothing in it comes from Roblox. It's built like Roblox's own R6 and R15 (same part, joint and attachment names and sizes), so your scripts, clothes, tools, hats and animations work on it, and your own `StarterCharacter` still wins (@chteau)
- **Fire, Smoke and Sparkles look like Roblox's.** Ours were a lot thinner and dimmer. I filmed 15 of them in the real client, at different sizes, heats and colors, and matched the light, the width and the height of each (@chteau)
- **Narrow alleys are dark, like on Roblox.** Between two tall walls 16 studs apart it's nearly black at the bottom, and we showed it as bright as an open street. Matched to 36 walls and alleys filmed in the real client (@chteau)
- **Rooms are lit like on Roblox.** Walls were too dark near the ceiling and had visible steps every 4 studs. The light from the sky now comes down through the map the way it does there: dark right under a roof, lighter further down, and soft in the corners. Fitted to pictures of rooms and walls taken in Studio (@chteau)
- **Nights under Voxel lighting have Roblox's contrast.** Dark floors were too light and white things too grey at night in places with `Technology` Voxel (@chteau)
- **The night sky keeps its blue glow after sunset and before dawn**, at the hours Roblox has it (@chteau)
- **Grass has Roblox's brightness and green from above, from far away and with a low sun** (@chteau)
- **Maps stream in without hitches.** New parts and landed assets go in a bit per frame instead of all at once, and particles and see-through meshes you can't see cost nothing (@chteau)
- **Three bodies for exported games: R15, R15 that looks like R6, and R6.** Pick one in the export window or with `--body`, or leave it and the place's avatar type decides. The middle one moves like R15 and looks like the plain six blocks (@chteau)
- **NPCs made by a script work in exported games.** `CreateHumanoidModelFromDescription` failed there. You get our character in the colors of the description (@chteau)
- **The touch controls of exported games hide while the menu is open** (@chteau)
- **Local Run: `BodyColors` colors the character.** Changing one of its colors, or putting a new `BodyColors` in a character, did nothing. It paints the head, torso, arms and legs now, on R6 and R15 (@chteau)
- **Local Run: the server hears `Player.Chatted`.** It only fired on the client, so a chat command handled in a Script did nothing. It fires on both now, for messages sent with `SendAsync` and for `/e` too, like on Roblox (@chteau)
- **Local Run: touch controls on screen.** Pick a phone or a tablet in the device menu and you get a thumbstick where your finger lands in the lower left, a jump button, one finger to look around and two to zoom. They're in `TouchGui.TouchControlFrame` like on Roblox, so scripts that move or hide them work, and `GuiService.TouchControlsEnabled` is on by default (@chteau)
- **Local Run doesn't freeze when a script brings in a union.** The whole picture was built again for every union in a new shape. Now only that union is made, right when it comes in (@chteau)
- **A game that changes a lot of terrain doesn't freeze anymore.** Filling or loading a big map stopped the picture until every piece of ground was rebuilt. That happens in the background now, nearest first, and pieces that didn't change are kept (@chteau)
- **Places over 10 MB open from Roblox.** The download stopped at 10 MB and failed, so a bigger place couldn't be opened, and a mesh, picture or sound that big didn't load (@chteau)
- **Local Run: holding a key is one press on Linux with X11.** The game got the key let go and pressed again some thirty times a second, for as long as you held it: `InputBegan` and `InputEnded` kept firing, so a sprint, a charge or a toggle on a held key went wild (@chteau)
- **Local Run: you can drive a VehicleSeat.** W, A, S, D, the arrows and the left stick set `Throttle`, `Steer` and their Float versions, on your client and on the server, and they go back to 0 when you get out (@chteau)
- **Local Run: jump off an anchored seat and the server knows.** On a bench or a chair that's anchored, you stood up on your screen while the server kept you seated: `Occupant`, `Sit` and the `SeatWeld` stayed. It lets go like any other seat now (@chteau)
- **Local Run: unions collide like they do on Roblox.** Studio's current files keep a union's collision in a newer format Local Run didn't read, so it guessed one from the mesh. It now uses the saved pieces, and a union set to Box collides as its box. It also weighs, balances and spins as saved, and `CollisionFidelity` reads what you set in Studio instead of always Default (@chteau)
- **Local Run: MeshParts and unions are as heavy as they say.** `Mass` was right, but the physics used the weight of the shape they collide with: lighter or heavier, and balanced somewhere else. They fall over, spin, push and float by their real mass now (@chteau)
- **Big maps take a lot less memory.** Copies of a union share their mesh and collision, and the terrain is read once instead of three times. A map with 75,000 unions kept growing past 13 GB in Local Run (@chteau)
- **The automatic graphics level finds its place sooner.** When a scene got heavier while the level was going down, it went back up and the game stayed slow for a while. It keeps going down now (@chteau)
- **A script that moves a part welded inside an anchored model costs a lot less.** Each move went over every collider in the place (@chteau)
- **Upload a whole folder of sounds from the command line.** `rbxcloud upload-audio ids.json sounds/*.ogg` puts each file on Roblox and writes its asset id to `ids.json`, to you or to a group with `--group`. Stop it halfway or hit the monthly limit and the next run carries on from there. It never spends Robux, and with `--sign-in` it shows a code to approve on your phone and signs out when it's done. AI assistants get it too: the MCP server's new `upload_audio` tool takes sound files on your computer, for you or a group (@chteau)
- **Saving a big place takes a lot less memory.** After you'd deleted anything, a save made a second copy of the whole place first, just to number it again. It numbers things as it writes now: a 46 MB place peaked at 2.9 GB instead of 4.5 (@chteau)
- **Local Run: a crowd of ragdolls no longer brings a big place to a crawl.** Each time a character got up or a script moved an `Attachment` a joint hangs on, the physics of the whole place were built again, every wall and union included: a long freeze in a city, over and over. Only that character is now (@chteau)
- **`shared` always gives the latest value.** A script that read `shared.Something` got the value it had when that script loaded, for good, however often another script changed it since. `_G` was fine. Both read what's there now (@chteau)
- **Local Run: a script you destroy really stops.** Destroy a script, or anything it's in, and it kept going here: its connections still fired and its loops still ran, also the ones a module started for it, so after a few respawns the old characters' LocalScripts were all still at work. They stop now, like in Studio, whether the script is destroyed, parented to nil or cleared with the rest. What a module set up for itself stays, and a script that destroys itself still gets to finish what it was doing. Put one back in the game and it starts over (@chteau)
- **Local Run: `Humanoid:Move` counts at the same moment as in Roblox.** A script that moves the player's character from `PreSimulation` or `Stepped` walked it here and did nothing once published: Roblox has already read where everybody is going by then, and the default controls ask again before the next frame. It does nothing here too now, so you notice it while testing. `RenderStepped`, `BindToRenderStep` and `PreAnimation` work in both (@chteau)
- **Local Run: a car let go or taken by a player doesn't jump.** A script that let a car's parts go (or welded one on) and moved the car in the same frame left them where they were, as far as the car had just gone, and the welds kept them there. A weld now takes a part you let go back to its place on the car, however far the two were moved apart while anchored, like in Studio. And when the server shifted a player on their seat while a script on their side held the character still, the car slid under them instead, by a stud or more, for everybody (@chteau)
- **No more "instance has been destroyed" where Roblox says nothing.** A script that still holds something can go on reading and writing it after it's gone: a character's `Motor6D` right after a respawn, a tool's grip once it's put away, a car part the server removed. It already could most of the time, but now and then the write threw, depending on when Lua cleaned up its memory. Parenting something new under a destroyed instance works too, and a part that streams back in gets the server's name again (@chteau)
- **Reading terrain from a script is close to three times faster.** `ReadVoxels` looked up the material of every single cell again, and a big region has millions of them. Each material is looked up once now: a 512 x 1024 x 512 stud read in a big place went from 4.2 to 1.5 seconds. `ReadVoxelChannels` gets the same (@chteau)
- **Uniting many parts is a lot faster.** `UnionAsync`, `GeometryService` and the Union button cut every part against everything joined so far, even parts that never touch. Only the ones that meet are cut against each other now, so a long fence or the lines painted on a road take a fraction of the time, and come out with fewer triangles. The `CollisionFidelity` and `RenderFidelity` you pass to `UnionAsync` count in the command bar too: they were ignored there, and a box you asked for in Local Run still had its full collision worked out first (@chteau)
- **Local Run: `NoCollisionConstraint` works.** The two parts it names bumped into each other as if it wasn't there. They pass through each other now, characters too, and collide again once it's switched off or gone. `Touched` and `TouchEnded` still fire as one goes through the other, like in Studio (@chteau)
- **Local Run: a limb let go keeps its pose when the body moves in the same frame.** Set a character's `CFrame` and switch a `Motor6D` off together, as a ragdoll script does, and with an animation loaded the arm or leg jumped back to its rest pose first. It now falls from where you saw it, like in Studio (@chteau)
- **Local Run: `PivotTo` lands where you ask, whatever pose the model is in.** With an arm or a leg posed by an animation or a script, the model could end up a few studs off, and lost its pose for a moment. And a character moved in the same go as its `SeatWeld` was destroyed took the seat along (@chteau)
- **Opening a big place stutters less, and so does starting Local Run in one.** The first time a place's screens were drawn, the view could hang for most of a second, because every system font was opened again and the whole sheet of letters went to the graphics card for each new one. Starting Local Run in a big place that streams was worse: the picture froze for 5 seconds or more just as your character came in. That's down to about half a second (@chteau)
- **Play opens the real Roblox client when it can.** Signed in, online and with Roblox installed (Sober or Roséline on Linux), Play starts your game in there, and Local Run takes over when one of those is missing or the network drops before the game opened. The button's tooltip says which one you get and why. "Play in Local Run" in the menu next to ▶ is there whenever you want it, Play Here, Run and Server & Clients stay in Local Run, and assistants do too. If you'd rather always have one of them, pick it in Settings › Files & recovery › Play client (@chteau)
- **A font Roblox can't find looks the same as in Studio.** Text whose `FontFace` names a family that doesn't exist was drawn in whatever sans-serif the computer had. It's now Source Sans Pro, in the weight and style you asked for, so a typo in the name shows up here too and not only once you publish (@chteau)
- **Unions show up in a `ViewportFrame`.** Preview a model made of unions in one and the frame stayed empty: a union saved by current Studio was taken for an empty one there, and one that wasn't came out as a plain box. They draw as their real shape now, in the editor and in Local Run, with their colors, material and transparency, and one you use in several frames and in the world is only worked out once (@chteau)
- **Local Run: unions and decals fade with `LocalTransparencyModifier`.** Only plain parts and meshes did, so a script that makes a wall or a tree see-through when it hides the player did nothing on a union, and a decal stayed on a faded part (@chteau)
- **Sober takes clicks and keys again on dwm.** Older versions of dwm (before 6.4) took the keyboard back from the embedded game each time it got it, so the game thought it was in the background and ignored everything. dwm also leaves the game's window marked as hidden once it's in the editor (seen on 6.8), so Sober got your clicks and keys and dropped them. Both are handled now, for any window manager that does the same (@chteau)
- **Test in real Roblox, in its own window if you like.** The Play client setting said "Legacy: Sober / Roséline" on every system, so nobody on Windows or macOS could tell it's the real Roblox client. It's called Real Roblox now. A new switch under it, Keep Roblox in its own window, opens the game next to the editor on Linux and Windows instead of inside the 3D view, and keeps it from going full screen on macOS. Both are in Settings › Files & recovery › Play (@chteau)
- **Local Run: scripts can turn the default camera.** A script that sets the camera's `CFrame` while the player has the normal camera was ignored, so a chase camera never swung round behind the car, and after a cutscene the view jumped back to where it was before. The camera goes on from where the script left it now, at the same distance (@chteau)
- **Local Run: welds pull their parts together.** A script that made a `Weld`, `Motor6D`, `Motor` or `Snap`, or changed its `C0` or `C1`, left both parts where they were. They now snap together like in Studio, with everything attached coming along, and the anchored side stays put. That also covers a server moving a seated player by the `SeatWeld` (@chteau)
- **Local Run: poses a script adds to an animation show.** A `Transform` written in `PreSimulation`, over a playing walk or idle, was wiped just before the picture was drawn, so nods, waves and aiming arms never showed. They do now, and one written in `RenderStepped` still gives way to the animation like in Studio (@chteau)
- **`AnimationConstraint` follows its strength and damping.** `AngularStrength`, `LinearStrength` and both dampings did nothing in Local Run, so a loose joint was as stiff as a tight one. They now pull like Studio's, at every strength I measured there (@chteau)
- **Letting go of a prompt with your own look doesn't error any more.** With `Style` set to Custom, releasing the key (or `InputHoldEnd`) threw an error in Local Run, and stopped the script that called it (@chteau)
- **Beams, trails, highlights and handles start out like Studio's.** One a script makes without setting everything looked wrong: a beam repeated its texture twice and took light it shouldn't, beams and trails were solid instead of half see-through, a `Highlight` was solid white instead of see-through red, and selection boxes and handle adornments had the wrong color, thickness or size (@chteau)
- **Local Run: a place with a huge `Terrain` runs.** Starting one built the ground's collisions for the whole map first, twice, and then went over every voxel several times a step to know if there was water. On a map about 8,000 studs across, 5 seconds of play took over 10 minutes. It takes about 12 seconds now: the ground is built where something gets near it or a ray goes by, and everything still lands and hits in the same spots. Opening such a place in the editor reads its voxels about four times faster too (@chteau)
- **Offline mode holds from the very first moment.** The update check started before the setting was read, so a launch with Offline mode on could still ask GitHub once. And `--help` just prints the help: it no longer starts the update check or downloads anything first (@chteau)
- **Local Run: a weld a script swings every frame no longer flies off to nowhere.** Writing a `Weld`'s or `Motor6D`'s `C0` each frame, as a leaning bike or a turning wheel does, doubled a tiny rounding error every time. Within half a second the parts, and whoever sat on them, had no position at all (`NaN`) (@chteau)
- **Local Run: what you ride no longer weighs double.** With a player in the seat, a vehicle off the ground fell twice as fast as it should, so a `VectorForce` that held it up when empty did nothing once somebody sat down. It now falls like any part (@chteau)
- **`CameraMinZoomDistance` and `CameraMaxZoomDistance` hold each other.** A script could set the minimum over the maximum, and the zoom worked here but not in Roblox, where the write gets cut to the other limit. So a view switch that raised the minimum first looked fine in Local Run and left players stuck in first person online. Both now stop where Studio stops them (@chteau)
- **Local Run: `ApplyDescription` gives a character its new head.** A character with a plain block head kept it when a script applied a look with another one, so its face never moved. An R15 character now gets the body part itself, as in Studio: a new `Head` with its `FaceControls`, in the same place and jointed to the body, and the same goes for a torso, an arm or a leg from another package. Applying the same look again leaves the parts alone (@chteau)
- **Studio no longer complains about pictures, meshes and sounds in a place saved here.** Properties like `TextureID` and `TextureContent` are one property under two names. Both went in the file, and Studio's Output filled with orange "Content property redundancy" lines each time it opened. Only the one Studio saves is written now (@chteau)
- **A `hull` shape has all its sides.** On a hull with a nearly flat side, one triangle could go missing when two of them only touched at a corner. The union looked fine here, but Studio shows nothing at all for one with a hole in it (@chteau)

## v0.5.0

- **A 3D Modeling tab, in beta.** Made for people who never opened Blender. Start from one of ten models (a dragon, a treasure chest, a cottage...) or from a box, add shapes by name, drag them where you want, and turn or resize them with handles. Click a face to push it out, drag the points of a pipe, a rock or a wing to reshape it, and switch Symmetry on to do both sides at once. Soft shadows, rounded edges, any color and ten materials are a click each, and you can lay a drawing over the view to build from. Already built something out of parts? Select them and Open selected makes them one model. Everything you do is a step in a list, and any step can be changed or taken out later. The model is an ordinary union in your place, so Ctrl+Z works, Studio draws it the same and nothing gets uploaded. Turn it on in Settings, Beta Features. The tab takes the whole window: your panels step aside and are back when you leave, and the ribbon still brings one up beside it (@chteau)
- **Give a 3D model bones, and animate it.** The 3D Modeling tab has a Bone tool: pick the shapes that move together, name the bone, and drag its joint where it should turn. Symmetry does the other side's leg at the same time. Animate then opens the model in the Animation Editor. It is saved as an ordinary Model with a union and a `Motor6D` for each bone, so Studio's own editor and an `Animator` move it too, with nothing uploaded (@chteau)
- **A tab for making effects, as a beta: the VFX Editor.** Turn it on in Settings › Beta features. It opens on a gallery of 17 ready effects with pictures, from a muzzle flash to a sun that swallows the sky, and any of them can be taken apart: particles, shapes, lightning, trails, lights, sounds, camera shots and moods on a timeline. Settings are in plain words, colours have a picker, and any value can change over time step by step. The preview is the very script your game will run, and Save to place writes ordinary instances and one ModuleScript into `ReplicatedStorage`, so the game needs nothing from here. Assistants get the same thing through the new `edit_effect` tool, which hands back pictures, with the beta on or off. Plain trails and beams a script makes mid-game draw now too, and a burst no longer vanishes when a mesh finishes loading. The tab has the whole window to itself, and the preview fills it whatever its shape (@chteau)
- **Local Run: the heaviest test place draws about four times faster.** On it the view went from 12 to 55 frames drawn a second and from 8 to 22 shown, the game from 10 to 23 steps a second, and RSS from 3.67 to 3.54 GB. Small places stay pinned at the display's rate (75 Hz here). What changed: a part the game only moved is handed to the view's copies as its new CFrame and velocities instead of the whole instance, so no copy has to clone its property map. The edit-mode joint solver doesn't run on game batches any more, since the game poses its own rigs: it was 91% of the render thread there. A plain part that only moved skips the mesh, rig and asset replanning, and its decals are projected from one reading instead of one per decal. A BillboardGui or SurfaceGui riding a moving part only gets a new anchor instead of a full GUI rebuild, and a rebuild keeps every canvas layout and bake that would come out the same. Text measuring and shaping caches key on a hash instead of building strings, glyph advances are cached, and the resident asset tables only sweep for stale EditableImages when one actually changed. Same physics and behaviour, the conformance goldens pass unchanged (@chteau)
- **Local Run: a crowd of characters draws about twice as fast.** An arm or a leg that only moved was worked out from scratch every step, skin, decals and all, where a plain block was just put somewhere else. It's just put somewhere else now too, and what a frame moved goes to the graphics card in one trip instead of one per kind of part (@chteau)
- **Editing a big place no longer lags.** Every edit from a script, the Properties panel, undo, paste or a plugin built the Explorer's list again for the whole place, and the list of parts a drag can snap to. An edit costs what it changed now: moving one part among 107,000 is over in a few milliseconds instead of about 170 (@chteau)
- **Quality levels 1 to 3 cost far less on a weak graphics card.** They draw the same picture with much simpler shaders, without the relief in materials, and level 2 draws the 3D view at three quarters size (@chteau)
- **Ragdolls land like Studio's.** The whole body bounces back up as high as it does there. It used to stay stuck to the floor, and a hard throw stopped up to 20% short (@chteau)
- **Particles look like Studio's: shapes, streaks, flipbooks and light.** The 3D view drew every `ParticleEmitter` as plain dots out of a box. It now follows `Shape` and its settings, `Orientation`, `Squash`, the whole `Flipbook` family, `Brightness`, `LightInfluence`, `LockedToPart`, `VelocityInheritance` and `WindAffectsDrag`, each checked against Studio (@chteau)
- **Dawn, dusk and night are lit like Studio's.** The sun now goes by the clock the way Studio's does: full from 6:30 to 17:30, yellow through dawn, gone within a quarter of an hour at dusk, with a dim moon later on. Moonlight was about three times too bright in a place with no environment light, and the side of a part turned from the sun got a bit of light that Studio doesn't give it. With `EnvironmentDiffuseScale` over a half, nights stay brighter, as they do in Studio (@chteau)
- **The top of the editor is laid out like Studio's new UI.** It was busy: document tabs between the menus and the ribbon, Play and Stop as big tiles in their own Test tab, and the device and network simulators in there too. Now there's one thin bar under the menus, the way current Studio has it: a mode dropdown (Play, Play Here, Run, Server & Clients) with ▶, ⏸ (its little menu steps a paused game a frame) and a red ■ on the left, then the client/server switch; the ribbon's tab names in the middle, with a "+" that makes a new toolbar; and on the right "Restart to update" (only once an update is installed), whoever's here, Collaborate, Share (Game Settings › Permissions), the layout switcher and your account. The document tabs sit under the ribbon now, and the 3D view has its own strip on top with the device picker, the controller emulator, the network simulator and graphics quality (Auto or Q1 to Q21). The Test tab keeps Replay, Invite, Players, Data and Offline. F5, F7, F8 and Shift+F5 work as before, and a ribbon moved to a side or floating keeps its own tabs while the play bar stays put.
- **Assistants can model in 3D: `edit_model`.** The new MCP tool takes the same list of steps, answers six pictures of the model with its size and triangle count, and saves it in the place when asked. It works with the tab closed too, and there's a guide with recipes that work as written (@chteau)
- **Assistants can animate: `edit_animation`.** They write a few poses, and the new MCP tool does the rest: smooth curves in between, legs that bend so planted feet stay planted, the second half of a walk mirrored from the first, tails and ears that drag behind. It answers pictures of the moments that matter and says what pictures don't show, like feet that slide or a loop that jumps. It works on R15, R6 and any model with bones, and what it saves opens in the Animation Editor to adjust by hand. There's a guide with a walk, a punch and an idle that work as written (@chteau)
- **Assistants can watch an effect before it goes in your place: `render_effect`.** A screenshot shows one moment, and an explosion is all timing. The new MCP tool runs a script in a scratch copy of your place and hands back one sheet of pictures at the seconds asked for. Your place isn't touched and its own scripts don't run (@chteau)
- **A cube on a very grippy floor slides flat** instead of tipping over at high speed (@chteau)
- **Text is as wide as in Studio.** Letters are spaced the way the current Studio does it, in every font, so a line wraps and an `AutomaticSize` box ends in the same place. Montserrat Medium and other in-between weights draw in their own file, and `GetTextSize` measures with the real font (@chteau)
- **Neon glows like the current Studio.** The halo takes the same share of the view at any window size, with the brightness Studio has now (@chteau)
- **The night sky goes dark with `EnvironmentDiffuseScale`**, down to black at 0, as in Studio (@chteau)
- **Animations a script registers play during a run.** `KeyframeSequenceProvider:RegisterKeyframeSequence` and `AnimationClipProvider:RegisterAnimationClip` give an id the `Animator` can load (@chteau)
- **A `HumanoidDescription` has its children.** Setting a body part, a colour or an accessory makes the `BodyPartDescription` or `AccessoryDescription` Studio makes, and changing one of those changes the description (@chteau)
- **Play an animation without publishing it first.** `edit_animation` can add a copy and a small player module to `ReplicatedStorage`, for a LocalScript to use on creatures and props (@chteau)
- **The fox can be animated.** It stands straight, and has 22 bones, with ankles, ears and a jaw that opens on a tongue (@chteau)
- **Modules that `export` aren't underlined for nothing.** With Luau Exports and Cyclic Requires on, Script Analysis called every exported value unused, and two exporting modules that require each other an error, though both run fine. A cycle with a module that doesn't export is still one (@chteau)
- **Scripts with busy loops run about a third faster.** The check behind "Script timeout" ran in full on every turn of every loop. It still catches a runaway script, it just doesn't slow the others down any more (@chteau)
- **Big places open faster.** Reading a `.rbxl` of a hundred thousand instances takes about 40% less work (@chteau)
- **Unions with very thin pieces don't crash the editor any more.** Working out what players bump into could give a sliver a broken shape, and saving it took the whole editor down (@chteau)
- **A union made again after it was deleted isn't a grey box any more.** Delete a union, let the view load something new, then undo or make the same one again: it stood there as a plain box until the place was reopened (@chteau)
- **A selection outline doesn't flicker over the part it's on.** On some curved shapes the outline showed through in patches (@chteau)
- **Unions keep the shading they were saved with.** A smooth union from Studio had its round sides worked out again here, and came out a little different (@chteau)
- **New effects to start from.** Supernova, Eclipse and Smear run are whole cutscenes with their own camera. Black hole, meteor, lightning strike, dragon breath, slash combo, magic circle, healing aura and teleport go straight in a game (@chteau)
- **More an effect can be made of.** Rings, runes and sword cuts out of blocks laid along a circle, bolts that jump about, copies that tumble or share out a palette, reflections in a glossy floor, and a blocky figure that runs with smears like in a cartoon (@chteau)
- **Assistants can look at a model from every side: `render_sheet`.** One model alone, in neutral light, from six sides on one sheet, with its size in studs (@chteau)
- **Guides for assistants: characters that react, and newer UI.** A new one covers ragdolls that try to stay up, hits that land on the right limb, IK, springs and crowds that get out of each other's way. The UI ones now know soft shadows, blur, radial gradients, drag detectors, style sheets and what makes a HUD readable (@chteau)
- **New guides for assistants: effects, cinematics, animation from a clip, and meshes made in the editor.** They cover how an effect is layered and timed, how a big scene builds up and bursts, how to match a reference clip pose by pose, and how to make clean shapes with `EditableMesh`. The 3D modeling guide got a blockout and shading part, and matching a picture has its own guide now (@chteau)
- **Moving parts cost far less to draw.** Parts, decals and name tags that only moved are put where they are now instead of being worked out again, and name tags that are switched off cost nothing. A fight between hundreds of characters takes about 60% less processor time to draw, for the same picture (@chteau)
- **A step of Local Run costs about a quarter less in a crowd.** Property reads, joints and recording for Replay all look things up faster (@chteau)
- **The side panels are redrawn less than half as often during Play** (@chteau)
- **Automatic quality remembers its level.** It opened at the top every time and worked its way down. It opens where it left off now, starts low on integrated graphics the first time, and gets out of a slideshow in seconds (@chteau)
- **A part in a `ViewportFrame` no longer stands in the world as well.** One on a `SurfaceGui` in `Workspace` was drawn twice, and a frame showing meshes alone was empty in the UI editor (@chteau)
- **The camera answers sooner on a slow graphics card.** The view showed the frame before the one just drawn (@chteau)
- **Opening a place reads its file once at a time beside the view**, instead of twice in a row before the window appears (@chteau)
- **A lot more of the API answers from the command bar like Studio's.** `Humanoid:MoveTo`, `Sound:Play`, `Animator:LoadAnimation`, `ContextActionService`, `UserInputService`, `GuiService`, `VRService` and friends did nothing in Edit and said so once in the Output. They now do what Studio's edit mode does, or give the error it gives: "You must publish this place to the web to access DataStore." and the like. Checked against real Studio, call by call (@chteau)
- **Replay no longer stops as soon as a character with an avatar spawns.** The recording kept a saved copy of the avatar while the run used the original, and the two differ slightly. Both use the saved copy now (@chteau)
- **Recording a run costs less in a crowd.** Every Play is recorded for Replay, and listing what changed took a good part of each step. Most of that happens beside the game now. Recordings you saved still replay (@chteau)
- **Posing a crowd's characters costs about half.** Joints are worked out once per frame, with nothing built from scratch for every character (@chteau)
- **40 more command bar calls answer as Studio does**, among them haptic waveforms, registered animations, class icons and the errors for what needs a server or a script (@chteau)
- **The command bar stops warning about calls that do nothing in Studio either.** `Tool:Activate`, `TextBox:CaptureFocus`, `Humanoid:ChangeState` and others said they weren't implemented. `ScriptEditorService:GetEditorSource` and `UpdateSourceAsync` and `Motor:SetDesiredAngle` work there now (@chteau)
- **`ReflectionService` works**, in Edit and in Local Run: classes, properties, methods with their parameters, and events (@chteau)
- **`EncodingService` hashes and compresses.** `ComputeStringHash`, `ComputeBufferHash`, `CompressBuffer`, `DecompressBuffer` and `GetDecompressedBufferSize`, with the same digests as Roblox (@chteau)
- **`LogService:Info`, `Warn`, `Error`, `Output`, `Log` and `GetLogger` work from the command bar**, and so does `LogService.MessageOut`, which never fired there (@chteau)
- **`debug.traceback()` only names your scripts.** It listed our own internal files too (@chteau)
- **`RemoteEvent:FireClient` and `RemoteFunction:InvokeClient` say so when they aren't given a player.** They went through and nothing came of it (@chteau)
- **A thousand small script answers checked one by one against Roblox Studio.** Values, types, defaults and error texts, in the command bar and in Local Run: a quarter of them were off, and they're all fixed but seven that are written down with their reason. The list is a test now, so they stay right (@chteau)
- **`TweenService`, `Debris`, `PhysicsService`, `PathfindingService` and friends work in Edit.** From the command bar they did nothing and said so once in the Output; for plugins a tween jumped straight to its end. They're the same ones Local Run uses now, and so are `Model:MoveTo`, `SetPrimaryPartCFrame`, `GetConnectedParts`, a `Humanoid`'s states, curves, keyframes, style rules, `Camera:WorldToViewportPoint` and about 250 methods in all (@chteau)
- **Raycasts and overlap queries in Edit hit the real shape.** `workspace:Raycast` and the others took every part for a box from the command bar, balls, wedges and meshes too (@chteau)
- **Setting `Font` from a script changes the font.** The label kept its old `FontFace`, which is what gets drawn. Writing either sets both now, and `Sound.Pitch` is `PlaybackSpeed` again (@chteau)
- **`game.RunService` works in Local Run in any place.** A service nothing had asked for yet wasn't there under its name, only through `GetService` (@chteau)
- **`Instance:QueryDescendants` works**, with classes, tags, names, properties and attributes (@chteau)
- **`EncodingService:Base64Encode` and `Base64Decode` work**, in Edit and in Local Run (@chteau)
- **Script errors read like Roblox's.** "Argument 1 missing or nil", "Unable to cast string to Vector3", the script line where Studio puts one and not where it doesn't, instead of our internals' wording (@chteau)
- **`workspace.Parent == game` is true.** Reading a service's `Parent` made a new `game` each time, equal to no other, so comparing it, using it as a table key or finding it with `table.find` all failed. There's one `game` now (@chteau)
- **`IsDescendantOf(game)` says whether an instance is really in the place.** It was true for anything with a parent, even a part in a model that was never put in the place or was taken out of it, and false for services like `workspace`. `FindFirstAncestorOfClass("DataModel")`, `FindFirstAncestorWhichIsA` and `FindFirstAncestor` find `game` too (@chteau)
- **`version()` gives the RbxNative release.** It gave the number of an internal crate, always 0.1.0, and so did the `version` that plugins and kits read, so none of them could tell what they were running in (@chteau)
- **Prompt cards and grouped billboards show in Play.** The cards of `ProximityPrompt`s live in `CoreGui`, which the view never got, and a `BillboardGui` kept in a `ScreenGui` was only drawn if it was there when the place opened (@chteau)
- **Name tags stay on characters whose body is a mesh.** A `BillboardGui`, a `SurfaceGui` or an adornment on a `MeshPart` (any R15 head) was gone as soon as it changed after the mesh had loaded, so labels a game turns on up close never showed (@chteau)
- **`TextChatService:DisplayBubble` shows a bubble.** It only told scripts about it. The bubble follows the place's `BubbleChatConfiguration` and what `OnBubbleAdded` answers (@chteau)
- **Spot lights light the street.** Outside Future lighting a `SpotLight` aimed at the ground was up to four times too dim. Its pool of light now grows and fades with the distance like Studio's, measured lamp by lamp (@chteau)
- **Unions whose pieces only touch show up in Studio.** Where two pieces of a union met at a single point, or the saved mesh listed a point nothing used, Studio drew a small purple box instead of the union. Each piece gets its own points now and the unused ones are left out (@chteau)
- **`Drag` on a `ParticleEmitter` works the right way round.** A higher `Drag` slowed particles less, so a burst meant to stop short flew on. It halves the speed `Drag` times a second now, like Studio (@chteau)
- **Effects don't restart when a texture lands.** One new particle image coming in started every effect in the place over, and a burst asked for before its image had loaded never showed. New emitters also start empty instead of already in full flow (@chteau)
- **`ParticleEmitter:Emit` and `Clear` work from the Command Bar in Edit.** They failed with "is not a valid member" unless a game was running. The burst shows in the viewport, like in Studio (@chteau)
- **Reading and writing properties is faster everywhere.** An instance keeps its properties in one flat list instead of a tree, so scripts, physics, animations and the viewport all spend less time looking them up, and a clone is one copy (@chteau)
- **Automatic quality doesn't freeze the view when it turns anti-aliasing on or off.** That switch compiled every shader again on the spot, over 3 s on a Mac the first time. They're compiled in the background as the place opens now (@chteau)
- **`RBX_STUDIO_STATS=1` says why a step was slow.** The line for a late Local Run step now lists where the time went: scripts, physics, replication and so on, for the server and the client (@chteau)
- **A character or an asset coming into a running game costs that character, not the place**: a mesh, a texture, a garment or a decal that lands is now drawn on the parts that use it and nothing else is touched. Before, each batch of them worked out and uploaded every mesh in the place again, which froze the view for a quarter of a second at a time in a busy city. Classic clothes on R6 limbs also follow the limb between two of those. (@chteau)
- **Local Run: characters coming and going don't freeze the place.** A part that arrived after the joint naming it (a character streaming in), or an attachment taken away once its constraint was gone, had the physics of the whole place built again, half a second or more in a big one. Only what they join is built now (@chteau)
- **`Vector3.Magnitude` and `.Unit` are much faster in scripts.** Every read called a function written in Luau, where the axes are read by the VM itself. They're native now, so a script that measures distances between a lot of things runs about twice as fast (@chteau)
- **Local Run: a busy streaming place doesn't hitch when things spawn.** With `StreamingEnabled`, any part or model that came or went had the server look through the whole of Workspace again to decide what to send, 40 ms or more in a big city, several times a second. Only what changed is looked at now. Raycasts and overlap queries got the same treatment: a moved part is filed again by itself (@chteau)
- **The sky showing up doesn't freeze the view.** The shaders for the sky, the sun and the moon were only compiled once their images had landed, which cost close to 0.2 s in the middle of a run. They're compiled as the view opens now (@chteau)
- **Textures landing don't freeze the view.** The smaller versions of a texture, and a material's colours, were worked out on the thread that draws, in one go for everything that had just landed. The threads that load them do it now, and a frame uploads fewer of them when they're big (@chteau)
- **`RBX_STUDIO_STATS=1` prints late frames too.** Any viewport frame or Local Run step over 33 ms gets its own line on stderr, with when it happened (@chteau)
- **Local Run: a script loading an asset only stops that script.** `CreateMeshPartAsync`, `CreateEditableMeshAsync` and `CreateEditableImageAsync`, `require` of an asset id, an animation's keyframes and `VideoPlayer:LoadAsync` downloaded and read their file in the middle of the game's own step, up to 10 seconds for a video, and `InsertService:LoadAsset` read its model there. All of it happens on the side now: the game goes on, the script picks up its asset when it's in (@chteau)
- **Local Run: a detailed mesh coming into the game doesn't hold it up.** Working out what a mesh or a union collides as takes up to a tenth of a second for a detailed one, and the game stood still for it every time a script cloned one in, copies of the same mesh included. That's done on the side now, from the moment you press Play, for everything a place keeps in `ReplicatedStorage`, `ServerStorage` and the like, and for a character along with its avatar. The same mesh is only worked out once (@chteau)
- **Local Run: scripts, raycasts and big interfaces cost less.** The script timeout read the clock on every turn of every loop, a raycast that ignores a whole crowd listed everybody in it first, and your screen's interface was laid out again 60 times a second even when nothing in it had moved. A busy city's step takes about a third less time (@chteau)
- **Local Run: dressing characters no longer freezes a big place.** An R15 accessory hangs on a `RigidConstraint`, and every write to one built the physics of the whole place again: a crowd of dressed NPCs spawning in a city stopped the game for up to a second and a half at a time. Only the character it holds is built again now (@chteau)
- **Local Run: a folder a script puts away really goes, and comes back whole.** Setting `Parent = nil` on a folder or model full of parts took it out of the game but left its parts drawn in the viewport, so a map that swaps a building's far version for its near one showed both at once. And when the script parented it back later, it came back empty in the viewport and the Explorer. Both work now (@chteau)
- **Local Run: a joint no animation moves goes back to rest, like Studio.** While any animation plays on a character, every joint it doesn't touch (a tool's or an accessory's `Motor6D` included) is put back to its rest pose each frame, and your own character's are even with nothing playing. Ours kept whatever a script last wrote to `Transform`, so a pose set once stuck here and vanished in Studio. A rig inside the character with its own `Humanoid` or `AnimationController` is left alone (@chteau)
- **Local Run: `StarterPlayer.LoadCharacterAppearance` works.** Turned off, players still spawned in their avatar. They spawn as Studio's plain grey body now, and `CharacterAppearanceLoaded` doesn't fire (@chteau)
- **Places saved by today's Studio keep their asset ids for scripts.** Studio now writes a mesh, image or sound link only under its new `Content` name, so once such a place was opened here a script read `MeshId`, `TextureID`, `Image` and `SoundId` as empty, and none of its sounds loaded. Both names are filled in when the file is read now (@chteau)
- **A `MaterialVariant`'s physical properties count.** A part using a variant with its own density or friction weighed and slid like the plain material. It now takes the variant's, in Edit and in Local Run, also when the variant overrides the material for the whole place (@chteau)
- **`BindToRenderStep` goes by priority in Edit.** Functions bound from the command bar or `execute_luau` ran in the order you bound them, and after `RenderStepped`. They run lowest priority first and before it, like Studio's (@chteau)
- **Local Run can't freeze waiting on its own physics.** Once in a long while a physics step waited for a background task that no thread had been woken up for, and the game hung for good. A step that takes long now makes sure one is awake (@chteau)
- **A ragdoll lies on the floor instead of sinking into it.** Put a character in the `Physics`, `Ragdoll` or `FallingDown` state and Studio lets its arms and legs collide until it gets back up. Ours only did that on death, so a knocked out NPC sat upright with its legs through the floor (@chteau)
- **A block that lands while it slides stays flat.** Landing at speed tipped a flat block over and made it hop, and a fast one on a grippy floor leapt right off it. It lands flat now and loses the speed Studio takes from it, so a crate dropped on a ramp slides down it like in Studio (@chteau)
- **Hats sit, weigh and collide like Studio's.** A second hat was hung on the first one instead of the head, every hat added its weight to the character, and worn hats bumped into things. They all go on the body now, weigh nothing and don't collide while they're worn, and a hat a script just parents to a character is put on, as `AddAccessory` does. Taken off, it's a normal part again. They're sized to the head or body part they go on as well, so a hat fits a big or small head. R15 characters hold them with a `RigidConstraint` and have a `MeshPart` for a handle, R6 ones a `Weld`. A hat is on by the time `hat.Parent = character` returns, and off as soon as it leaves (@chteau)
- **A `SurfaceLight` lights the face it's on.** Under Future the face stayed black while everything in front of it lit up. It glows with the light's own colour and `Brightness` now, whatever its `Range` and `Angle` (@chteau)
- **`Lighting:GetMoonDirection()` works.** It returned nil in Edit and in Local Run (@chteau)
- **Local Run: loading an avatar no longer freezes the game.** A look is a handful of downloads, and they ran in the middle of the game's own step, so a place that spawns a crowd of NPCs stood still until the last one was in. They load on the side now, four at a time: only the script that asked waits, and scripts after the same look share it. An avatar's pieces are fetched side by side too, and one that Roblox won't hand over is asked for once per run instead of for every NPC wearing it (@chteau)
- **Local Run: a crowd of dressed NPCs doesn't stutter the view any more.** Every asset that landed and every outfit that changed fitted the clothes of everyone on the map again and painted every made-up face again, so a street of 45 NPCs froze the view for 0.3 s every couple of seconds. A character nothing changed for keeps the fit and the face it has now, which takes about 30 ms on the same street. The poses of a frame also go to the graphics card in one go, macOS used to stall on the hundreds of small copies (@chteau)
- **Layered clothing that loads while a character moves sits right.** The clothes were fitted to the pose the body was in when they landed and then bent by that pose once more, so a jacket that came in mid-stride stayed twisted. They're fitted to the body at rest now, and only the animation bends them (@chteau)
- **R15 characters are joined like Studio's.** In a place with the Avatar Joint Upgrade on (new ones have it), Studio joins characters with `AnimationConstraint`s plus a `BallSocketConstraint` per limb, and Local Run still used `Motor6D`s, so a ragdoll script behaved differently. Players, NPCs and `BuildRigFromAttachments` follow the place's setting now: a joint you turn off lets that limb go, one you turn back on takes it back, and a character that dies with `BreakJointsOnDeath` off goes limp on its sockets. Joint friction follows each limb's mass and the default head weighs what Studio's does (@chteau)
- **`CreateHumanoidModelFromDescription` makes an R6 character when you ask for one.** The rig type was ignored and you always got an R15 (@chteau)
- **Parts have their mass in Edit.** `Mass`, `GetMass()` and `AssemblyMass` read 0 from the Command Bar, a plugin or `execute_luau`, and `CurrentPhysicalProperties` nil. They give what they give in Play now, like Studio (@chteau)
- **`RunService` frame events fire in Edit from the command bar and `execute_luau`.** `RenderStepped`, `PreRender`, `Heartbeat`, `Stepped` and the rest, and `BindToRenderStep`, never fired there, so a `Wait()` on one hung. They now run about 60 times a second while something listens, like Studio (@chteau)
- **`Players` builds avatars from a user id in Edit, and `LoadAsset` refuses there what Play refuses.** `Players:CreateHumanoidModelFromUserId`, `GetHumanoidDescriptionFromUserId` and their `Async` twins gave nothing from the Command Bar, a plugin or `execute_luau`; they look the avatar up and build it like Local Run does. `InsertService:LoadAsset` loaded any public model there, which then failed in Play: it goes through the same permission check now, with the same three errors Studio has (@chteau)
- **An attribute can hold an instance.** `SetAttribute("Target", part)` failed with "attribute cannot hold a value of this type", where Studio 0.751 takes it. `GetAttribute` and `GetAttributes` hand the instance back, nil once it is destroyed, and cloning, copying or duplicating points it at the copy when the target came along, like an `ObjectValue`. It saves the way Studio saves it, in both formats, and one whose target is gone is left out of the file (@chteau)
- **`Model.WorldPivot` follows the `PrimaryPart`.** On a model with a `PrimaryPart` it read whatever the model had stored, 0, 0, 0 most of the time. It reads the primary part's pivot now, the same as `GetPivot()`, as Studio does. Writing it while there is one still changes nothing, as Roblox's docs say (@chteau)
- **A place full of lights runs several times faster.** Every pixel worked through every `PointLight`, `SpotLight` and `SurfaceLight` in the place, however far off, so a big map with 400 lamps took 114 ms a frame on a Mac at the top quality level. Lights that can't reach what the camera sees are skipped now, and the ones out of a pixel's reach are dropped straight away: the same view takes about 22 ms, and nothing looks different (@chteau)
- **`Atmosphere` looks like Studio's.** Every property was off. Parts now fade the way they do in Studio, barely at a `Density` of 0.2 and in a hurry past 0.5, where ours was about 16 times too thin at 0.45. `Haze` alone sets how far the band climbs up the sky and 0 leaves the sky clear, `Color` tints it, and `Decay` only shows once `Glare` is up. And without a `Sky` in `Lighting` an `Atmosphere` does nothing, as in Studio and the real client. Measured in Studio on pure colours, fades up to 800 studs and skies at every height `Decay` sets how wide the `Glare` round the sun spreads, per colour, from a tight glow to half the sky (@chteau)
- **Properties settle out-of-range values the way Studio does.** A fraction written to a whole-number property was rounded (`ZIndex = 2.7` read 3) where Studio cuts it to 2; only `IntValue` rounds. `TextSize` took anything (1000, 0, -5) and now stops at 1 and 100 on whole numbers, `BorderSizePixel` and friends stop at 0, a `Humanoid`'s `Health` can't pass `MaxHealth` or go under 0 in Edit either, `UIStroke.ZIndex`, `AudioPlayer.Volume` and `UIPageLayout.TweenTime` stay in range, a negative `FillDirectionMaxCells` is an error, a fraction given to an enum is cut to a whole number, and a part's `Color` keeps the bytes Studio keeps (0.5 is 127, and a channel over 1 wraps into the next one) (@chteau)
- **`Raycast` and the overlap queries work in Edit.** From the Command Bar or `execute_luau`, `workspace:Raycast` and `GetPartBoundsInBox` gave nil whatever was in front of them. They answer from the place now, and so do `GetPartBoundsInRadius` and `GetPartsInPart`, which plugins get too (@chteau)
- **Signals call the newest connection first in Edit and in plugins.** Play already did, like Roblox; Edit went oldest first, so handlers that depend on each other ran the other way round there (@chteau)
- **`SetAttribute` says no to a type it can't store.** A `Vector3int16`, say, raised nothing and set nothing; it fails with Studio's "is not a supported attribute type" now (@chteau)
- **A character with no body parts of its own gets Studio's body.** A player's avatar or a `HumanoidDescription` that leaves body parts unset was built from the old classic body, or from the mannequin once `BodyTypeScale` passed half, so a default R15 was lighter than in Studio (an `AssemblyMass` of 10.488 against 14.255, 14.595 now: the head still weighs its box) and sat and stood at slightly different heights. It's Roblox's block body at every scale now, with the part sizes and `HipHeight` Studio gives at any `BodyTypeScale` and `BodyProportionScale`. The Rig Builder's own presets stay as they are (@chteau)
- **Local Run: a dead character falls apart whoever was simulating it.** An NPC standing near a player is simulated by that player's client, and when its `Health` hit 0 the client's word that it was dead could reach the server first; the server took it and skipped the rest, so all 15 joints stayed and the body lay there in one piece. They go on the next frame now, like Studio, and the limbs collide again. A rig built with `AnimationConstraint`s loses those too (@chteau)
- **A model with no `PrimaryPart` measures like it does in Studio.** `GetBoundingBox`, `GetExtentsSize` and `GetPivot` squared such a model to the world's axes, so a car standing at an angle, or any turned model a script put together, came out a different size here (7.29 x 3.90 x 3.77 against 6.82 x 3.90 x 4.39 for the same two parts) and was placed off by the difference. Studio squares it to the part covering the most ground, and so do we now, also after `PrimaryPart` is set back to nil (@chteau)
- **`InsertService:LoadAsset` refuses what Studio refuses, in the same words.** Any public model loaded in Local Run, so NPCs made by someone else spawned here and then failed in Studio. A model now has to be made by the place's owner, one of their groups or Roblox, or be in your inventory; the rest fail with "Requester does not have permission for Asset.", a missing one with "Request asset was not found" and one that isn't a model with "Asset is not trusted for this place". `AssetService:LoadAssetAsync` does the same (@chteau)
- **`Players:CreateHumanoidModelFromUserId` and `InsertService:CreateMeshPartAsync` work in Local Run.** Both gave nil without an error. They make the model and the MeshPart now, like their newer twins, and a model built from a description is called `Player` as in Studio, not `Rig` (@chteau)
- **The Output dock looks and reads like Studio's.** The header is Studio's now: an All Messages select and an All Contexts select on the left, the Filter… box and a Clear button on the right, instead of a run count, a search box and a row of level buttons. Lines are monospace with a dim timestamp, the message in its level's colour (errors red, warnings orange, info blue) and a dim `-  Studio`, `-  Server`, `-  Client` or plugin name after it (Show Context), with no icon in front. The same line coming in back to back folds into one with `(x2)`, a Command Bar run echoes its source once above what it printed, and the Command Bar has a history button (the last 15 commands, click one to put it back in the field) and a Run button at its end. Tables still open with their chevron, and Show Source, Log Mode and the rest of the `...` menu work as before (@chteau)
- **Tabs and the menu bar use the same type as the rest of the chrome.** Script tabs were set in the toolkit's own bigger size, and the menu bar's titles were bigger than the rest of the chrome and sat right on the window's edge. Every tab strip (documents, scripts, docks) and the menu bar now use the chrome's text size and an active tab's weight, and File lines up with the logo above it (@chteau)
- **Local Run: a character sits as high on a seat as in Studio.** A seated R15 always had its root half a stud over the seat's top, so a default character sat a stud lower than in Studio and its legs went through the seat (a car tuned in Local Run then put heads through the roof in Studio). The `SeatWeld` now rests the thighs on the seat, the hips half an upper leg's depth over it, like Studio: on the default R15 its `C1` is 1.486 down and the root ends 1.986 over the seat's centre, Studio's numbers. A rig without hip attachments sits as before (@chteau)
- **Local Run: a player's `PlayerGui` holds what Studio's does.** Studio's client puts Roblox's own `Freecam`, `Chat` and `BubbleChat` ScreenGuis in every `PlayerGui` (enabled, under the top bar), and a game that looks for them found nothing in Local Run; they're there now, empty, since what they hold is Roblox's. And the `ProximityPrompts` ScreenGui holding the prompts' cards was in the `PlayerGui` too, where a game's scripts could see and break it; it's in `CoreGui` now, like Roblox keeps it (@chteau)
- **Local Run: a path round the end of a wall turns two clean corners.** Pulling the path tight checked a stud-wide strip under each straight leg, so round a wall's end it couldn't cut across and left a staircase of short legs, three waypoints more than Studio's for the same route (27 against 24 with `AgentRadius` 2). The tight path checks the line itself now, which the stud of room kept round walls already makes safe, and gives the same 24 (@chteau)
- **The sun's highlight no longer fades with `EnvironmentSpecularScale`.** Turning that down cut the sun's own shine to under half, so a floor looking toward the sun went flat and dark. In Studio it only dims the sky reflection: the floor read 145 at 1 and still 138 at 0, where we showed 114. Now it's 138 here too, and the scenes at scale 0 went from 3.4 to 1.3 ΔE against Studio.
- **`ColorShift_Top` tints the sun like Studio does.** It used to add the colour on top of the sun, so any shift made the sun brighter and a warm one barely showed. Studio only takes its hue: a grey shift does nothing and 255, 200, 150 turns the sunlit faces properly orange at the same brightness. Measured off a grey ramp in Studio; the coloured-ambient test scene went from 7.0 to 2.9 ΔE against Studio.
- **Local Run: the server keeps game time on a busy place.** Under the editor's wall clock the server counted only its own share of a step as the frame, so when the client and replication took most of a 50 to 70 ms step, the server moved 1/60 s per step and the game ran at about 40% speed (a part dropped from 50 studs had fallen 8 studs after 3 s, where Studio has it landed in 1 s). A frame now lasts the whole step, every peer's share counted, and a frame's leftover fraction carries to the next one, so 25 ms frames move the world 25 ms each. The 0.05 s catch-up cap per frame stays, as on Roblox. `SetNetworkOwner` no longer walks the whole place per call, and streaming no longer walks all of Workspace again when an attachment, sound or joint comes or goes in it. On a heavy NPC city (headless, recording on) the game clock went from 47% to 53% of wall time, with steps at 46.6 then 55.6 ms since they now run the catch-up physics they owe. A light place now reads `task.wait()` 0.017 s and Heartbeat 0.017 s (Studio 0.01 to 0.017), and a part falls the Studio curve to the frame. The rest of the gap on heavy places is the ~1 s server stalls when NPCs spawn, mostly convex decomposition of new avatar meshes on the game thread (@chteau)
- **A parity probe that puts Studio and rbx-native side by side.** `tools/parity-probe/` drives real Roblox Studio and rbx-native through their own MCP servers with the same Luau scenes and probes, then writes one ranked list of gaps: lighting and visuals (16 scenes shot from the same camera and diffed, with a heatmap), performance (frame times, physics rate, memory and CPU in Edit and Play, stress scenes included) and behaviour (Luau probes in Edit and Play, diffed line by line). Each run leaves a `REPORT.md`, a `gaps.json` for fixes and the shots. Python 3 standard library only; it builds into its own throwaway place and never saves, publishes or uploads anything (@chteau)
- **The UI Editor canvas stays sharp when you zoom in.** The canvas was drawn once at the screen's own size and then stretched, so zoomed in, text, `ImageLabel`s, rounded corners and strokes went soft and blocky. Now it's drawn at the size it shows at (zoom times the display's scale): glyphs are rasterized at that size, corners and strokes get one-device-pixel edges, and images are sampled from their full source. The layout doesn't change, `AbsoluteSize` and the UDim math are the same, only the picture does. Zoomed far in only the part of the screen in the panel is drawn, so the picture is never bigger than the window, and it's drawn again once the pan or zoom stops for a moment, with the last picture shown scaled until then so zooming stays smooth. Glyphs drawn at old zooms are let go once they add up, to keep memory down (@chteau)
- **The Asset Manager has a Places folder.** Testers couldn't get to an experience's other places from the Asset Manager. There's a Places tab now, like Studio's folder: on a file linked to a published place it lists every place of that experience, start place first and marked, with this file's place marked too, searchable by name or id and refreshed with the usual button. Double-click a place (or hit Open) and it opens in its own window the way Home opens a game, from its local copy when there is one, downloaded otherwise; if a window already has it, that window comes to the front. An unlinked file says to publish or open it from Home first, and signed out or offline it says so (@chteau)
- **Places with a mesh's texture set twice open in Studio again.** A legacy asset id and its `Content` twin (`TextureID` and `TextureContent`, `MeshId` and `MeshContent`, `SoundId` and `AudioContent`, `Image` and `ImageContent`, and so on) are one property in Roblox, and Studio refuses to open a file where the two name different assets ("Content property conflict on MeshPart"). Reimporting a model wrote only the `Content` half Roblox's new model carries and left the old id beside it, so the published place didn't open in Studio any more. Now any write to one half (reimport, the Properties panel, the texture tile, MCP, scripts) moves the other half the instance holds too, both writers save each pair agreeing whatever the tree holds, a place that already has such a pair is brought into line when it opens with one Output warning naming the first instance (save or publish to keep the fix), and the pre-publish check says so. Where the two disagree the `Content` half wins, since that's the half Roblox's own assets carry now, unless it's empty (@chteau)
- **Publish as a new experience from the editor.** File › Publish as New Experience… opens the game picker straight on its New experience form, so a place no longer has to go to a game that already exists: pick you or one of your groups that lets you create experiences, a name, a description and the devices it plays on (Computer, Phone and Tablet to start, like Studio), and Roblox makes a private experience, the file gets linked to its start place and the usual publish confirmation follows. Later publishes go to the new place. It works on a file that is already linked too, like Studio's Publish to Roblox As. Signed out, it says to sign in first, and a refused create says whether it was the group permission or Roblox's rate limit. MCP clients get the same thing as `publish_new_experience` (name, description, `groupId` or `groupName`, devices, publish or save), which links the file even when the upload after the create fails, so a retry doesn't make a second experience (@chteau)
- **Asset downloads: one request each, and a failed preload isn't asked again.** Roblox answers its anonymous asset route with a 401 for every asset now, public ones too, so signed in each download spent a request on that 401 before the signed one. It goes straight to the signed route now, like Studio, and names the linked place in `Roblox-Place-Id` the way Roblox's clients do, so a restricted image or mesh the game is allowed to use can load (an unlinked file names none). In Local Run, `ContentProvider:PreloadAsync` still warns on every call for an asset that failed, like Roblox, but doesn't download it again, and when the failure is just nobody being signed in the editor log says so once instead of leaving you guessing (@chteau)
- **Local Run: a `ViewportFrame` shows what its camera sees even when the camera isn't parented.** A shop preview that made a `Camera`, set it as the frame's `CurrentCamera` and never parented it (or kept it in `Workspace`) drew an empty frame, and moving a camera that sits outside the frame didn't redraw it. The frame now carries its camera's `CFrame` and `FieldOfView` itself, like Roblox does, so the avatar shows head to feet and follows every camera move (@chteau)
- **CFraming an anchored part onto a sleeping one leaves it be.** Moving an anchored part with `CFrame` right into a part asleep on the floor fired `Touched` on both and shoved the sleeper two studs aside. Roblox fires neither and doesn't move it, and now neither do we; the sleeper only notices once something else wakes it. Moving the anchored part off again fires `TouchEnded` on both, as Roblox does. Into a part that's awake, both still fire (@chteau)
- **Changing a label's `Font` updates its `TextBounds`.** Without the editor's own text renderer (headless runs, tests), a label was measured the same in every font, so going from the default `Legacy` to Arial fired `Font` and `FontFace` but not `TextBounds` as Studio does. The fallback measure now draws `Legacy` half again as big as its `TextSize`, which is what Studio's `GetTextSize` gives, and a `TextScaled` label counts as fitting (@chteau)
- **A destroyed instance keeps the attributes you set on it.** After `m:Destroy()`, `m:SetAttribute("A", 1)` was dropped and `GetAttribute("A")` read nil; Roblox keeps it (only `Parent` is locked), and so do we now (@chteau)
- **Game scripts can't get `CoreGui` or `StudioService`.** `game:GetService("CoreGui")` and `GetService("StudioService")` gave a Script or LocalScript the service, where Roblox gives nil (so `game:GetService("CoreGui"):GetChildren()` errors with "attempt to index nil"). They're nil to game scripts now; the Command Bar and plugins still get both (@chteau)
- **`RocketPropulsion` flies.** `Fire()` and `Abort()` did nothing, so a part with a rocket in it just fell. A fired rocket now flies its part toward `Target` (plus `TargetOffset`) at up to `MaxSpeed`, its thrust capped by `MaxThrust` and holding the part's weight up, brakes onto the target and holds there, turns the part's front to face it (`TurnP`, `TurnD`, `CartoonFactor`, `MaxTorque`), and fires `ReachedTarget` once it's within `TargetRadius`. `Abort()` lets go. Like Studio, a part 30 studs from its target ends up on it and stays at that height (@chteau)
- **Local Run: the game keeps real time while the editor is busy.** When the editor fell eight frames behind (a `screen_capture` waiting on a stalled viewport, say), the game held its clock until the editor caught up, so a server `task.wait(60)` could take well over 100 s and `DistributedGameTime` fell behind the wall clock. The game now keeps stepping at its own rate and folds the frames the editor missed into one it gets when it catches up, in order, with nothing dropped but the sound it was too late to play (@chteau)
- **Many `InsertService:LoadAsset` calls in one Edit run finish.** In the Command Bar and from `execute_luau` in Edit, the time spent downloading counted toward the 10 s script timeout, so about a dozen loads in a row (or 30 started with `task.spawn`) died of "Script timeout: exhausted allowed execution time". Roblox's call yields while it waits, and a yield doesn't count, so downloads don't count here now either, for `game:GetObjects` and plugins too. A run that did time out also left `execute_luau` waiting until its 100 s limit; it answers with the timeout error now (@chteau)
- **`CreateHumanoidModelFromDescription` uses the description's head.** `HumanoidDescription.Head` (or a Head `BodyPartDescription`) was taken for the old classic head type, which an R15 build has no place for, so every model got the stock head and a `face.png` decal whatever head it asked for. It's read as the dynamic head it is now, so the model gets that head's own mesh, texture (or `SurfaceAppearance`, which most Dynamic Heads store heads use) and `FaceControls` (@chteau)
- **Local Run: animated avatars in `ViewportFrame`s don't bog the viewport down any more.** A shop showing the player's character in a row of frames, each clone running its own `Animate`, moved every part of every clone each step, and each of those moves planned the whole `ScreenGui` again: every frame on it started over and joined its meshes again, clothing and all. And the clothes were cut from where each limb stood in the world, so a new pose missed the cache and blended the whole template again for each limb. Now a part a game only moved inside a frame is just put where it stands, in its own frame, a camera write only re-reads the camera, and writes to joints and humanoids there draw nothing, like in the workspace. A limb's clothes are cut at the rig's rest pose (the joints' `C0`/`C1`), so one composite serves every pose, and the clothes don't slide around on a bent arm any more. On a test place with 20 frames of a dressed R15 clone, the render tick went from 58 ms to 26 ms on average (95th percentile 91 to 42 ms), the motion phase from 12 ms to 1 ms, and Play from 12 to 17 fps to 33 to 37 fps (@chteau)
- **The viewport shows every frame it draws instead of losing one in six.** The view's render thread and the window each keep their own 75 Hz beat, and the two drift through each other: where they lined up, two pictures landed between two paints of the window and one was never seen, and the next paint had nothing new, so a small place drew 74 frames a second and showed about 60. The render thread now times its frames off the window's paints, handing each picture over just after one, and the window looks for it four times a frame instead of twice. On a small place walking around, shown went from about 59 to about 67 a second at a higher load (@chteau)
- **A moving part's decals move with it instead of being read again.** Every step the game moves, the view re-read each moved part's decals, textures and clothing from the place (looking up their images, faces and tiling) just to learn where the part now stands. A decal is laid out in its part's own box, so now the faces already planned are just carried to the part's new place. On the heaviest test place that was the biggest cost of moving parts on the view's thread: placing the game's moves went from about 40% to about 20% of it (@chteau)
- **Local Run: a heavy place's view moves at the display's rate, not the game's.** The view drew the running game between two of its steps only while a step moved at most 512 parts, and spread a step over a sixtieth of a second however long the game really took between steps. On the heaviest test place a step moves far more than that and the game manages 7 to 25 steps a second, so the picture only changed when a step landed: about 12 new pictures a second while walking. Now every part a step moves is drawn between steps on every display frame, each step spread over the time the game actually took to make it, and a part that is one plain box is placed straight from its new `CFrame` instead of being read back off the view's copy of the place, so moving thousands of them every frame stays cheap. Walking on that place went from about 13 to 40 to 48 new pictures a second with the two changes above, at the same load (and from about 6 to about 25 with the window in the background, where the view is capped at 30); the game itself still steps at the same rate, small places are unchanged at the display's rate, and the GUI trees the view keeps are now shared with the scene instead of copied on every GUI change (@chteau)
- **`Vector3` is Luau's native `vector` now, like in Roblox.** It was a userdata here, so `t[Vector3.new(1, 2, 3)] = 1 t[Vector3.new(1, 2, 3)] = 2` left two keys where Roblox leaves one (grid and voxel maps keyed by position never found their keys), `typeof(vector.create(1, 2, 3))` was `vector` and didn't equal `Vector3.new(1, 2, 3)`, and every bit of Vector3 math made a new object. Now equal Vector3s are one key, the `vector` library makes Vector3s, `type(v)` is `vector` and `typeof(v)` is `Vector3`, and the VM does the math itself with nothing to allocate. `Vector3.new` with numbers compiles to the vector builtin like in Roblox. The members (`Magnitude`, `Unit`, `Dot`, `Lerp`, `Min`...) live on the vector type, so error messages read `invalid argument #2 to 'Dot' (Vector3 expected, got number)` and `Foo is not a valid member of Vector3` instead of mlua's. A loop of Vector3 math (300,000 rounds of new, add, multiply, `Cross`, `Magnitude`, `Unit`, `Dot`) went from 1.74 s to 0.22 s, a `CFrame * Vector3` loop from 0.49 s to 0.075 s, and 200,000 Vector3-keyed writes from 0.11 s to 0.013 s, with the run's RSS down from 63 MB to 40 MB. On the heaviest test place scripts are a small part of a step (physics is most of it), and script time went from about 7.4 to 6.6 ms a step over three 30 s headless runs each, with RAM flat at about 2.6 GB (@chteau)
- **Local Run: `screen_capture` no longer times out behind the viewport's own work, and shows the camera you just set.** A capture was drawn in the middle of whatever the viewport's thread had queued, before the game's latest step was in, so a camera moved by `execute_luau` came back in the old spot, and on a heavy place it waited behind seconds of catch-up and timed out. It's drawn after the step lands now, with the motion caught up to it. Two things made that catch-up so long. A part switched to a material the place never used before rebuilt the whole scene (the `scene rebuilt: an asset was never uploaded` line); the material arrays grow in place now. And the cache of tinted textures threw away everything once it held 64, so a place drawing hundreds blended each of them again on every change: up to 18 s of a single tick on a heavy place. It keeps the ones in use now. A batch that owed a dressed character its clothes again also resolved every mesh of the place and uploaded the scene on the spot, so a crowd spawning did that back to back; it waits its turn like a landed asset now. And every GUI change anywhere joined each `ViewportFrame`'s meshes again, so 20 avatar frames cost seconds a batch; a frame keeps its join while its assets stay the same. With `RBX_STUDIO_STATS` on, a render tick over 250 ms says where its time went (@chteau)
- **Local Run: Automatic quality no longer drops the picture for nothing.** The level went down whenever frames were slow, whatever slowed them: a slow game step, a stall or the UI upload (which costs the same at every level, and was counted in). It now only keeps going down while each lower level actually makes frames cheaper, goes back to where it started when it doesn't, and stays there a while (30 s, then longer each time) before trying again. The UI upload isn't counted any more (@chteau)
- **Nested `AutomaticSize` grows the outer frame too.** A frame with `AutomaticSize` Y holding another frame with `AutomaticSize` Y and a `UIListLayout` kept an `AbsoluteSize.Y` of 0, because the inner one was measured at its own size before it had grown. It's measured at the size it grows to now, in the game and in the viewport (@chteau)
- **Local Run: Escape reaches the game.** Escape opened the Settings menu and stopped there, so a game listening for it with `UserInputService.InputBegan` never heard it, from the keyboard or from MCP's `user_keyboard_input`. The menu still opens, and the game gets the key too, with `gameProcessed` true, like Roblox (@chteau)
- **MCP: `start_stop_play(true)` right after a stop starts Play.** Called while the last run was still stopping it said "Play did not start". It waits for the stop to finish now and starts then (@chteau)
- **`Lighting:GetSunDirection()` works in Local Run.** It returned nil on the client and the server. It gives a unit `Vector3` toward the sun from `ClockTime` and `GeographicLatitude` now (@chteau)
- **Local Run: Stop holds less memory.** Ending a run copied its whole recording (the place as it started plus every asset and avatar it fetched) before handing it over, and the last run's recording was still kept while the next run went on, so a heavy place's Stop briefly held its recording three times over. On a test place of 200 MB written out, that's about 205 MB per copy. Stop now moves the recording out of the session instead of copying it, a new run lets go of the last one when it starts, and the editor gives the session's memory back to the system once its thread has actually dropped it, which on a place with a slow `BindToClose` was after the editor's own trim had already run (@chteau)
- **`Players:CreateHumanoidModelFromDescription` works in Edit.** From the Command Bar, `execute_luau` or a plugin it gave nil; it builds the model now like a Local Run does, from the same avatar caches, parented to nil with a copy of the description under its `Humanoid`, as Studio's Command Bar does (@chteau)
- **Local Run: an accessory from `Humanoid:AddAccessory` follows the body, and `Active` says which joints hold.** `AddAccessory` holds the handle with an `AccessoryRigidConstraint`, as a live Roblox server does (inside Workspace or not), but the pose of an animated or scripted rig didn't go through that constraint, so the hat stayed where it was added while the head moved. It's held like an `AccessoryWeld` now. `Active` read false on every `Weld`, `Motor6D` and other joint, working ones included; it's true now when the joint is enabled, both parts are set, and the joint and its parts are in Workspace (@chteau)
- **Accessories built from a description have their `AccessoryType`.** `CreateHumanoidModelFromDescription`, `ApplyDescription` and a player's own character left each `Accessory` at what its asset file said, usually `Unknown`, so a script couldn't match them back to the description's entries. They're set from the asset's type now (Hat, Hair, Face, Neck, Shoulder, Front, Back, Waist and the layered kinds), as Roblox does (@chteau)
- **Local Run: `CreateHumanoidModelFromDescription` builds the same look again and again.** With a hat whose handle comes from an old asset file (it still saves a legacy `BrickColor` the body's parts don't have), the first build worked and every later build of that description, or an `ApplyDescription` with it, failed with "Part.BrickColor is missing a value on some instances of the class but not others". The run's recording couldn't save that model, and kept the failed save as the answer for every build after it, so it showed up once another script built the same look. Such a model saves now, and a model the recording can't keep isn't kept at all. Every call still gets its own copy of the build, so editing or removing one model's hat leaves the next one alone (@chteau)
- **Local Run: `screen_capture` keeps working with dressed avatars in a `ViewportFrame`.** A shop showing a few spinning avatars in shirts and pants made the viewport's thread blend every outfit again on each change to any `ViewportFrame`, a whole clothing template per limb per avatar, so it stopped drawing and every `screen_capture` after that timed out. A composite is now made once and reused while nothing it's made from changes (@chteau)
- **Clothes show up on a character whose limbs come in after its shirt.** When a model's `Shirt` or `Pants` reached the view before its limbs (a streamed-in NPC, or limbs streamed out and back), the template could finish loading while nothing was drawn with it, and the limbs that came later stayed bare until something else happened to land or the garment was moved. A limb new to a model that wears something now joins the clothes again, R6 and R15 (@chteau)
- **A full-screen overlay covers the top bar strip too.** A `ScreenGui` with `IgnoreGuiInset` off clipped what it holds to the area under the 58 px top bar, so a dim frame pulled up with `Position` y = -72 left the top strip bright. Roblox only clips a screen to the device's safe area (notches and the like, nothing on a desktop window); the top bar inset moves the canvas but never cuts it, and the core top bar's buttons draw over whatever reaches up there. Same here now (@chteau)
- **Local Run: a big streaming place no longer hitches every few frames.** With `StreamingEnabled`, every look at what a client should have (six times a second) measured every streamable part in Workspace against the player, and on a city with about 100,000 of them that was 35 ms of the server's frame each time, so Heartbeat spiked every six frames (well over 100 ms in the editor). A look now only measures the parts near the player, and with the default stream-out behaviour it no longer re-checks everything the client already has. A script making or moving something outside Workspace (a value in ServerStorage, say) also walked the whole of Workspace again; only a change in Workspace does now. Streaming itself is unchanged and the streaming goldens pass as before (@chteau)
- **Local Run: a ProximityPrompt on an NPC shows, holds and draws its card.** A prompt in an NPC's `HumanoidRootPart` was hidden behind the NPC's own torso, which sits around the root, and with an animated NPC it flickered in and out as the limbs crossed the line to the camera, so `PromptShown`/`PromptHidden` fired at random and a hold kept ending before `HoldDuration`. The NPC's own body (a model with a Humanoid) doesn't hide its prompt any more, and the prompt being held stays up as long as it's in reach. The default prompt card (a `BillboardGui` in `PlayerGui.ProximityPrompts`) also had an `AbsoluteSize` of 0: BillboardGuis in the `PlayerGui` are laid out now, at their adornee as the camera sees it (@chteau)
- **Local Run: a server's `Seat:Sit` on a player holds.** Called on the server (from a `ProximityPrompt.Triggered` handler, say), it set `Occupant` and then cleared it a frame later: the player's client was still reporting the state it had before the seat reached it, and the server took that as the player jumping off. Those stale reports are ignored now until the client says it's seated, so the player stays put and their humanoid goes `Seated` like in Roblox (@chteau)
- **`Random` swaps reversed bounds, and `Debris` waits a frame.** `Random:NextInteger(5, 1)` errored with "interval is empty" and `NextNumber(5, 1)` counted down; Roblox swaps them (seed 1 gives 5 and 4.79374, same here now). `Debris:AddItem(x, 0)` destroyed the item before the next `task.wait()` returned; in Roblox it's still there after one and gone within a tenth of a second, same here now (@chteau)
- **Local Run: another batch of API details that now match Studio.** All measured side by side in Studio 0.751. Reading `Capabilities` works (an empty set, printed as nothing) instead of erroring, and the plugin-only reads Roblox refuses a game script (`InputSinkEnabled`, `Players.BanningEnabled`, `UseStrafingAnimations`, `SoundService.DefaultListenerLocation`, `StarterPlayer.CreateDefaultPlayerModule`) error here too. `PhysicalProperties` prints its numbers like Studio (`0.699999988, 0.300000012, 0.5, 1, 1, 0.300000012`, with `AcousticAbsorption` last) instead of a pointer. A part's `Rotation` reads `0, 0, 0`, not `-0, 0, 0`, and an unparented part's `AssemblyRootPart` is nil. `MaxSlopeAngle` stops at 89.9, `MaxHealth` and `RollOffMaxDistance` at 0. Assigning an enum a number it doesn't have, `NumberRange.new(5, 1)`, a `NumberSequence` not starting at 0, registering a collision group named `""` and `GetPropertyChangedSignal` on a made-up name all error like Roblox; `CollisionGroupsAreCollidable` with an unknown group answers instead of erroring. `table.unpack` stops at Roblox's 8000 values, `os.date` before 1970 is nil and the string metatable is locked. `Vector3 + number` errors, `CFrame.new("1", "2", "3")` works, `CFrame` errors read like Roblox's, `a:Lerp(b, 1) == b`, a look at nothing or a zero axis gives NaN, and `Ray:Distance` treats the ray as a half-line. Writing an attachment's `Position`, `Orientation`, `Axis`, `WorldPosition` or `CFrame` fires the world and derived names that moved, a camera's `CFrame` fires `CoordinateFrame`, `Font` fires `FontFace`, `Sound:Play` from the start fires only `Playing`, and `Tool.GripPos` is the `Grip`'s position. `Velocity` sets `AssemblyLinearVelocity` at once. A few defaults too: `AlignOrientation` axes, `Lighting.AmbientOcclusionIntensity`, `Players.ClassicChat`/`PreferredPlayers` in a running game, a TextBox's cursor, a fresh ScreenGui/SurfaceGui's 800x600, a grid's 100x100 cell, `ProximityPrompt.CollisionGroup`, DragDetector axes without float noise and the particle warp/detail textures Studio ships now (@chteau)

## v0.4.3

- **Local Run: a heavy place's game steps faster in the editor, and every place holds less memory.** A property name is now kept once for the whole process instead of once per property per instance, so copying an instance no longer copies its names. The editor's view shares instances with the running game, and every part the game moved had its whole property map copied on the next write: on the heaviest test place that copy was 43% of the game thread. A headless run that hands the client's tree off after every step the way the editor does went from 98 s to 80 s for 30 s of play, and in the editor the game went from 4 to 10-17 steps a second. The GUI on the render thread is rebuilt once per drawn frame now instead of once per game step, so that place draws 8 to 16 frames a second in the editor instead of 3 to 6. RAM: 2.99 GB to 2.59 GB headless on that place, 4.0 to 3.6 GB in the editor, and 30-50 MB less on small places. A recording's frame hash also works out each instance path once per frame instead of once per mention. (@chteau)
- **Local Run: a heavy place steps about 40% faster.** On the heaviest test place (about 450,000 instances, the server and one client), a headless 30 s run went from 23 to 33 steps a second. Removing one part of a welded assembly rebuilt the whole physics world; now only the assemblies that part was in get rebuilt. A script moving an anchored welded model with `PivotTo` moved the whole model once per part. Now a part already where it's asked to be moves nothing. The raycast index updates only the poses that moved and refits instead of rebuilding. Physics write-back sets CFrame and velocities in place under cached property names. Reflection lookups of stored property names are memoized, and setting a property to the value it already holds is a no-op. Rigs keep their joint lists and humanoids their neck check until the tree changes. Property changes on instances no script listens to skip the event work. A guarded Lua call no longer walks every connection or arms the profiler when it isn't sampling. Same behaviour, the conformance goldens pass unchanged, and peak memory stays flat (@chteau)
- **A child named like another class's method is reachable again.** `folder.Clear`, `.Emit`, `.GetPivot`, `.PivotTo`, `.AddLine` and friends used to answer a function on every instance, so a part called `Clear` under a Folder couldn't be reached and scripts failed with "attempt to index function". Those methods now only answer on the classes that have them (Model, PVInstance, BasePart, ParticleEmitter, Terrain...), and anywhere else the child wins, like in Roblox. (@chteau)
- **Local Run: characters spawn with a ForceField.** A character put on a `SpawnLocation` gets a `ForceField` for the spawn's `Duration` (10 seconds unless the place says otherwise, none at 0), and `TakeDamage` does nothing while it's up, like Roblox. There was no spawn protection at all before, so combat code that relies on it hit players the frame they spawned (@chteau)
- **Local Run: game scripts can't use what Roblox keeps for plugins.** `MeshPart.CollisionFidelity`, `Script.Source`, `Workspace.StreamingEnabled`, `FallenPartsDestroyHeight`, `HttpService.HttpEnabled` and everything else the API dump keeps for plugins, Open Cloud or the local user worked from a game script here and then failed on Roblox. They raise Roblox's `The current thread cannot write 'CollisionFidelity' (lacking capability PluginOrOpenCloud)` now, for reads too where Roblox refuses those. Same for `settings()`, `RunService:IsEdit()`, `RunService:Run()`, `Selection:Get()` and `ChangeHistoryService:TryBeginRecording()`, for writes to read-only properties (`Players.MaxPlayers`), and for `loadstring`, which is off unless the place file turns `LoadStringEnabled` on and always off on a client. The Command Bar keeps all of it during a playtest, like Studio's, and plugins are untouched (@chteau)
- **`Clone` respects `Archivable`.** A descendant with `Archivable` off is left out of the copy, references to it keep pointing at the original, and cloning a non-archivable instance gives nil. A player's character is not archivable in Local Run now, so the classic `character:Clone()` returning nil shows up here like it does on Roblox (@chteau)
- **Local Run: a batch of smaller things that now match Roblox.** All measured side by side in Studio. A `BindableEvent` hands its handlers a copy of a fired table (nested ones too, no metatable) and not the sender's own. `ScriptContext.Error` gets the script and a `Script.Name, line N` trace, and `LogService.MessageOut` gets a script error's message alone with the stack as `MessageInfo` lines after it. Under Deferred signals `Destroying` handlers run after `Destroy` returns and find the Parent locked, a destroyed instance's `Changed` stays quiet, and `CharacterRemoving` handlers see the old character already out. The server reads a standing player's `FloorMaterial`. `Part.Size` stays within 0.001 and 2048, `Humanoid.Health` within 0 and `MaxHealth`, `WalkSpeed`, `JumpPower` and `JumpHeight` at 0 or more. An empty Model answers `GetBoundingBox` and `GetExtentsSize`, and a script-built Model's `WorldPivot` is its parts' centre. `SetAttribute` refuses names with other characters than letters, digits and `_`, names starting with `RBX` and names over 100 characters. A numeric string assigns to a number property and a fraction rounds into an integer one (`IntValue.Value = 2.7` reads 3). `PlayerGui` is there on the first line of a ReplicatedFirst script. `BindableFunction:Invoke` waits for `OnInvoke`. Services can't be destroyed or unparented. `Vector3.zero.Unit` is NaN, `BrickColor.random()` exists, `tostring(Enum.Material)` is `Material`, `RenderStepped` runs before `PreRender`, `task.cancel` on the running thread errors, an uncaught `error()` reports `Error occurred, no output from Luau.`, and a handful of error messages read as Roblox's (@chteau)
- **Local Run: a very heavy place no longer brings the editor to 1 fps and past 5 GB during Play.** On a place of 138,000 instances whose scripts clone another 290,000 at start, Play fell to 1 fps drawn and none shown within twenty seconds, with RAM at 5.5 GB after forty seconds and still climbing. The Explorer built every one of its rows again for each game step that added or removed an instance, which took the whole UI thread: it now notes what a step changed and reads only those rows again, four times a second at most and not at all while its dock is hidden, and catches up once the dock shows or the game stops. On the render thread, a GUI made, moved or destroyed re-planned every GUI in the place, a change to one beam, trail, highlight, adornment, emitter or light walked the whole place for the others, every part that moved read the whole list of decals, and each asset that landed resolved every mesh again as fast as the thread could go. A batch now re-plans only the GUI trees it touched and puts a new one where a whole plan would, the effect lists and the parts that hold lights are kept between batches, a part with no decal leaves the decal list alone, and a swap-in that costs more than 20 ms leaves eight times its own length before the next. Asking whether a class inherits another is one lookup instead of a walk up the class tree. The editor's two copies of the running game each kept a private copy of every instance a child was added to, about 330 MB there, and the game's own writes were copied for as long as the viewport was behind: the copies share the game's instances again, and a decoded sound gives back the spare room it was decoded into. On that place the UI thread goes from 100% busy to about a quarter, the viewport from 1 fps drawn to between 13 and 44, and RAM from 5.5 GB and rising (6.7 GB a minute in) to a flat 4.1 GB; a baseplate and a large place hold 75 fps on a 75 Hz display as before, the large one at 680 MB instead of 800. What reaches the screen there is still held to the game's own pace, 3 to 10 pictures a second: the game steps 11 to 19 times a second on that place, and that is what is left to fix (@chteau)
- **Local Run: parts welded to an anchored part follow it when a script moves it.** Setting `CFrame` on an anchored part, `workspace:BulkMoveTo` on it or `PivotTo` on its model moved the part and left everything joined to it by a `WeldConstraint`, `Weld` or `Motor6D` where it was, on the server and on every client, so a script-driven car or gate drove off without its body. The joined parts come along now and keep their offset, and their new places replicate. Like Roblox, another anchored part welded to it stays put (two anchored parts are two assemblies), setting `Position` on a part held by a `WeldConstraint` moves that part alone and keeps the new offset, and `BulkMoveTo` with `Enum.BulkMoveMode.FireCFrameChanged` fires `CFrame` only (@chteau)
- **Local Run: `Seat:Sit` in `CharacterAdded` seats the character.** With immediate signals the handler runs before the character is in Workspace, and the call was dropped. It sits as soon as the character lands now. The `SeatWeld`'s `C0` and `C1` also read turned a quarter back about X like Roblox's, with the character sitting exactly where it did (@chteau)
- **Local Run: `InputHoldBegin` and `InputHoldEnd` work from a server script.** They only did something in a LocalScript, on a prompt the player was shown. Called on the server they hold the prompt there: `PromptButtonHoldBegan`, `Triggered` once `HoldDuration` has passed (at once when it's 0), then `TriggerEnded` and `PromptButtonHoldEnded`, with no player (@chteau)
- **A tween can be made on a destroyed instance.** `TweenService:Create` on a part the server had destroyed threw `no property named 'Transparency' for object 'Part'` in a client script still holding it. A destroyed instance keeps its properties, so the tween is made and plays, as in Roblox (@chteau)
- **Local Run: a LocalScript's first prints reach the Output.** The frame on which Play's view moves onto the player's client showed that client's DataModel and dropped what every script had printed during it, so a print, warning or error from a LocalScript's first frame could go missing. In Server & Clients the same lines were lost because a player's tab opens a few frames after their scripts start; they wait for the tab now (@chteau)
- **Workspace's spatial queries leave out the parts in a `WorldModel`.** `Raycast`, `Blockcast`, `GetPartBoundsInBox`, `GetPartBoundsInRadius`, `GetPartsInPart` and `FindPartsInRegion3` on Workspace returned parts sitting in a `WorldModel` or a `ViewportFrame` under it, which are worlds of their own. They don't any more, in Local Run and in Edit; the `WorldModel`'s own queries still find them (@chteau)
- **Local Run warns before the system runs out of memory.** The editor was killed mid-playtest with nothing in the logs. While a run goes on, when available memory falls under 8% (or 1 GB) the Output says `Memory is running low` with what is free and what the editor uses, once a minute at most, and the same line goes to the session log (@chteau)
- **Play's loading screen frees its pictures.** Each Play drew a new card (the experience's icon at 16 tilts) and the window kept every one, about 3 MB of GPU memory a playtest. They go when the screen does (@chteau)
- **Local Run: fast parts keep their speed.** Parts were capped at 400 stud/s and about 188 rad/s, so a long fall topped out early and a spinning part slowed down. Roblox has no such cap: a part flung at 1000 stud/s stays at 1000, and a 4 s fall reaches about -785. (@chteau)
- **Local Run: dying reads like Roblox on the server.** Falling off the map or losing the head now sets `Health` to 0 on the server along with the `Dead` state, and `Died` fires once (it could fire twice when the character's root changed while dying). (@chteau)
- **Local Run: `Sit = false` and destroying the `SeatWeld` get you up.** The humanoid stayed in the seat on both. Now it stands up, `SeatPart` clears and the seat waits its cooldown before it takes you again, however you left it. (@chteau)
- **Local Run: legacy `BodyPosition` and `BodyGyro` move at Roblox's pace.** Both now close on their goal at a rate set by `P` and `D`, fit on Studio's samples (a default BodyPosition is 9.2 studs into a 10 stud climb after a second, as in Studio), and a BodyGyro turns a part sitting on a floor instead of being held back by friction. A `VectorForce` or `BodyForce` that cancels a part's weight holds it exactly in place again, where it used to sink about a tenth of a stud. (@chteau)
- **`Lighting:GetMinutesAfterMidnight` and `SetMinutesAfterMidnight`.** Both were missing. Set wraps past midnight and fires `ClockTime` and `TimeOfDay` like Studio. (@chteau)
- **Local Run: `CylindricalConstraint` and `PlaneConstraint` hold.** They did nothing. The cylindrical one slides and turns on its axis, with limits and motors on both, and the plane one keeps its part in the plane. (@chteau)
- **`Random` gives Roblox's numbers.** `Random.new(seed)` now runs the same generator as Roblox, so `NextNumber`, `NextInteger`, `NextUnitVector` and `Shuffle` give the same values for the same seed. (@chteau)
- **`DateTime` fixes.** `fromIsoDate` returns nil for a bad date instead of rolling it over and takes `+02:00` offsets, `fromUniversalTime` errors on out-of-range fields like Roblox, and `FormatUniversalTime`/`FormatLocalTime` know the `L`, `LL`, `LLL` and `LT` shortcuts per locale (`fr-fr`, `de-de`, else `en-us`). (@chteau)
- **Smaller Roblox matches.** `CFrame.lookAt` straight up or down has Roblox's roll, and `CFrame.lookAlong` exists. Massless parts weigh 0 unless they're the assembly root, and the root pick breaks ties on the older part. `Instance.new` names things like Studio (`Value`, `Bloom`, `Mesh`, `Truss`...), a new TrussPart is 2x2x2, text objects start with their `ContentText`, buttons and TextBoxes with `InputSink = Activate`, ColorCorrection with `ColorLutIntensity = 1`. Camera `FieldOfView` stays within 1 to 120. A script write now fires the derived `Changed` names too (`Anchored` also fires `AssemblyMass` and `AssemblyCenterOfMass`, `Enabled` fires `Disabled`, `BackgroundColor3` fires `BackgroundColor`...). Connecting `Touched` adds the part's `TouchInterest`, and that part then reports every part overlapping it. Raycasts hit a `CanQuery = false` part that still collides. `GetGuiObjectsAtPosition` follows a frame's `Rotation`. (@chteau)

- **Local Run: a key reaches the picture a frame sooner, and Play stops rebuilding the docks for every frame.** Three things on the editor's side of a playtest. The viewport's frame was read back from the GPU one tick after it was drawn, always, to keep the GPU and the CPU overlapped; but the render thread paces itself to the display and only slept through the rest of each tick. It now waits for the frame it has just drawn out of that spare time and hands it over in the same tick, and falls back to one frame behind (trying again later) on a GPU that needs longer than the tick has left. Then the docks: a frame of the game that printed, added or removed an instance, or failed to load an asset notified the whole editor, which rebuilt every dock and the ribbon, so a game that prints or spawns things all the time rebuilt them for every frame. Such a frame now rebuilds only the dock showing what changed (Output, Explorer or Properties); the docks still catch up ten times a second, the bars above and below the document once a second. The Viewport dock was rebuilt for every picture too, its quality dropdown laid out with it, because it reads its frame rate off the view a new picture notified: a picture no longer counts as a change to anything a dock shows. And the top and bottom bars forgot their element state (each popup's anchor, each hover blend) on every frame they sat out, so their next rebuild asked for one more frame to find them again. Measured on a private X server while walking, old against new: key press to pixels on the baseplate 120 to 92 ms (medians of 3 runs each: 127, 120, 117 against 91, 92, 109); the window's layout and paint per frame 2.8 to 1.9 ms on the baseplate and 4.4 to 2.9 ms on a 3.8 MB place; docks and bars rebuilt 54 to 28 a second. Memory is unchanged: 622 against 619 MB RSS on the baseplate (medians of 3), 815 against 816 MB on the bigger place (means of 2). The frames shown per second didn't move there (27 a second): that X server presents in software, 23 ms a frame, which no change of ours touches. The `RBX_STUDIO_STATS=1` line now says what the window's frames cost (`ui`, `draw`, `present`, `docks`), and its `upload` is the paint that uploads a new picture (0.3 ms), where it timed a notify and always read 0.0 (@chteau)
- **Local Run: Play draws at your display's rate, and the game no longer waits for the editor.** The game stepped only when the editor's UI thread asked it to and the viewport drew only when a step came back through that thread, so Play showed whatever the UI managed to deliver (about 30 pictures a second out of a 60 cap on a busy machine) and never more than 60 on a faster display. The session now keeps its own steady 60 Hz clock on its thread and hands each step's part and camera poses straight to the render thread, which draws at the display's refresh and places everything between the last two steps (a teleport still lands at once); keys and mouse reach the game when they happen rather than with the editor's next frame. The default frame-rate cap follows the display, a cap you set is kept. On a 75 Hz monitor a baseplate Play draws 75 of 75 with the game steady at 60 steps a second. In a software-presented test window on a loaded machine: poses reaching the picture 30/s → 60/s, pictures drawn 30 → 64 to 73 a second, key press to pixels 97 ms → 88 ms (133 → 110 ms in a larger place), memory during Play 646 MB → 650 MB with private memory 393 MB → 386 MB. A picture the UI hasn't collected is no longer piled up behind it, which is what keeps the memory flat at the higher rate (@chteau)
- **Local Run: `PivotTo` every frame keeps a turning model exact.** A model pivoted from its own `GetPivot` each Heartbeat with any turn in it, like an anchored car driven by script, drifted to a NaN position within about a second. Moving the model ran each part through the old pivot's inverse, read as its transpose, and a rotation a rounding error off true came back scaled, a bit more every frame. The parts' new CFrames are orthonormalized now, as Roblox stores them, so the model moves rigidly and lands where the CFrame maths says (@chteau)
- **Local Run: disabling a script stops it.** Setting `Enabled` to false left the script's loops running and its connections firing, so turning it back on ran it a second time alongside the first. Now, like Roblox, disabling a script drops every connection it made and stops its threads (a running one at its next yield), and enabling it again starts it fresh (@chteau)
- **`GetPartBoundsInBox` and the other spatial queries work on a `WorldModel`.** In Local Run they warned `WorldRoot.GetPartBoundsInBox isn't simulated by Local Run yet` and returned nil, and in Edit they returned nil; only `Workspace` answered. A `WorldModel` (in a ViewportFrame or anywhere else) answers `Raycast`, `GetPartBoundsInBox` and `FindPartsInRegion3` over its own parts now, in both (@chteau)
- **Playtests that paint an `EditableImage` no longer eat the GPU, and running out of video memory doesn't crash the viewport.** A script repainting an `EditableImage` on a `MeshPart` names a new picture every time it paints, and the viewport kept every one of them uploaded for the rest of the session, playtest after playtest. A 1024 px image painted five times a second took the editor from 728 MB of VRAM to 1.2 GB after one 20-second playtest, then 1.7, 2.3 and 2.9 GB, until the GPU ran out; an `EditableImage` on an `ImageLabel` stayed uploaded after its playtest stopped too. Now a scene rebuild keeps only the images the scene still shows, and an `EditableImage` whose playtest is over lets go of its texture: the same four playtests stay at 746 to 810 MB. And when the GPU did run out, building the next batch of parts panicked the render thread ("rbxview part instances" buffer invalid). That buffer is now counted as out of memory like any other, so the viewport steps its quality down and rebuilds instead. `RBXVIEW_GPU_REPORT=1` prints what the viewport holds on the GPU, by label, after every scene build and quality change (@chteau)
- **Local Run: a playtest in a large game no longer stalls on sky lighting.** The sky-occlusion grid filled itself again on the render thread every time a part moved, every time the renderer rebuilt, and every time a character's clothing was applied, so a playtest with moving parts drew at 22 fps on a fast GPU. The grid now refills in the background while the old one stays on screen, keeps its fill through a rebuild when the blockers didn't change, leaves a moving part out until it settles and refills at most twice a second, re-centres the same distance up and down, and a character whose clothing didn't change isn't re-dressed. The same playtest now draws at 57 fps (another large game: 27 to 45 fps), with the same RAM (@chteau)
- **Local Run: a replay frame hashes its values from their bits.** Every value of every changed property was formatted as debug text to hash a frame. Numbers, vectors, colours and CFrames now hash from their raw bits, with the same rules as before (every NaN alike, 0 and -0 apart). Recordings made by older builds are refused, because their hashes no longer match (@chteau)
- **Local Run: assets landing in a large game cost less.** Each batch of arriving assets planned every screen and in-world GUI again, re-joined every mesh, and looked up each wanted asset in a list. Only the BillboardGuis and SurfaceGuis that changed are planned again, the mesh join runs only when a mesh or texture actually landed, and wanted assets live in a set. With the sky lighting fix above, the heaviest game tried plays at 53 fps instead of 38, its frame drawn in 1.6 ms instead of 5.2 (@chteau)
- **Rendering: the lowest quality level is a real low-end mode.** Quality 1 now draws the 3D view at half resolution and scales it up (the screen GUI stays sharp at full size), with sky lighting that edits no longer refill, no glass refraction, flat materials (no normal maps, one texture lookup), and at most 8 local lights, and the automatic quality drops four levels at a time while frames take over twice their budget, and only climbs out of quality 1 with room for four times the pixels. On a slow software GPU a large game went from 8 fps at quality 1 to 30 fps, reached in 14 steps instead of 20 (@chteau)
- **Moving, recolouring or resizing a part fires the properties that follow from it.** A script's `CFrame`, `Position` or `Orientation` write (or a part's `PivotTo`) fired `Changed` for `CFrame` only, so `GetPropertyChangedSignal("Position")` never ran for a move; a `Color` write didn't fire `BrickColor`, nor a `Size` write `Mass`. They fire the same names as in Studio now: a move `AssemblyCenterOfMass`, `CFrame`, `Orientation`, `Position` and `Rotation`, a colour `BrickColor` and `Color`, a size `AssemblyMass`, `Mass` and `Size`. A part moved by its model's `PivotTo` still fires `CFrame` only, like Roblox (@chteau)
- **`SetAttribute` fires `AttributeChanged` for the attribute it changed only.** Setting one attribute fired `AttributeChanged` (and `GetAttributeChangedSignal`) for every attribute on the instance, and removing one fired nothing. Only the changed name fires now, a removal included, like Roblox (@chteau)
- **Local Run: `FireClient` from `PlayerAdded` reaches the client.** A remote fired to a player in `PlayerAdded` went out with the client's first frame, which only carried the place, so it was lost. It arrives after the place now and waits in the remote's queue until a client script connects, in order, like Roblox (@chteau)
- **Local Run: the client's `CharacterAdded` comes before the character's insides.** On the client, `CharacterAdded` ran once the whole character had arrived, so `character.Humanoid` without `WaitForChild` worked in Local Run and errored in Roblox. The handler now gets the model parented to Workspace with its Humanoid and parts still on the way, as Studio shows (@chteau)
- **Local Run: a `Motor6D.C0` set in `RenderStepped` holds on an animated rig.** An IK script setting an arm's `C0` (and `Transform`) every `RenderStepped` on a character playing a looped animation drew the arms and torso off by about 0.1 rad, sometimes most of a stud, and right on target once the animation stopped. We laid the rig out from its joints during physics, before the render step, so the frame you saw had last frame's `C0`, and the view posed the joints again from the script's `Transform` instead of the animator's. Roblox animates after `RenderStepped` and then draws, so the `C0` a script sets there holds and its `Transform` gets overwritten by the animator. Now we do that too: after the render step the animators' pose goes back on and the rig is laid out again, so a part sits at `Part0 * C0 * Transform * C1:Inverse()` in the frame you see. (@chteau)
- **Local Run: `CreateHumanoidModelFromDescription` yields, and a crowd in a few looks builds each look once.** It built the character right on the calling thread, about 50 ms a call, stalling the server frame every time a script spawned an NPC. It yields now, as Roblox's does, and the last 16 looks built are kept, so more NPCs in the same look are a copy (@chteau)
- **`screen_capture` doesn't lose the viewport for good anymore.** A tester held the right mouse button in a first-person Local Run through MCP and kept capturing, and halfway through the viewport "closed": every capture after that said "the viewport is closed", in Edit mode too and after restarting the playtest, until the editor restarted. The viewport draws on its own thread, and any panic in a frame ended that thread for good, with nothing to start it again. Now a panic mid-frame rebuilds the scene from the place and drawing goes on (the capture caught in it says to call `screen_capture` again), and if the thread is gone anyway, the next `screen_capture` starts a new one. (@chteau)
- **Local Run: `AbsoluteSize` and `AbsolutePosition` follow `UIScale`.** The GUI drew a `UIScale`d frame at its scaled size, but scripts read it unscaled: a frame sized 1/0.6 of its screen under a 0.6 scale read 1763x708 instead of 1058x425, and a 236x64 child 236x64 instead of 141.6x38.4, so clicks aimed by those numbers (MCP `user_mouse_input` on an instance) landed off target. The engine lays a scaled subtree out the way the renderer does now (@chteau)
- **Local Run: attributes a LocalScript sets stay.** A server changing any attribute on an instance replaced the client's whole set with its own, so an attribute a client script set on its character or player read back nil a moment later. Attributes reach the client one at a time now, like Roblox: only what the server changed (@chteau)
- **Local Run: a character that lost its parts keeps its Humanoid state.** With `RequiresNeck` off, Roblox lets a character live on with no parts left (it doesn't die and doesn't respawn until `LoadCharacter`), and `GetState()` keeps reading what it was doing, Running or Physics. Ours read None. Measured in Studio 0.751 (@chteau)
- **`CreateEditableImageAsync` and `CreateEditableMeshAsync` say `AssetNotFound` for a model id.** Given the id of a Model or a Decal instead of an image or a mesh, Roblox answers `AssetNotFound`, as it looks the asset up by the type it wants. Ours said `Failed to load texture` or `Failed to load mesh` (@chteau)
- **`GetPivot` and `PivotTo` work on every Model.** A model a script made with nothing in it, one whose parts were all destroyed, and a destroyed one said `GetPivot is not a valid member of Model`. They read and move their pivot now, at the origin when there's nothing to take it from, like Roblox (@chteau)
- **Local Run: NPCs in a group that doesn't collide with itself walk through each other.** A Humanoid's floor sensor stood it on any part under its root, even one its root can't collide with, so two NPCs in a non-colliding collision group stood on each other's heads, and a pair walking through each other launched (one up to y 360, the other through the floor). Its floor and step sensors now only see what its root can collide with, like Roblox (@chteau)
- **Local Run: with deferred signals, `CharacterAdded` sees the character on its spawn.** Under `Workspace.SignalBehavior` Deferred, Roblox runs `CharacterAdded` once the character is in Workspace on its SpawnLocation, so a `PivotTo` there sticks; ours ran it before the spawn moved the character, which then undid the pivot. Measured in Studio 0.751 on the first spawn and on `LoadCharacter`; Immediate still runs it first, like Roblox (@chteau)
- **`ui_check` draws your images and `ViewportFrame`s, at a size you can read.** It drew a screen right after building its viewer, before any asset had landed, so uploaded `rbxassetid://` icons on `ImageLabel`s and `ImageButton`s came out blank and a `ViewportFrame`'s parts lost their materials and textures. Then it squeezed every device into a 300 px tall cell and shrank the whole sheet to 1280 wide, so four devices came back as a 1280x187 strip you couldn't read text on. Now it waits for the screen's assets (the same cache-then-download path the editor's GUI uses, up to 30 s, and it says which ones didn't load), lays the sheet out two devices a row, each at its own resolution (desktop and TV at 1568x882, the most an assistant reads unscaled), and `per_device=true` answers one image per device instead. A sheet past 8000 px a side or 5 MB goes out a device at a time on its own. (@chteau)
- **`TextureID` and `TextureContent` are one property.** A script writing `MeshPart.TextureID` left `TextureContent` on the old id, and the same for every asset id with a `Content` twin (`Decal.Texture`, `Sound.SoundId` and `AudioContent`, …). A write to either now reads back through the other, like Roblox (@chteau)
- **Local Run: labels size to their text and report `TextBounds`.** `TextBounds` stayed 0,0 and `TextFits` false, and an `AutomaticSize` label stayed 0x0, so everything after it in a `UIListLayout` sat too high (a wrapped label 20 px up, the next one 110 px) and code sizing a frame by `TextBounds` got nothing. Scripts now read the text as the renderer draws it, wrapping, `TextScaled`, padding and `UIScale` included; Studio gives "Hello World" in Source Sans at 20 as 82x20, ours is 80x20 for now, every other face we checked is within a pixel (@chteau)
- **Local Run: `AbsoluteContentSize` and `AutomaticCanvasSize` work.** `UIListLayout` and `UIGridLayout` always said `AbsoluteContentSize` 0,0, and `ScrollingFrame.AutomaticCanvasSize` did nothing, so the usual scrolling list (canvas set from the layout, or left automatic) couldn't scroll. Both are worked out with the layout now, in screen pixels under a `UIScale` like Studio, and `AbsoluteCanvasSize` holds the content plus the frame's padding. `CanvasSize`'s scale now counts against the frame's parent, as in Studio (@chteau)
- **A dynamic head on an R6 rig, or saved from one, draws solid again.** An R6 head is a `Part` with a `SpecialMesh`, and its face image is clear everywhere but the eyes and mouth. We kept that image's alpha on an opaque part, so in the editor the skin turned to glass, and the classic `face` decal Roblox leaves under a dynamic head was drawn over the new face as a black smear (#631). Measured in Studio 0.751: on an R6 rig's `Head` the image now lies over the head's colour and a `NoFace` mesh hides the `face` decal, out of the rig the head is opaque in the image's own colour, and only a see-through part keeps the alpha (@chteau)

## v0.4.2

- **Big places with cars and lights keep up in Local Run.** A city of 100k parts with a car spawner ran its server at 0.2 to 7 Heartbeats a second in the editor. Every weld, constraint or attachment a script touched rebuilt the whole physics world, `CollectionService:GetTagged` walked every instance in the place each call, the raycast index re-indexed every part whenever one came or went, streaming re-measured every part the client already had each frame, and the viewport re-read every light in the place whenever a car's headlights moved. Each now redoes only what changed: welds and constraints rebuild just the assemblies they touch, tags are indexed, the raycast tree updates leaf by leaf, and moved lights are read off the parts that hold them.
- **Local Run: characters with limbs on their own joints stay on the floor.** Turn an R15's waist into an AnimationConstraint (an active ragdoll does) and the UpperTorso becomes its own assembly sitting around the HumanoidRootPart. Our floor sensor started inside it, took it for the floor and pushed the root up, so the character shot into the sky at about 93 studs/s while Running. Roblox's floor rays go through a part they start inside, so now ours do too for the character's own parts, and it stands still at the same height as in Roblox. Same for a head on its own joint. Legs on AnimationConstraints that you make collide again still climb, but that's what Roblox does too (it climbs at 43 studs/s), I checked on a real server.
- **Local Run: AlignOrientation and impulses turn a character.** The Humanoid held its root's facing itself every substep, so an AlignOrientation on a HumanoidRootPart got it to half a degree of a 60 degree target and `ApplyAngularImpulse` on it did nothing. Now a character that isn't turning itself faces wherever it was turned: the AlignOrientation reaches 60 degrees on the same curve as Roblox (43, 57.5, 60 after 0.5, 1, 2 s) and an impulse spins it a bit before the Humanoid stops it, like in Roblox.
- **Local Run: `ApplyImpulse` and `ApplyAngularImpulse` from the server work on parts a player owns automatically.** A loose part next to your character belongs to your client, and the server's impulses on it got dropped, so a server script spinning or launching it did nothing. Roblox hands those to the owning client, so we do now too (same spin as Roblox, 5 rad/s for 20 on a 2x2x2 block). A part you gave a player with `SetNetworkOwner` still ignores the server's impulses, which is also what Roblox does.
- **Local Run: vehicles with seated characters drive like Roblox.** A Humanoid welded into a vehicle still tried to stand and walk, so it dragged on the whole car: a character on a seat a script welded it to only got carried half as far sideways as the seat went. A Humanoid whose root is welded into an assembly with a Seat or VehicleSeat in it is just mass in the car now, no standing, walking or turning, whatever made the weld. Network ownership is per assembly now too, like Roblox: an assembly goes to its root part's owner, so an NPC the server owns that gets welded into a car a player owns joins the car and the player. Before, the NPC kept the server as its owner, the server threw away the client's updates for it and it stayed behind while the car drove off. And jumping out of a seat on your own client frees the seat on the server, `SeatWeld`, `Occupant` and `Sit`, so a server script waiting on `Occupant` hears you leave.
- **`ui_check` works on places with lots of `SurfaceGui`s.** It failed every time with "the GPU never finished the frame: Tried to wait using a submission index..." on a tester's place. The real problem was memory: to draw one `ScreenGui` it built a whole viewer of the place, and that baked every `SurfaceGui` in the world into its own texture, on top of the ones the viewport already holds. 765 signs at 800x600 is about 1.4 GB more, the GPU ran out, the canvas it draws into never got made and every readback after that was invalid. Now it checks your screens against a copy of the place with nothing in `Workspace` but cameras, so the signs cost nothing and both runs in a row give you the contact sheet.
- **`LinearVelocity` holds a line or a plane, with per-axis force limits.** Local Run only ever read `VectorVelocity` and `MaxForce`, so a `LinearVelocity` set to `Line` or `Plane` mode held the part still on every axis instead of pushing it, and `PerAxis` limits were ignored. Now `VelocityConstraintMode` Line, Plane and Vector all work, along with `LineDirection`, `LineVelocity`, `PlaneVelocity`, the tangent axes (or the attachment's `Axis` and `SecondaryAxis` when it's relative to one), `ForceLimitsEnabled`, `ForceLimitMode` with `MaxAxesForce` and `MaxPlanarAxesForce`, and `RelativeTo` `Attachment1` with its reaction force. Directions the mode leaves out stay free, so a part held on a line still falls. I checked the numbers against real Studio: same speeds, same ramp under each cap, a line along `MaxForce` even in `PerAxis` mode, and a slanted secondary tangent taken square to the primary one.
- **A velocity a script gives a part survives the part changing hands.** When a server script made a part and set its `AssemblyLinearVelocity` or `AssemblyAngularVelocity` near a player, the part went to that player's client a couple of frames later, and the server sent it "at rest" on the way out, so the client started it from zero: the spin and the push were just gone, and the server then read back whatever the client did with it. Now the part carries on at the velocity it had, and a part a client takes over keeps Roblox's spin damping too.
- **Local Run keeps up in big places with lots of ProximityPrompts.** A city of about 100k anchored parts with a few thousand prompts in it ran the server at 4 to 10 Heartbeats a second, so game time crawled 6 to 14 times slower than real time (`task.wait(0.5)` took 3 seconds), even with every game script off. It wasn't the anchored parts: each client frame, our ProximityPrompt code checked every prompt in the workspace from Luau, a handful of engine calls each, and the server steps on the same thread. Now the engine cuts the list down to the prompts that could be in reach before the Luau looks, and that place runs at 60 Hz in real time again. Same fix for AI assistants on MCP: the server's whole tree was copied for them every frame, now it's copied once and then kept up to date with what changed.
- **Local Run keeps up on huge maps.** A place with a 107k-part city ran at about 20 fps in Local Run, and taking the city out brought it back to 58. I rebuilt that case (a generated 107k-part city, `examples/city_place.rs`) and profiled it: the GPU side was fine, parts were already instanced by shape, so it was never one draw per part. Three things on the CPU were. Physics walked every assembly in the place several times a step, all 107k anchored ones included, on the server and the client both, which was most of the run's thread (22 ms a frame). Now it only walks the ones that can move, so anchored parts cost a step nothing. The sky light grid (what keeps rooms dark) was refilled on the frame's own thread every time something moved near the camera, and in a playtest your own character always does, so every eighth frame took 40 to 80 ms. Refills run on their own thread now, the walk is about twice as fast, and a part moving outside the grid doesn't refill it at all. And with the MCP server on, the editor copied both whole DataModels every frame for the assistant tools even with no assistant connected; now only while one is. On this RTX 4070 the headless Local Run frame went from 14 to 19 ms average (60 to 83 ms worst) down to 8 to 10 ms (12 to 20 ms worst), and the run's thread from 22 ms a frame to about 2.5. Edits in the viewport stopped hitching too: the slowest of an edit's frames went from about 50 ms to 15. Nothing looks different, the grid's output is pinned byte for byte by a test.
- **Building avatars works from a server Script's first line.** `Players:CreateHumanoidModelFromDescription` (and `GetHumanoidDescriptionFromUserId`, `ApplyDescription` and the rest) threw "Avatars are not available offline" if a server Script called it right as Local Run started, then worked a moment later, so you needed a retry loop. The run handed its avatars over only after the server's scripts had already started. Now they're in before any script runs. Run (no player) gets them too, before it had none at all, so those calls always failed there.
- **Your dynamic head's face moves in Local Run.** An avatar with a dynamic head kept a frozen face: `FaceControls` changed (blinks, looks, the mood) but the head never moved, you only saw the mouth painted on it. We downloaded the head the plain way, and Roblox hands that out as a `SpecialMesh` on a static mesh with no face rig. Studio asks for the `MeshPart` version instead, the one with the FACS mesh, and so do we now (cached on its own, and offline packs keep its meshes). I checked in Studio 0.751: with `JawDrop` at 1 the `SpecialMesh` mesh doesn't move, the `MeshPart` one opens its mouth. Also like Studio, a classic face isn't put on a dynamic head anymore (an R15 character with the Smile face has no `Decal`, R6 still wears it), and the signed-out noob doesn't get a face decal on top of its dynamic head. Server writes to `FaceControls` still don't reach clients: the API dump tags every channel `NotReplicated`, and Studio does the same.
- **Screenshots from `screen_capture` have their colours back.** 0.4.1 started reading the viewport's frames in the channel order the window wants, and captures came off that same stream, so every `screen_capture` (and every template thumbnail you saved) had red and blue swapped: a yellow sky, a brown road, blue skin. The window itself was fine. Captures are read in their own order again, and a test holds a red part red while the viewport streams.
- **A place with hundreds of signs draws again, and takes a lot less VRAM.** Every `SurfaceGui` got baked into its own texture at its full `CanvasSize`, so a tester's place with 765 street signs (800x600 canvases each) asked for 1.4 GB of video memory just for signs. On a GPU that was already busy that ran out, and then it got worse: the out-of-memory left a pile of follow-up errors behind, we read those as "the shaders don't build on this GPU", and the viewport drew nothing at all. Now a canvas is baked no denser than 100 texels per stud of the face it sits on (never above its own size, the tree still lays out at full size), copies of the same sign share one texture, and all of them together stay under 256 MB, biggest cut first (less when the GPU had to step down). That place went from 2121 MB to 659 MB on the GPU, signs at 1400 MB down to 73 MB in 87 textures, and a sign up close looks the same. And running out of memory is read as running out of memory again: it steps quality down instead of giving up.
- **`ImageLabel.IsLoaded` works, and decal ids act like they do in Roblox.** `IsLoaded` on an `ImageLabel` or `ImageButton` was never written, so it stayed false forever, even for images that showed up fine. Now it turns true once the image is downloaded and decodes, and right away after a `ContentProvider:PreloadAsync`. I also checked decal ids in a real client: an `ImageLabel` given a decal id (what you get uploading a decal, not the image inside it) draws nothing, `IsLoaded` stays false and `PreloadAsync` fails with "Asset type does not match requested type". Studio only swaps a decal id for its image when you type it in the Properties panel, a script setting `Image` gets no such help. We used to follow the decal to its image anyway, so those icons showed here and stayed blank on Roblox. Now they're blank here too, so what you see is what players get: use the image id (the asset inside the decal) instead. A download that isn't an image no longer lands in the asset cache either.

## v0.4.1

- **Assistants build better: helpers, a build checker and `ui_check`.** Builds an assistant made over MCP kept coming out with floating bits, gaps, z-fighting faces, doors you can't walk through and tables on two legs, because it placed every part by hand and only looked at one screenshot. The Command Bar (and so `execute_luau`) now has `rbxnative.build`: parts snapped to a grid, `placeOn` to sit things on a face, walls with doors and windows cut in, stairs, roofs with a ridge cap, `room` for a whole closed room in one call, `legs` for a leg under every corner, `trim` around openings, `fence`, and `views` for five camera angles to look from. `rbxnative.check.build` then goes over what was made and names each problem with the part's path: floating, unbalanced, z-fighting, hairline gaps, buried duplicates, parts too thin to see from afar, off-grid sizes, unanchored parts, invisible colliders, doors too low for a character, part budgets. For UI there's a new `ui_check` tool that draws every ScreenGui on a phone (with its notch), a tablet, a desktop and a TV, sends back the contact sheet, and lists buttons too small to tap, anything off screen or under the notch, text too small to read on that device, overlapping buttons, and text that won't fit once it's translated. The building, UI and icon skills now use all of this: a build isn't done until the checker's clean, UI starts as an HTML mock you approve first, and interface icons come from one open icon set instead of being drawn from scratch. There's also a new `ui-art-direction` skill that comes before any screen: look at real game UI first, write the game's identity down (who plays, its personality, what each colour is for, how things move), find the one shape or material from the game's own world that the whole UI repeats, mock it, measure it against numbers taken from professional Roblox UIs, and show an identity board before building. It carries three worked examples, a loud pet shop, an industrial arena store and a quiet village menu. The icon skill got the same treatment: icons and UI illustrations (pets, banners, clouds) are now painted in layers inside one silhouette with proper tone ramps, depth and material highlights instead of being assembled from circles, each family follows one written spec, every icon is fitted to the same size with a clear margin, outline weight is set from the size it's shown at, and a set gets a review sheet at 32, 48 and 64 px before it goes in. On top of the helpers there's a detail kit for things that make a build read like an experienced builder made it (masonry, timber framing, dressed windows and doors, shingles, lanterns, railings, faceted trees, bushes and rocks, props, sci-fi greebles), all varied a little from a seed so the same script builds the same scene, and the checker flags big plain faces and ball-shaped placeholders too. A new `insert_rig` tool drops in the Rig Builder's dummy as a real character (Humanoid, joints, `Animate`, a face) so NPCs aren't built out of parts anymore, and a new `build-world-feel` skill covers making a place feel lived in: the story first, wear and marks people leave, warm light, ambient life, and walking it at eye level.
- **`UIScale` scales everything under it, like Studio.** We only multiplied the scaled frame's own size, so whatever was inside kept its full size: an Offset-sized button in a frame with a `UIScale` of 0.5 stuck out of it at full size, with full-size text. That breaks the usual responsive setup, one root frame authored at 1280x720 with a `UIScale` fitting it to the screen. Now the whole subtree is laid out at the unscaled size and then scaled from the frame's corner, so positions, sizes, `UIPadding`, `TextSize`, `UIStroke`, `UICorner`, shadows and gradients all scale with it, and nested `UIScale`s multiply. I built the same three panels (scales 1, 0.5 and 1.25) in Studio 0.751 and printed every `AbsolutePosition` and `AbsoluteSize` from its Command Bar: ours come out the same, to the half pixel. The UI editor also writes the right offsets now when you move, resize, draw or group things inside a scaled frame, it used to write screen pixels as offsets.
- **MCP: a 3D modeling skill.** Assistants making a mesh in Blender for Roblox can pull `build-3d-modeling` now. It's what I learned rebuilding a low-poly dragon, a griffin and a marble bust from AI art sheets until they matched, then rigging, animating and exporting them: check the sheet's views agree before modeling (AI sheets often don't, and no model can match them all, so ask which view wins), measure against the sheet in flat colour classes instead of eyeballing, fit a parametric template with a solver instead of by hand, keep a view the fit never saw, read the sheet and the model side by side on a grid, use parts that are edge-on in one view when two views disagree, keep low-poly facets big and clean, walk legs on IK, and Roblox's export limits and checks. It also says to ask before installing anything and to stay light on low-end machines.
- **Brows, beards and hair follow a dynamic head's face.** Layered clothing on a head was fitted once to the head at rest and then moved with the head as one block, so a talking avatar's eyebrows stayed flat and a beard went through an open jaw. Now what a garment gives the head follows the head's own face bones: each vertex takes the bones of the head vertices nearest it, once at load, and after that the GPU poses the garment with the same matrices as the face. Roblox does it with skinning too (its automatic skinning transfer), and Studio 0.751 moves catalog brows with the face whatever their `AutoSkin` says, even when their own skin names another head's bones, so ours does the same. A garment skinned to this head's face bones follows them as authored, and `AutoSkin` on `EnabledOverride` swaps its skin for the body's. The other way to do it, bending the head's cage every frame and fitting the garment again, costs about 11 ms per garment per frame here, so that was out. Measured on 12 dressed dynamic heads all talking in Local Run: same memory (707 MB before, 706 after), same frame rate, about 1 ms more per garment at load. The shapes aren't pixel-equal to Studio's, Roblox doesn't publish its weights. While checking the face rules on clients against Studio I found three we had wrong: `FaceControls` channels never replicate (a server script's write isn't seen by clients), a track only owns the channels it keys while it plays (the rest hold what a script or the last track left, also after everything stopped), and a `Priority` set right after `LoadAnimation` was lost once the clip arrived, so face tracks at different priorities blended like equals. All three match Studio now, with the layering cases (two priorities, equal priority with different weights, a higher track keying only some channels) in the `DynamicHeads` conformance test.
- **Dynamic heads come alive.** Faces were frozen: an avatar with a dynamic head never blinked or smiled in Local Run, because nothing ever wrote the Animator's face channels into the head's `FaceControls`, and the avatar import threw the mood away. Now the mood goes into the `Animate` script like Roblox does it (the stock smile when the avatar has none), `Animate` plays it, and every face curve or `NumberPose` a track keys (moods, emotes with faces, your own face animations, `KeyframeSequence` or `CurveAnimation`) blends into `FaceControls` with the same priority and weight rules as the joints, so the head blinks, looks around and smiles. I checked the rules against Studio 0.751 with a new conformance test, and a few are surprising: only clients pose the face (the server's Animator never touches `FaceControls`, server scripts only read what scripts wrote), a smile at half weight reads 0.5 whatever the channel held before, and a playing track owns the channels it keys, so a script's write there is gone the next frame. The channels no track keys are still yours to script, and those writes show live. `Changed` doesn't fire for the Animator's writes, same as Roblox. The Animation Editor also shows the clip's face on the rig while you play or scrub now, and puts it back when you leave.
- **`ChangeHistoryService` works from the Command Bar and MCP, and numbers print like Studio.** `GetCanUndo`, `GetCanRedo` and `IsRecordingInProgress` gave nil and warned "isn't simulated by Local Run yet" there, even while editing. Now they answer like Studio 0.751: the undo and redo steps' names (`true, "Command Bar Run"`) or `false`, and `IsRecordingInProgress()` is true while the run hasn't yielded yet, since every run is a recording (a nested `TryBeginRecording` gives nil). `tostring` printed float32s short, `UDim2.new(0.1, 0, 0, 0)` read `{0.1, 0}, {0, 0}` where Studio says `{0.100000001, 0}, {0, 0}`. UDim, UDim2, Vector2, CFrame, Rect, Ray, PathWaypoint and curve keys print 9 digits now (and `INF`/`NAN`), Vector3 prints each part like a Luau number (`0.10000000149011612`), Color3 and TweenInfo keep 6 digits like the sequences, and Region3 prints its CFrame and size instead of just "Region3". `PathWaypoint` also reads `{x, y, z}, Walk, label` like Studio, and `Rect.new` puts the smaller corner first.
- **Terrain's script methods work in Edit: Command Bar, plugins and MCP.** `workspace.Terrain:FillBlock`, `FillBall`, `FillRegion`, `WriteVoxels`, `ReadVoxels`, `ReplaceMaterial`, `CountCells`, `Clear` and the rest just gave nil outside Local Run, so terrain generator plugins and scripts did nothing at all. Now Edit runs the same voxel code as Local Run, right on the place's terrain: the viewport updates, one Command Bar run (or plugin recording) is one undo step like in Studio, it saves in both `.rbxl` and `.rbxlx`, and the Terrain Editor brushes keep working on top of it. I checked every method against Studio 0.751's Command Bar and matched what it does: off-grid regions round toward zero instead of erroring, the 4194304-voxel limit on the voxel-array methods, materials terrain doesn't have land as Grass, water in `WriteVoxels` goes into the cell's liquid instead of wiping the solid, the `SolidMaterialIndex` channel, `CopyRegion`/`PasteRegion` keep water, and the errors are worded like Studio's. `CountCells` stays an exact count (Studio's is a rough one), and material slots plus the old `GetCell`/`SetCells` aren't in yet.
- **Luau 0.751.** Scripts in Play, plugins and the Command Bar run on the same Luau as live Roblox again (Studio 0.751). The part you'll notice: `buffer.readvectorf32x2`, `readvectorf32x3`, `writevectorf32x2` and `writevectorf32x3` work, since live Roblox turned that library on, and like in Roblox they read back a `Vector3` (z is 0 for the x2 ones) and write one, a `vector` works too. The rest is under the hood: `coroutine.resume` copes better with a thread left in a bad state, and a pile of compiler and native code fixes. I also refreshed the Luau flags we turn on from Studio's live settings, so they match what Roblox has on today.
- **Places Studio 0.751 saved read right in scripts, and our saves keep what you changed.** I opened the same place side by side in Studio and here and dumped every property from both Command Bars. A few things came out different. Attributes holding a `CFrame`, `UDim`, `UDim2`, `NumberRange`, `NumberSequence`, `ColorSequence`, `Rect` or `Font` read as nil and `GetAttributes` skipped them, and setting one quietly did nothing, in the Command Bar, plugins and Local Run. They all work now. Studio 0.751 saves a `UICorner` as its four corners, so `CornerRadius` read 8 on every file it saved, it reads the top-left one now and a write sets all four. `ScreenGui.IgnoreGuiInset` is saved as `ScreenInsets` and `WeldConstraint.Enabled` as `State`, both read wrong and a write from a script didn't stick once saved. Same for `Model.WorldPivot`: it read the origin on a saved place, and a pivot moved here (by a script, the move tool or Scale) was written under a name Studio never loads, so the place opened in Studio with the old pivot. It's saved as `WorldPivotData` now, like Studio does. A `WeldConstraint` turned off in Studio also welded anyway in Local Run. And `GuiObject.Transparency` reads and writes `BackgroundTransparency`, and a `Font` prints like Studio (`Font { Family = ..., Weight = Bold, Style = Normal }`). `MaterialService:GetMaterialVariant` also always gave nil, it finds the variant under the service now.
- **Team Create joins with Studio 0.751's handshake.** I recorded a real Studio 0.751 join and added its values to `builds.json`. Two new synced flags, the rest is the same shape as 0.750. Editors pick it up from `dev` next time they join, no update needed.
- **The editor holds a lot less memory on Linux, and gives it back when you close a place.** Most of what the editor kept wasn't in use: glibc's allocator gives every busy thread its own pool, up to eight per core, and only hands memory back from the top of each one. Playing a big map held about 860 MB with 360 MB of it actually live, and closing the place only gave back 7 MB. Now the threads share two pools, and the freed memory goes back to the system once a place has opened, after a run stops and after a place closes. A Play on that big map sits at 700 MB instead of 860 and stops creeping up over the run, a Baseplate Play at 545 MB instead of 640, and closing a place drops it to 350 MB instead of 460. Frame times didn't move. Two smaller ones: every rig playing the same animation now shares one copy of it instead of each holding its own twice over, and the copy of the place a run keeps for its recording stays compressed until you save it (that was 32 MB on a big map).
- **The 3D view and Local Run cost your machine less, most of all at 1440p and up.** Every frame the view draws on the GPU is read back and handed to the editor's window as an image, 14 MB a frame at 1440p, and the editor's own thread went over all of it three times: swapping red and blue, copying it into a buffer of its own, then into the GPU's upload memory. On Linux it also made and threw away a whole-frame texture every time. Now the render thread reads frames back already in the window's colour order, into the buffer of a frame the window is done with, and a frame that came out the same as the last one isn't sent at all. On Linux the window keeps the texture and uploads straight from the image. That's the editor thread's share of each frame down from 4.4 to 1.7 ms at 1080p and from 7.5 to 3.6 ms at 1440p on a small place. Physics also ran its parallel parts on one thread per core, and those threads spun between every small piece of work: on a 16-thread CPU they burned more CPU than the game itself and made a step slower, not faster. They get half your cores now, four at most: a place full of loose props steps as fast as before on a third of the CPU, and a big map's step went from 1.0 to 0.6 ms. And a run that adds or removes instances rebuilds the Explorer about a fifth faster on a big place.
- **Lights show at every quality level, and rooms are dark inside.** On a big place the Automatic quality drops low, and down there we drew no PointLight, SpotLight or SurfaceLight at all (levels 1-2) or only the first 8 in the file (3-4), not the ones near you. That's why a lamp in a 74k-part city did nothing. Studio shows every light at level 1 too, so every level keeps at least 32 now, picked nearest the camera as it moves. Indoors we lit everything like it was outside: full `OutdoorAmbient`, the sky's blue light and sky reflections on every wall, and the sun on the floor whenever the level had no shadow map. We have a sky grid now like Roblox's: 4-stud voxels around the camera saying how much sky and sun each spot sees, built from the parts. A closed room gets `Ambient` and its own lights, `OutdoorAmbient` and the sky fade out past the walls and the sun stays out even with no shadow map. I checked it against Studio 0.751 with a 40x40x15 room of 1-stud walls: middle of the floor and the ceiling go dark, a band along the walls still gets some light through them, like in Studio.
- **`SerializationService:SerializeInstancesAsync` and `DeserializeInstancesAsync` work in plugins and the Command Bar.** They said "is not a valid member", so exporters and backup plugins that save instances to a buffer just broke. Now they work like Studio 0.751: you get a binary `.rbxm` buffer, Studio's buffers load here and ours load in Studio, with attributes, tags, script source and references between the saved instances kept (a reference to anything left out comes back nil). Same rules too: a listed instance is saved once, never again under a listed parent, non-`Archivable` ones are left out, a list of only services is refused, and reading gives back parentless copies, skipping services and classes it doesn't know. Every error message is Studio's. Game scripts can't call them, same as Studio. Small fix on the way: `.rbxmx` items with no `referent` load now, Studio loads those.
- **MCP: uploads stop failing on a stale token, `script_read` ranges work, `import_model` waits for the real result.** After the editor sat for a while, the first `upload_image` or `import_model` failed every file with "Roblox refused it (403): XSRF token invalid" and the same call right after worked. Roblox hands a new token with that 403, but our streamed uploads couldn't send their body twice, and uploads running side by side didn't retry once the first one stored the token. Every signed call now retries once with the new one, uploads included. `script_read` with `should_read_entire_file=false` said it needed both line numbers when you gave them, because some clients send them as `2.0` or `"2"`, both work now (and `"false"` too). And `import_model` (plus `upload_image`) gave up at 30 s while the import kept going and landed anyway. The editor now tells the MCP bridge it's still working, so the call waits for what actually happened.
- **Local Run: ball sockets, hinges and AnimationConstraints move like Roblox, so active ragdolls work.** A bar on a BallSocketConstraint flush against a block barely moved (it dropped 0.07 stud where Roblox's swings down 1.3), a free hinge did the same, and anything turning a ball-socketed part (AlignOrientation, AngularVelocity) only got it 3 degrees. The two parts of a socket or a hinge were colliding with each other right at the joint, so the joint was stuck like a weld. They don't collide with each other anymore, so the joint turns freely like Roblox's. That's what Roblox does too, and not just at the joint: a door goes through the part it's hinged to there, an arm swings into its torso, and a NoCollisionConstraint changes nothing. A door still stops against any other part, like its frame. AlignOrientation and AngularVelocity now go through the solver too, so they turn a part around its socket instead of fighting it (60 degrees in 15 frames, like Roblox). AnimationConstraint wasn't simulated at all, the part just fell: it now holds its part at `Attachment0 * Transform` (stiff within MaxForce/MaxTorque, rigid when `IsKinematic`), and the parts don't collide, so an R15 rig with AnimationConstraints and BallSocket limits stands instead of launching 190 studs up. BallSocket `UpperAngle` and twist limits work, a script writing a Motor6D's `Transform` poses the part, and a disabled Motor6D no longer follows the Animator. All checked against a real Roblox server with new conformance tests. Also, `CreateHumanoidModelFromDescription` dresses layered clothing set with `SetAccessories`.
- **`MaterialService` base material overrides work.** `SetBaseMaterialOverride` and `GetBaseMaterialOverride` said "isn't simulated by Local Run yet", even in the Command Bar. They work everywhere now, in the Command Bar, MCP's `execute_luau`, plugins and game scripts, the way Studio 0.751 does them: they read and write the service's `BrickName`, `WoodName` and friends, which is what the place saves, so a save and reopen keeps them. Any name goes in, even one no variant has or `""`, and a material without a `<Material>Name` (Air, Water, Neon, Glass) gives Studio's "is not supported" error. Scripts still can't touch `BrickName` itself, Studio says it's not a valid member too, and writing it from a script used to go through here. The 3D view only swaps in a variant whose `BaseMaterial` is the overridden material now (Studio ignores a Brick variant set on Wood), finds it in a folder under the service too, and a part naming a variant that isn't there falls back to the override. `Lighting.Technology` stays off limits on purpose: I checked real Studio 0.751 and the Command Bar, plugins, Scripts and LocalScripts all get the same `lacking capability RobloxScript`, it's only set from the Properties panel now. What did differ: a game script setting `LightingStyle` or `PrioritizeLightingQuality` gets refused in Studio (plugins only), and ours let it through.
- **Local Run is a lot smoother, small places included.** Three things held it back, none of them about the map's size. Every character's animations were re-sorted and re-searched from scratch every frame, which was most of a small place's frame: a game with one player couldn't even keep the clock at 60 steps a second. Each track now keeps its keys per joint, so that's 6.6 ms down to under 1 ms a frame. The frame loop slept a fixed 8 ms on top of the step and the editor's draw, so frames came out at whatever was left, often 10 to 20 a second. It now asks for the next step while the editor draws and sleeps only until the next frame is due. And every frame laid out every dock again: any text field (the Explorer's search, the Command Bar) quietly told the window "I changed" while drawing, so no dock was ever reused, while editing too. Those don't count anymore, and during a run the docks catch up 10 times a second unless something printed, the tree changed or the selection changed, which still shows right away.
- **Lamps light the whole room again, back faces included.** A white box next to a PointLight had its faces turned away from the lamp come out black here (one went green from a SurfaceLight), and in Studio they're lit, just dimmer. Roblox keeps lights in its voxel grid under every Technology but Future, and that grid doesn't care which way a face points. So voxel-lit lights reach every face now, a face turned away from the lamp gets about half, and walls still hold the light back (each light's share is spread through the same 4-stud grid the sky uses, only redone when a light or a part changes). A SurfaceLight lights the wall it's on too. Future only lights per pixel from quality 13 up, like Studio: below that it's the voxel grid as well, where we used to draw it per pixel at every level. And under Future a lamp's own part doesn't shadow its light anymore, so the ceiling and the top of the box aren't black. Neon itself was fine, it was the dark room around it. I measured it all against Studio 0.751 at levels 1, 4, 10 and 21, ShadowMap and Future.

## v0.4.0

- **`LogService:GetLogHistory()` and the undo history work for plugins.** `GetLogHistory` always gave an empty table, in plugins, the Command Bar and Local Run. Now it's the real Output, like Studio 0.751: each line has `message`, `messageType` and a Unix `timestamp`, the newest 512 are kept, `ClearOutput` empties it, and a Play server or client has its own. `MessageOut` never fired in plugins and never fired for `print` in Local Run, it does for every line now, with the empty context table Studio passes third. `ChangeHistoryService:GetCanUndo()` and `GetCanRedo()` always said true, they follow the editor's undo stack now and give the step's name too (`true, "Move"` or just `false`). `OnUndo` and `OnRedo` fire with the step's name for Ctrl+Z, the menu and a plugin's `:Undo()`, and `OnRecordingStarted`/`OnRecordingFinished` fire for recordings and Command Bar runs with Studio's arguments. Cancelling a recording puts its edits back instead of keeping them.
- **MCP snapshots: try something, go back, try again.** Four new tools, `snapshot`, `restore`, `list_snapshots` and `delete_snapshot`, so an assistant can branch a session. While editing, a snapshot is the place and restoring it is one undo step. During a Local Run it's the running game: the server's and every client's DataModel, the local DataStores and test purchases, and the MemoryStores. So an assistant can snapshot, fire a remote or run Luau as the client, look at what happened, restore and try the next thing. Running Luau threads can't be saved, so a restore lays the trees and the stores back over the live game and re-runs nothing: instances keep their ids (one destroyed since comes back as the same object), scripts keep going and see it as normal changes, the clock keeps counting (MemoryStore items get back the time to live they had), and state a script only keeps in Luau stays like it is. The answer lists what went back and what didn't. It needs the same players in the game, and a run's snapshots go away when it stops.
- **Run your game's tests from a terminal or CI, on Local Run.** `rbxlua test place.rbxl tests/` finds every `*.test.luau` file in that folder (or takes the files you list), drops each one into a fresh Local Run session and runs it there: the server, its scripts, and with `--players 2` two players with their own clients. Time is simulated, so `task.wait`, `wait`, `task.delay` and Heartbeat skip ahead and a minute of retry backoff takes about 45 ms with no players (players cost more, their characters step every frame). `--seed` makes `math.random` and `Random.new()` repeat, `--repeat 20` runs everything on 20 seeds in a row and says which seeds a test failed on, `--jobs` runs sessions on several threads, `--timeout` caps each test in simulated seconds and `--json` gives a report for scripts. Tests also get `rbxnative.datastore` to break DataStores on purpose: `failNext("SetAsync", 2)` fails the next two calls with Roblox's own 502 message, `"throttle"` drops one with the 30x queue full error, and `throttleNext` makes one wait in the queue first. Local Run itself never gets it.
- **Plugins stop flooding the Output with "instance has been destroyed".** With UI Labs open, pressing Play filled the Output with `instance has been destroyed` from its Tween hook, and Tag Editor did the same from its TooltipView. Two things went wrong. Plugins kept running during Local Run against the game's copy of the place, where nothing they made exists. And anything a plugin held that left the place some other way than its own `Destroy` (an Explorer delete, an undo, Stop putting the place back) errored on every touch. I checked real Studio's Command Bar first: an instance you deleted in the Explorer or undid just has a nil Parent and works fine, and a destroyed one still reads and writes, only setting its Parent to something errors with `The Parent property of x is locked, current parent: NULL, new parent Workspace` (setting it to nil is fine, and `Clone` still works). Ours does all that now, in plugins, the Command Bar and Local Run scripts, and a destroyed instance is let go once no script holds it.
- **The 3D view works on OpenGL.** Old cards with no Vulkan, like the GeForce GT 630 in #575, only have OpenGL, and our renderer never ran there. On NVIDIA's driver the device didn't even open ("Parent device is lost"): wgpu asks for an OpenGL 3.3 context, NVIDIA hands back exactly 3.3, and that can't build the compute shaders wgpu checks indirect draws with. So our copy of wgpu-hal asks for 4.5 first now. After that every pipeline that reads the depth buffer failed, GLSL has no `textureLoad` for a depth texture, so on OpenGL those read it as a plain float texture, glass and force fields read a copy of it, the frame gets its sRGB encode from the last shader and SurfaceGui and CanvasGroup canvases go through a small convert pass, since GL can't view a texture as its non-sRGB twin. It also picks the NVIDIA card over llvmpipe now. Multisampling stays off on OpenGL (four samples gave a black frame), so edges are a bit rougher, but apart from those edges it matches Vulkan: on TestPlace and the lighting demo under 0.2% of pixels move by more than 8 out of 255, on NVIDIA's GL and on Mesa. It needs OpenGL 4.3.
- **Signing out brings the sign-in window back.** Settings › Account › Sign out only flipped the card to "Not signed in", and you had to find the Sign in button to get the code again. Now the sign-in window with the code and QR opens right away. Close it and you stay signed out.
- **Your Roblox headshot in Settings › Account and on Home.** Since the sign-in switch both cards said who you are but drew only the first letter of your name, nothing ever fetched the picture. They now ask Roblox for your round headshot once per run, the same one Team Create's collaborator list already shows, and keep the letter until it arrives or if it can't load.
- **Windows: the first click back on the editor after using a floating dock works.** Clicking into a torn-out dock (a plugin widget like VFX Editor) and then on the editor's File menu did nothing, you had to click twice. Coming back to the editor raised every floating dock and then the editor again, and on Windows that shuffle lands between the press and the release, so the click was lost. Windows and macOS already keep those docks above the editor on their own, so the raise only runs where a window manager might not.
- **A place keeps its camera, here and in Studio.** A file saved without a `Camera` opened on a view that circled the map and never stopped, `workspace.CurrentCamera` was nil, and saving it left it without one again. It opens now where Studio opens it, at a new camera's spot (0, 20, 20) looking down, standing still. And the camera we saved only had its `CFrame` right: Studio looks from the camera at its `Focus`, and ours stayed wherever it was before, so our saves opened in Studio facing another way. The `Focus` follows the view now.
- **Plugins keep working on your place during a Local Run.** While a run was showing, plugins were handed the running copy instead of the place you're editing. The two number their instances on their own, so what a plugin had made for itself was lost: UI Labs filled the Output with "instance has been destroyed", one line per frame, and an edit could land on the wrong instance. Plugins see the edited place the whole time now, with its own selection and undo, and what they change is there when the run stops.
- **`game:FindFirstChildOfClass` and `game:FindFirstChildWhichIsA` work.** They said "is not a valid member of game" in the Command Bar and in plugins, while every other instance had them. `game:FindFirstChildOfClass("VoiceChatService")` finds the service or gives nil now, like in Studio.
- **Plugin windows draw in the order the plugin asked for.** A plugin that sets `ZIndexBehavior` to `Sibling` on its widget, like most do, was drawn as `Global` anyway, so things meant to sit behind came out on top: VFX Editor's search box and buttons were filled with their own shadow, and UI Labs' dropdown was a black block. The widget keeps its setting now.
- **A new UIBlur has all its properties.** Inserting one only showed the rows you'd already changed, so there was no `Strength`, `Color`, `Transparency` or `Enabled` to set, and a script read `Enabled` as false while the blur was drawing. They're there now with Studio's defaults: on, Heavy, white, 0.
- **A recorded Local Run with your own avatar replays.** Replaying one stopped a second or two in with "diverged", every time the player wore a real avatar. The recording keeps the character as a binary model, and that format writes out a property at its default on every instance of a class as soon as one of them stores it, so the replayed character had a few more properties set than the one you played. A recorded run wears the character it saved now, so both start the same. The same happened with the Terrain of any place Studio saved lately, avatar or not: it carries a content map the recording can't keep, so the run starts without it too. And a slow frame, which makes the next step longer, wasn't in the recording at all; now it is. Recordings made before this still stop.
- **The DataStores window's toolbars wrap when it's narrow.** At the window's usual size the ordered store's Apply and New entry buttons slid under the side panel, and the "All scopes" switch stuck out of its column onto the next one (worse in French, the words are longer). They go to a second line now, same for the memory store toolbars.
- **A sign-in that comes late reaches the editor already open.** If you answered the Keychain prompt after the 5 seconds the launch waits, with a place open, you were signed in but the editor never heard: Settings › Account said Not signed in, with no way to sign out, until you restarted. Same when you signed in from Home with an editor already open. It follows the sign-in now.
- **The Server Authority visualizer fits its text.** In French the left numbers ran under the right ones and the longer lines stuck out of the panel, which had a fixed width. The panels grow with their text now. And on a Mac its shortcuts take Cmd as well as Ctrl, pausing the timeline was already Cmd+P while the rest only listened to Ctrl.
- **Game Settings' voice and third-party asset rows work in any place.** A place that never touched voice chat has no `VoiceChatService` in its file, and the rows under it said "No VoiceChatService in this place" with nothing to click, same for `AssetService`. Studio always has every service, so ours show the default now and saving a change adds the service.
- **`print("")` prints an empty line.** The Output panel showed "(no output)" for it, like for a command that printed nothing at all. Same for `print(game.ServerRegion)`, which is an empty string in the editor. Studio shows an empty line, so ours does too now.
- **Game Settings: everything Studio still has is live again.** After the sign-in switch the dialog still had a pile of rows marked out of reach with API key reasons. I watched real Studio 0.750 save each setting on my sandbox and moved ours onto the same calls: Enable Camera and the chat group APIs (Communication), Allow Third Party Sales and Teleports (Security, in one section with the other Roblox switches now), and the experience's own Avatar Settings, which you can fill from this place's or copy into the place as one undo step. The rest Studio dropped from its dialog but Roblox still takes signed in, so they're here too: paid access (25 to 1000 Robux), server fill with reserved slots (Roblox keeps at most 20, and one less than the server size), Allow Copying, the source language, supported languages with automatic translation each, and your passes and developer products, where you can rename them, change the description and price and put them on or off sale. Making new ones stays on the Creator Hub. Only friends only (Roblox ignores it now, a save comes back off) and group role permissions (Studio doesn't do those either) stay read-only, with that as the reason. Paid access changes get rate limited hard by Roblox, so the dialog says to wait a minute instead of dumping the raw error. The old key wording is gone in every language, the leftover key is only for MessagingService publishing from Local Run and cloud Luau now.
- **Plugin toolbars in the Plugins menu, and more plugins run.** Every plugin widget was already its own dock, so I took it the rest of the way and checked it against Studio 0.750. Studio's Plugins menu lists each plugin toolbar as a submenu with its buttons inside, and View and Window list no plugin widgets at all, so ours does exactly that now: Plugins › Tag Editor › Tag Window opens the widget the same as the ribbon tile. A button the plugin disabled is greyed out, and the palette finds them too. Trying real plugins off GitHub (Tag Editor, VFX Editor, UI Labs) turned up three gaps that kept them from opening or clicking: `game:IsAncestorOf`, `UserInputService:IsModifierKeyDown` and RunService's `PreRender`, `PreAnimation`, `PreSimulation` and `PostSimulation` events. All there now, and each one docks, tabs with Explorer, floats in its own window and comes back where you left it after a restart.
- **A `Capsule` part collides as its block in Local Run, like Studio.** `PartType.Capsule` is in the API, but Studio 0.750 still says it isn't available yet and treats it as a Block: same mass, raycasts hit the box. Local Run made it a real capsule along X, a guess, so things rolled off it that sit still in Studio. Cone, Disc and rounded parts aren't in Studio at all yet, so there's nothing to build for those.
- **Sign in with Roblox, no more API key.** The key was a pain to set up and to keep working, so first run is now one step: RbxNative shows a code and a QR, you approve it on roblox.com, done. No cookie to paste, no key to make. Everything that used the key goes through that sign-in now: My Games and group games, opening, saving, version history, game and place settings, server restarts, inventory, Toolbox search and insert, uploads, avatars, Team Create. Settings › Account shows who you are, lets you switch accounts and sign out. The sign-in stays in your OS keyring and nowhere else, it only ever goes to roblox.com over https, and signing out wipes it. When Roblox stops taking it, the sign-in window comes back by itself. Messaging and Luau execution still have no signed-in route on Roblox's side and read `RBX_API_KEY` or a key an older version stored, so I don't delete that key for you, Settings offers to remove it.
- **Publishing live, data stores and memory stores work signed in too.** I watched what real Studio sends for Publish to Roblox, the data store and memory store calls, and moved ours onto the same routes, so none of them need a key anymore. Play's publish, Publish to Roblox and version restore all go through your sign-in. The DataStores window and Local Run's live DataStores read and write standard and ordered stores through it too. Roblox only opens them when Studio access to API services is on for the game, same as Studio, so the window says that and has a button that turns it on. Memory stores (sorted maps, queues) are Studio's test ones, the same your Studio playtests get, kept apart from live servers, and the window says that too since nothing signed in reaches the live ones. Show deleted stores and the expiry columns are gone, Studio's routes don't give them. MessagingService's publish still needs a key, Studio only sends it from a game server.
- **`VirtualFileSystem` refuses like Studio does.** It's in the API dump, and ours quietly pretended to work: writes went nowhere, reads came back nil. Studio 0.750's Command Bar says `VirtualFileSystem:ExistsAsync is not yet enabled` for every one of its plugin methods, and `MountAsync` and `GetRealPathAsync` are Roblox-only. Ours says the same now, in the Command Bar and in plugins.
- **Pixelated `ResampleMode` on decals, textures and SurfaceAppearance.** It's been live since November 24 and we drew every image smooth. Now a `Decal`, `Texture` or `SurfaceAppearance` set to Pixelated samples the nearest texel, so a small pixel-art image keeps its hard edges up close, and Default stays filtered. It's per instance: the same image used both ways gets its own copy for each. I put a 32 px image on a Decal and a Texture each way side by side in Studio 0.750 and here, same camera, and the pixel edges land the same. SurfaceAppearance goes through the same switch, Studio here just won't load a local image on one to compare.
- **ParticleEmitter Detail & Warp Effects, behind its beta.** Studio 0.750 has it as a beta, so ours is too, off by default under the same name. With it on, the emitter gets its Detail, Warp and AlphaErosion rows and draws them: the detail image stands in for the particle's colour where it's opaque, the warp image bends the base and the detail, both turn, squash, zoom and scroll over a particle's life, and erosion eats the faint edges first. Works on 3D and UI particles. I checked it side by side with Studio on a grid image, case by case. Two old bugs came out of that: our 3D particles were drawn upside down and at half their size (`Size` is half the side in Studio, a Size 2 particle is 4 studs across), both fixed for every emitter.
- **`SerializationService:SerializeValue` and `DeserializeValue` work.** In the Command Bar, plugins and Local Run. Roblox doesn't document the format, so I fed Studio 0.750 every value type and a pile of broken buffers and wrote down what came out. Ours gives the same bytes for all of them, plus the same limits and the same error messages, in the same order. Along the way `Font.fromEnum` got Studio's real families (Arial was coming out as Arimo), `PhysicalProperties.new` clamps like Studio does, a huge `UDim` offset wraps the way Studio's does, and `tostring` on a TweenInfo reads like Studio's. The format is written up in `docs/research/serialization-service.md`. Two gaps: we have no `AcousticAbsorption` or `SecurityCapabilities` yet, so those don't round-trip.
- **Instances copy and paste as JSON, both ways with Studio.** Studio 0.750 puts the selection on the system clipboard as JSON when you copy, and pastes JSON text back as instances. I measured both in Studio and ours does the same now: Copy (and Explorer › Copy as JSON) writes Studio's layout, with its number spellings, attributes as `$Name` and tags as `.Tag`, and Paste reads JSON from anywhere. One object with no `ClassName`, or with the class of everything selected, gets written over the selection. Anything else makes new instances. A bad paste fails whole, with Studio's own Output line. So a part copied in Studio pastes here and ours pastes in Studio.
- **Pressing Play doesn't freeze the editor anymore.** Everything between Play and the first frame ran on the editor's own thread, so the new loading screen stuck for half a second on a small place, and on a big map like Gluttany the whole window hung for 14 seconds before the screen even showed up. I timed every step: nearly all of it was working out the collision shapes of the mesh parts (the map's and your avatar's), which you only need once per mesh. That now happens on a few threads of its own while the loading screen plays, and so does writing the place for the run's recording. On Gluttany that's about 4 to 5 seconds now with the screen moving the whole time instead of a 14 second hang, and the half second at join on a small place is gone (worst editor frame 453 ms before, 35 ms now). A big map still hitches a bit when its server starts and when the map reaches your client, that part is the run itself and it still lives on the editor's thread. Stop and the loading screen's close button call it off cleanly while it works.
- **Local Run runs on its own thread now.** The server, the clients and their scripts all stepped on the editor's thread, so a big map hitched the window: on Gluttany, Play held it for 214 ms, the join 182 and the map reaching the client 494. Now the whole session lives on a thread of its own and the editor just shows the frames it sends back, so the worst hitch there is 40 ms. Server & Clients, teleports, replays, the Command Bar, MCP and the docks all work like before.
- **Local Run's loading screen follows Roblox's new one.** Roblox swapped the desktop client's loading screen, and ours was still the old one. The new one is plain black: the experience's icon tilted a bit with a thin frame turned the other way swinging slowly behind it, the name big and bold under it with the creator (and badge) in grey, the status at the bottom over a thin strip with a glint running along it, and a round close button after 5 seconds. Each part eases in on its own (the icon grows in from half size first, the frame 0.3 s later, the name at 0.6 s), and once you're in it all eases back out and the black lifts off the game. I recorded the real client joining my Play sandbox at 1000 x 665, 1280 x 720 and 1600 x 900 (Roséline, since Sober still has the old screen) and took the sizes, colours and timings off the frames: the icon is 156 px and sits 58 px over the middle at every size, the frame swings 3.5 degrees either side of 15 every 3.6 s, the glint crosses in 1.13 s every 1.43 s. To see the close button and the long states I slowed the client's game traffic down by 1.5 s. The RbxNative logo still stands in for Roblox's placeholder icon, and the rest (unpublished places, offline, `RemoveDefaultLoadingScreen`) works like before.
- **Home has Shared with me, and a list layout.** Experiences other people invite you to never showed up anywhere, you had to add them by link. Now there's a Shared with me page (and a row on Home) with everything shared with your Roblox account, like Studio's Experiences › Shared with me. Studio's log shows its start page lists your own games with the universes search, and the Creator Hub's Shared experiences filter sends that same search for `Team` instead of `User`. That gives exactly what real Studio shows under Shared with me on my account, I checked side by side. It needs your Roblox sign-in, so signed out it tells you to sign in under Settings › Account. Opening one downloads it through your sign-in and offers Team Create when it's on, and an experience you can only play is marked Play only and doesn't open. It's cached like My Games, so offline you still see the last list. Every Home list also has a grid/list switch now, next to search, with rows for the owner, visibility and when it was last edited. It's one setting for all of Home and it sticks across launches.
- **UIBlur draws, behind a beta of the same name.** Roblox put UIBlur out as a Studio beta, so I switched it on in Studio 0.750 and measured it first: Light, Medium and Heavy are Gaussian blurs of 5, 10 and 20 pixels, worked out on the screen's own values (a black and white edge blurs through 128), tinted by Color and faded by Transparency, cut to the frame and its UICorner, turned with it, and faded by a UIGradient under it. The frame's own background, shadows and children draw on top, only the first UIBlur counts, and like Studio at most 10 blurs covering 1.5 screens draw, the bottom ones go first. It works on screen, on the UI Editor canvas and in Local Run, and does nothing on SurfaceGuis and BillboardGuis like there. Turn on UIBlur in Settings › Beta features and it's in Insert Object and the UI Editor's + too. Every strength's edge matches Studio's within 3 levels.
- **UI Particles is out of beta.** Roblox fully released it on December 9 and Studio 0.750 dropped it from Beta Features, so I did the same: `ParticleEmitter2D` is always in Insert Object and the UI Editor's + now, no toggle needed.
- **`Atmosphere.StartDistance` has its row and pushes the haze back.** Studio 0.750 lists it in Properties now. The haze starts building that many studs further out, on top of what Offset clears. I couldn't compare pixels: Studio under Vinegar draws no Atmosphere haze on parts at all, Density 0 or 1 gives the same frame, so this one follows the docs.
- **Chat commands know `MatchMode` and `DeliverMessage`.** Both are live in Studio 0.750, so they have rows now, and Local Run follows them: StartsWith (the alias, then a space or the end), Exact (the whole message) and WholeWord (anywhere, as its own word), primary alias first. With `DeliverMessage` on the command fires with its alias and the message still goes out, off it fires with the whole text and the message stops there, and if any matching command has it off only those fire. A command inside a TextChannel only hears that channel now, like release 748 says.
- **A ProximityPrompt's sight line uses its `CollisionGroup`.** New in the API and live in Studio, default `Default`. In Local Run the line of sight check collides like that group, so a wall in a group it doesn't collide with stops hiding the prompt.
- **`game.ServerRegion` reads empty in the Command Bar.** It said `Local` everywhere. Studio 0.750's Command Bar says `""`, since an edit place runs on no server, so ours does too. Local Run still gives a region, a live server always has one.
- **Windows CI is green again, and script timing on Windows reads CPU time.** dev and #553 kept failing the conformance test on Windows only: FrameOverrun's busy waits read 0.29 for 0.25 and the stall 2.1 for 2.0, and the loose part in PredictedAttributes wasn't Predicted. Our thread CPU clock was the wall clock off Unix, so a busy 2 core runner counted every moment it kept the thread waiting, and the prediction radius shrank as if the game was slow. Windows now reads the thread's real CPU time (`QueryThreadCycleTime`, `GetThreadTimes` only moves in 15.6 ms steps), so `os.clock` in a script-paced run, the profiler's script time and the radius behave like on Linux.
- **`CollectionService:CreateCollection` works in Local Run.** I measured it on a live server first, since the docs only give the signature: a query like `Part.Probe`, `#Door`, `Model > Part`, `[$Level = 3]` or `BasePart, Model` gives back a `CollectionHandle` with `Query`, `Root` (Workspace if you leave it out), `Enabled`, `ForEach` and `Destroy`, and `GetCollections(instance)` lists the collections a part is in. Class names take subclasses, filters written next to each other all have to hold, `>` and `>>` stop before the root, `ForEach` calls you once per member right away and never again, and a disabled collection drops out of `GetCollections`. A bad query errors with the same message the server gives. One thing I can't explain yet: live, a part that moves into a folder stays in its `> Part` collection, here it leaves it. That row says so in CONFORMANCE.md.
- **A Local Run camera in `Diagonal` or `MaxAxis` field of view mode keeps its angle when the window resizes.** It kept the vertical angle instead, so a diagonal 90 turned into something else as soon as the window changed shape. I recorded the real client going 1200 x 800, then square, then back in each mode (new test, FieldOfViewMode): Vertical keeps its 70, Diagonal keeps its 90 (vertical 58.03 wide, 70.53 square) and MaxAxis keeps its 90 (67.38 wide, 90 square). Ours gives the same numbers now, all 45 rows.
- **Local Run pathfinding handles PassThrough and costs the way a live server does.** A `PathfindingModifier` with `PassThrough` on it only works on a non-colliding part you wrap around the obstacle, so I made a new test, PathfindingCosts, and measured it on my sandbox place: a PassThrough block around a wall lets the path through with the block's label, the same modifier on the wall itself gives `NoPath`, and a label-only block still blocks. A material cost is per stud: a 6 stud Neon strip is crossed up to cost 5 and walked around from 10, a 12 stud one up to 3. Ours did it the other way round, so all 13 pass-through rows were off. Now every PathfindingCosts row matches and so do Pathfinding's. The one left is Pathfinding's Neon strip at cost 10: live crosses it there but walks around the same strip somewhere else, because Roblox builds its navmesh in world tiles and ours has none. That one's written down as a known gap.
- **A saved Local Run recording opens like a repro.** Save recording wrote a `.rbxnrec` you could only replay with an environment variable or the headless example. Now File › Open, dropping it on a window or passing it on the command line opens it in a window of its own, read-only, over a copy of the place the run started from, and it starts replaying right away with the usual transport. Save refuses with a line saying why (Save to File As… keeps a copy), it doesn't land in Recent, and Replay and Save recording still work on it after Stop.
- **See-through parts blend like the real client.** A part with some Transparency came out too bright over dark things and too washed out over light ones. We mixed it with what's behind in plain light values, and the real client mixes in something close to the screen's own values. I captured a ramp of orange and blue parts at Transparency 0 to 0.8 over a black and a grey wall in Sober and matched it: orange at 0.4 over black was (122, 111, 25) here against (91, 92, 25) there, it's (101, 96, 25) now, and the blue ramp sits within 2 levels everywhere. Parts behind other see-through parts still show through.
- **Re-recorded the Local Run conformance goldens and caught up with what Roblox changed.** The weekly re-recording (#540) didn't even get Sober started: `cargo run` sets the host's certificate paths, they leaked into the flatpak and every TLS check in Sober failed. The launcher drops them now. The recorder also gave up after 30 minutes while five passes take about 40, so its deadline grows with the passes. Then what moved on Roblox's side: `SignalBehavior` `Default` is immediate again on live servers (it went deferred in November), `Humanoid:GetCanCollideOnDeath` is switched on, the seven newer `ImageCombineType` modes (Darken to Difference) draw now, `CreateTextureAsync` works, `OpenShop` and `PromptVIPServerPurchase` are out, emotes refuse an R6 character, and the editable mesh budget holds about twice as many fixed meshes. For the combine modes I recorded a new test, EditableCombine, 196 samples, and every byte matches. With signals immediate again, a `Changed` handler that sets its own value still stops at Roblox's re-entrancy depth of 6. GuiRuntime's button moved out from under the real client's chat window, which was eating the click. What's still off has its reason next to it in CONFORMANCE.md.
- **Server Authority runs in Local Run.** The roadmap said it was impossible, it isn't. On a place with `Workspace.AuthorityMode` set to Server, the server now runs every player's character from the inputs their client sends for each frame, and the client runs a few frames ahead, predicts its character and the loose stuff near it, and when the server disagrees it goes back to the server's frame and replays the frames since. I measured it on the real client first with a new conformance test, ServerAuthority, recorded four times on my Play sandbox, once behind 50 ms each way: how far ahead the client runs (4 to 10 frames on a 1 to 2 frame round trip, 11 behind the 50 ms, so I lead by the uplink plus 3), which instances say Predicted or None, when bound functions run and what time they read, what they're allowed to touch and the exact errors, and that a `Humanoid:Move` from a render step does nothing because the controls steer inside the simulation. One surprise: the real client fixes its mistakes without telling scripts. A client-only push shows at once and gets put back, but Rollback and Misprediction never fired and no bound function ran again, so ours does the same. `BindToSimulation`, `GetPredictionStatus` and `SetPredictionMode` work, and the Network Simulator's latency sets the lead, so you can feel it in Play.
- **Server Authority's radius, attribute limits, stitching and visualizer.** Three more goldens on my sandbox. The prediction radius starts at nothing, grows 4 studs a second up to 32, then 5% a second up to about 988, and shrinks 30% a second when the simulation gets slow, so ours does that now instead of a fixed 64. SetAttribute errors past 64 attributes, 1024 bytes or 50 characters like the real one, and a place's own attributes past the limits get dropped as the game starts, the Attributes section tells you which. Stuff a bound function makes on the client now gets swapped for the server's copy, or goes away if the server made none, and `Instance.fromExisting` works. Ctrl+Shift+F6 in Local Run opens our take on Studio's Server Authority visualizer, with the timeline and stitching panels too.
- **Fewer nils in game scripts.** A lot of properties the engine fills in used to read nil in Local Run: `Player.CameraMode`, `Humanoid.FloorMaterial`, `UICorner.CornerRadius`, `BodyColors.HeadColor`, `Decal.ColorMapContent` and friends. I checked them one by one in Studio's Command Bar and now they read what Studio reads (enums start on their first item, the odd ones like `UIBlur.Strength` being Heavy are copied over, empty assets are `Content.none`). `tostring` on a `Content` prints `Content{SourceType=None}` like Studio too. The coverage probe now also asks things only a joined player has (`Mouse`, `PlayerGui`, `PlayerScripts`, `TextSource`), animation tracks, tweens, editables and the chat configs, so game-script coverage went from 3529 to 3979 of 4319 members.
- **The Command Bar has Studio's LocalUser API.** Of the 71 members only the Command Bar may call, we had 1. Now it's 47, exactly the ones real Studio's Command Bar reaches. I ran every one of them in Studio 0.749's Command Bar and copied what it does: `Players:CreateLocalPlayer()` gives you a local player (and `ResetLocalPlayer` takes it away again), `Script:GetHash()` is the MD5 of the source, `game:GetFastFlag` and `GetFastInt` read the Luau flags we really run with, `VirtualUser` moves the camera and records a script the same quirky way Studio does (yes, `SetKeUp` is Roblox's typo), `PhysicsService:LocalIkSolve` moves the part in 16 steps like Studio's solver, and the argument errors name the same argument Studio names. The ones that need Roblox's servers fail with Studio's own message: notifications say "Notification Service Not Available", `ReportAbuse` says you can only report from a client, access tokens say the scope wasn't granted. The other 24 are `IXPService`, which Studio doesn't give the Command Bar either, so `GetService` gives nil like there.
- **Luau 0.749, same as live Roblox.** Studio moved to 0.749, so the scripts in Play, plugins and the Command Bar run on it too now. That brings the `@noinline` attribute Roblox already has on, and I refreshed the list of Luau flags we turn on from Studio's live settings (six new ones, two that 0.749 retired are gone). Checked in real Studio's Command Bar that `@noinline` runs there the same.
- **Local Run has the real client's loading screen.** Starting Play showed a dark view with a lone "Joining…" in the middle. Now it's the default loading screen the Roblox client shows: the experience's icon on a frosted card with its name and creator (verified badge included), the icon blurred and drifting slowly behind, the shine sweeping over the icon, "Joining server" at the bottom, and the close button if joining drags on. I recorded Sober joining my sandbox place and took the layout, colours, text sizes and timings off the frames: the card fades in over half a second and fades out the same once you're in. The name, creator and icon come from Roblox and get cached, so an offline run still shows them. A place that isn't published shows its file name and you as the creator. A game without its own icon gets the RbxNative logo instead of Roblox's placeholder, and so does a place that isn't published or an offline run with nothing cached. I tell the placeholder apart by asking the thumbnails API which placeholder that game would get and comparing. A game with its own icon still shows it. A game calling `ReplicatedFirst:RemoveDefaultLoadingScreen()` takes it down at once, like on the client. `SetDefaultLoadingScreen` and `IsDefaultLoadingScreen` are gone: the client has neither, so calling them errors there too.
- **Team Create knows Studio 0.750's handshake.** Roblox shipped Studio 0.750 and we only had 0.749's handshake values, so joining leaned on the server still taking the old ones. I captured two real Studio 0.750 joins of my test place and added their values (the `90` message got two new flags, lost one, and its tail grew from 20 to 24 bytes). Those joins also showed the server sending Studio a newer stats message our decoder choked on, that's fixed too. Joined natively with the new values, made a part from the Command Bar and it was still there after a fresh restart and rejoin. 0.749 still joins too.
- **A new Studio release doesn't need a new RbxNative for Team Create anymore.** Every Roblox release changed the handshake values and that meant a commit plus an app release, every week. I tried to work them out from public stuff first (the flags clientsettings publishes, the release's version GUID, hashes of the exe and its manifests, a pile of hash functions over all of it) and none of it comes out, I wrote down what I ruled out in the Team Create research notes. So they live in `crates/rbx_tc/builds.json` now, and the editor grabs that file from GitHub every time it joins (cached for offline, falls back to the copy it was built with). New release = one JSON entry, which `build_entry` prints straight from a capture. If the server turns the values down it also retries once with the newest ones before telling you Roblox changed something. Joined natively with the built-in values and with a manifest from a local file, both went through and a Command Bar part reached the server. Also fed it a manifest with broken caps for 0.750: the server refused them, it retried with the next entry and got in.

## 2026-12-06

- **Jumping in Local Run plays the jump and fall animations.** You'd jump and the character just kept its run or idle pose in the air. Our Humanoid fired `Running` every frame while airborne (the default controls call `Move` every frame, and every `Move` fired it), so the Animate script went straight back to running. I recorded a new conformance test, HumanoidRunning, on the real client (Sober, R6 and R15, from standing and while walking) to see what Roblox really fires: the speed once on take off, nothing in the air, once on touching down if you're moving, then once or twice going back to Running, and never for the same `Move` again. Ours does exactly that now. The jump pose also holds for 0.31 s before the fall takes over instead of the whole jump animation's length, so a normal jump shows the fall before landing, and a quick tap on Space doesn't jump twice anymore.

## 2026-12-05

- **Playtests records Local Run, and three Settings bugs are gone.** Since Play became Local Run, the Playtests dock said "Nothing recorded for this place yet" after every session, because only the legacy client's probe fed it. Local Run now records the same thing straight off the session: every player's character and camera at the recording rate, joins, leaves, chat, damage, deaths, respawns and script warnings and errors, Server & Clients included, and it plays back in the dock like before. The legacy Sober/Roséline recording didn't change. In Settings, a reset arrow next to a dropdown (Language, say) put the setting back but the dropdown kept showing the old pick; every dropdown on the page follows its setting now. Rows whose control is wide, like Installed themes, squeezed their label down to a word per line in a narrow window; the control moves under the label instead. And a theme folder with no preview image used to just not show up. The preview is optional now: without one the card is drawn from the theme's own colours, a preview that's missing or broken says so under the cards, and so does a folder whose manifest is broken. THEMES.md says the same.
- **Water looks right from below, terrain filled at run time shows up, and swimming got closer to the real client.** Terrain a script filled on the server's first frame wasn't drawn in Play at all, even though you could swim in it, because it landed before the view started listening. It shows now, in Play and in every Server & Clients tab, and so do later fills, clears and material swaps. A client's own water also survives the server editing terrain. Under water you get fog in the `WaterColor` that closes in with `WaterTransparency`, and the surface seen from below, which I fitted to shots I took in Roséline on my Play sandbox (ΔE 0.7 to 8.6 across nine scenes). There's no underwater muffle because Roblox doesn't have one either, games add an equalizer themselves. On the swimming side, holding Jump from deep down hops out like Roblox, an R6 stands on a shelf it stops over, the R6 jump out goes through the same states, the 3 stud ledge matches for R6 and the Swim test passes completely now. 8 swim gaps left instead of 12 plus the whole Swim test.
- **Local Run has the real client's emotes menu.** Press `.` and the wheel opens, with your own equipped emotes when you're signed in (they come with your avatar and are cached with it), or whatever the game gives you through `HumanoidDescription:SetEmotes` and `SetEquippedEmotes`. I measured it on Sober and the macOS client: same size, centred on the game view, eight slots clockwise from the top, the numbers, the grey pictures, the hover glow and the white arc, the name in the middle and "No Emotes equipped" when there's nothing. It opens and closes at once like theirs, no animation. The top bar's menu button now opens the client's dropdown too, with Captures, Report, Leaderboard, Emotes and Respawn (Shop, Self View, Switch avatar, Music and Inventory are Roblox services we don't have), and on a gamepad Select lights that button, A opens it and the D-pad walks it. On a pad it works like the client too: the left stick points at a slot once it's past 80% of the way (and keeps it when you let go), A plays it, B closes the wheel, and the right stick still turns the camera. Click a slot or press 1 to 8 to play it, click anywhere else to close it, Escape swaps it for the menu, and walking or jumping closes it and goes through to the character. Walking off ends the emote, a jump doesn't (the client keeps it going too). An R6 character gets the "Switch to your R15 avatar" notice and an emote that won't load gets "You can't use Emotes right now.", both drawn like the client's. `GuiService:GetEmotesMenuOpen` and `SetEmotesMenuOpen`, `SetCoreGuiEnabled(EmotesMenu, false)`, `StarterPlayer.UserEmotesEnabled`, `Humanoid:PlayEmote` and the RobloxScript error of `PlayEmoteAndGetAnimTrackById` all act like the real thing, and catalog emotes actually animate now. New conformance test `Emotes`, recorded on Sober.
- **A gamepad actually plays Local Run now, and the Controller Emulator has Studio's keys.** Our default controls only knew the keyboard and mouse, so the Controller Emulator's pad reached the game but the character never moved. The left stick walks, A jumps and the right stick turns the camera, measured on the real client with a virtual Xbox pad: nothing happens below 0.2 of full tilt on either stick, a full right stick goes round in 7.49 s (48.1 degrees a second) and up or down at 34.9, slower when it's only partly tilted. Keys held in the emulator are let go when its window loses focus, so a stick can't stay stuck pushed anymore, and it says Connected during a Local Run. Its default keys are Studio's now (checked in Studio's own emulator): WASD and IJKL for the sticks, 1 to 4 for the D-pad, 9, 0, 8 and 7 for A, B, X and Y, R and O for the bumpers, E and P for the triggers, F and H for the stick clicks, Q and U for Select and Start. A map you saved yourself stays as it is. The top bar's logo and pill are 8 px apart now, like in Studio's Play and the client, not 12.
- **Swimming in terrain water feels like the real client.** I recorded a new conformance test, SwimMove, on the real client (Roséline, since Sober's version check was down): R6 and R15 floating up from 15 deep, diving with Move, Jump held under water, a WalkSpeed 32 swim, stopping, turning, swimming into a low and a high ledge, and the player steered by its camera looking down, up and level. A lot was off. Move's up and down part was thrown away, so you couldn't dive or swim up at all, and the camera only steered flat. Now looking down and pressing W swims down like Roblox's (MoveDirection 0, -0.71, -0.71). The character leans into its stroke and stands back up when you let go, it turns faster in the water, an R6 glides to a stop, holding Jump under water rises faster, and you can only jump out once you're near the surface. Born under water it swims straight away without saying it was Running first. 95 of SwimMove's 105 rows match. What's left is in its known gaps: ledges stop us 0.7 stud closer, an R15 holding Jump from deep down leaves the water lower, and steering up covers a stud less. Also found on the way: terrain past 32,000 studs never reached the client, because the decoder counted the limit in studs instead of voxels.
- **Local Run sounds are exactly as loud as the real client now.** The character sounds came out about 2.9 dB louder than in Sober. I recorded Sober at Volume 1, 2, 3, 5, 7 and 10 (and put its settings file back byte for byte after) and the volume slider turned out to be a plain straight line, so that wasn't it. The real culprit was our mixer giving every sound an extra 3 dB on top. The real client pans at equal power: a mono sound in the middle plays at 0.71 on each side, a 2D stereo file plays as it is, and a 3D stereo file is folded to one channel before it's panned. I measured the pan curve too, from straight ahead to hard right, for Sound and for AudioEmitter. That's also why the death sound matched before: its file is stereo, and the real client plays a stereo file 3 dB louder than a mono one in the middle, which is exactly what our extra 3 dB faked. All of it applies to Sound, the Audio API graph, replays and remote players. Checked by recording both: the jump comes out at 0.459 against Sober's 0.456 at Volume 10 and 0.229 against 0.228 at Volume 5, the getting up and the death sounds the same, and a stereo file through an AudioDeviceOutput at the same level as Sober's.
- **Falling into water acts like the real client.** I recorded a new conformance test, WaterEntry, on Sober: R6 and R15 dropped from 4, 12, 24 and 48 studs into a 12 deep pool and a 40 deep lake, frame by frame. Three things were off. The legs going in first slowed our character down before its middle was even in, so ours went in up to 7 stud/s slower than Roblox's (42 against 49 from 4 studs up). Now the water only takes it once it's a stud from the surface. An R15 swimmer stops a lot harder than an R6 one (from 96 to 11 stud/s in 6 frames), ours didn't. And from 24 studs up ours sank to the bottom and got up under water, where Roblox's either stops before the bottom or bounces off it and keeps swimming. Swimming out through the water's side now gets up and falls like the real one too. The character sounds' known gaps went away with it, except one landing frame after swimming out the side.
- **No more 2px black strip on the left in Fullscreen.** GPUI's X11 side opens every window 2px to the right of where it's asked, a fix for something on GNOME. When nothing moves the window afterwards, a window as wide as the screen (and so Play's Fullscreen from the Escape menu) had a black strip down the left and lost 2px on the right. The editor asks 2px further left now, so it lands where it should.
- **The MCP playtest tools talk about Local Run first.** `execute_luau`, `user_mouse_input` and `user_keyboard_input` still described the legacy Roblox client as the way in. They say how it works in a Local Run first now, and the legacy client second, since that one is opt-in.
- **Far meshes in Play (local) don't turn into grey boxes anymore, and big maps hitch less.** On a big map of mine, meshes far away showed up as plain rectangles. It wasn't a level of detail thing. With streaming on, a part that streamed out and came back in kept its box, because its mesh was already loaded and nothing told the scene to put it back. Now it gets its mesh again, and I checked it against the real client on a test place. I also tried drawing far meshes through their coarser LODs at 250 and 500 studs like the RenderFidelity docs say, but the real client still drew them at full detail 670 studs away, so I left that out. Then the hitches. Every streaming look walked the whole Workspace, a few ms on one frame out of six, and the name labels walked it every frame looking for Humanoids. Both reuse what they already know now. On that map the worst sim step went from 5 to 9 ms down to 1.4 to 3.8 ms, with the same pixels as before. Culling was already the editor's one, so nothing to share there. And the 59 fps / 17 ms readout is just the 60 Hz cap, the view itself draws in 2 to 3 ms. `cargo run --release -p rbx_sim --example bench_view -- place.rbxl` measures the Local Run view now.
- **The Escape menu's Settings tab is the real client's now.** I went row by row against the real Roblox client and rebuilt it: Audio, Chat & Language, Display & Graphics and View & Controls, same wording, same sizes and colours, the stepper and slider controls, the device and language lists, scrolling, and it works with the keyboard and a gamepad too. And every row actually does something in Local Run. Volume and Output Device drive the run's sound, Fullscreen fills the screen with the game, Performance Stats shows the strip with real numbers, MicroProfiler opens ours, Graphics Quality picks our quality level and Maximum Frame Rate caps the view. Camera Mode, Movement Mode (Click to Move too), sensitivity, inverted camera, Shift Lock, People's Names, text size, background transparency, reduced motion, UI navigation with `\` and Game Language all go through `UserGameSettings` and `GuiService` like the real thing, so games see them. Settings stick between runs. Voice chat, translations and badge visibility need Roblox's servers, so those rows say that instead of pretending.
- **Characters make their sounds in Local Run.** Footsteps, jump, landing, falling, climbing, swimming, the splash, getting up and the oof all play now, like in the real client. I measured them on Sober first: which sound plays when, how loud, and how the falling, landing and splash volumes follow your speed. Then I wrote our own script from those numbers, nothing taken from Roblox's. The files come from Roblox's content packages like the textures do, and the oof is Roblox's own "Official OOF Sound Effect", the same one the client plays. The in-game Volume turns them down with everything else. If a game ships its own RbxCharacterSounds, theirs runs instead. Offline packs keep the files too.
- **Play is Local Run now.** Play, Play Here, Run and Server & Clients all start our own runtime, from the ribbon, the Test menu, the command palette and Studio's keys (F5, F8, F7, Shift+F5 to stop). Play Here is new, it drops your character where the camera is, like Studio's Test Here, I measured where Studio puts it. The MCP tools work on it too, so an agent can start a game, run Luau on the client or the server, walk the character and press keys without any Roblox client installed. The old Sober / Roséline Play is still there as "Legacy" in Settings › Files & recovery › Play client and stays until 1.0.0, outage fallbacks included. An old beta.json with local-run in it still loads fine.

## v0.3.3

- **Big maps got lighter, round two.** The hit-test fix left a few things on the table and I went through all of them. Meshes are frustum culled now, see-through ones and water too, and every shadow map culls what it draws against its own light instead of the camera, so turning away from a big detailed map of mine drops it from a million triangles a frame to nothing, and standing in the middle of it draws a half to a tenth of what it did. Same pixels as before, I diffed every view. Orbiting the camera doesn't rebuild the docks and bars around the viewport every frame anymore either, only the viewport redraws, so a UI frame went from 2.9 to 2 ms on my test display. Hovering doesn't read every part from the place on each mouse move anymore (1.3 ms to 0.01 ms on that map), and the first hover after a mesh loads doesn't build hit-test trees on the spot, they grow on a background thread (7.5 ms to 4.8 ms). `cargo run --example views` counts what a frame draws from five views, and `scripts/bench.sh` reports `first hover`.
- **Hovering and dragging over a big detailed map doesn't choke the editor anymore.** I profiled it on a big detailed map of mine and the renderer wasn't the problem at all, it draws that map at 200 to 350 fps headless on my 4070. The UI thread was. Every cursor move over the viewport runs a hit test for the hover outline, and that tested the ray against every single triangle of every MeshPart in the place, then ran up to 100 more raycasts over the hovered mesh to find its nearest edge. On that map it was 15 ms per mouse move, plus 4 ms or more for the edge, and drags paid it on every step too. Now a ray first checks each mesh's box, and a big mesh gets a bounding volume hierarchy the first time a ray reaches it, so only the triangles near the ray get tested. Same hits as before, the tests check it triangle for triangle. On that map the hover hit test went from 15 ms to 1.3 ms and the edge probes from up to 17 ms to under 0.1 ms. On a synthetic stress place (2,000 dense rocks on a dense ground, `cargo run --example stress_place`) the hit test went from 69 ms to 0.7 ms and hovering went from 9 fps to 20 to 35 fps, which is as fast as my test display goes. `scripts/bench.sh` reports it as `hover pick` now.
- **Local has a label, and the Description box lost its gap.** The Local orientation toggle was the only icon in the tools row with no name under it, so it's a normal tile now, labelled Local. In the New experience form the Description box left room for an icon it didn't have, which looked like a big empty gap before "Optional". It has its icon now, like Name and Creator, so the three fields line up.
- **RbxNative also speaks German, Spanish, Brazilian Portuguese, Breton and Pirate.** Every string got translated into Deutsch, Español, Português (Brasil) and Brezhoneg, using the words Roblox's own localized Creator Hub uses (Ort, lugar, Caixa de Ferramentas...), and there's a glossary in `i18n/README.md` so it stays consistent. Breton has no Roblox localization and nobody on our side speaks it natively, so it shows as "Brezhoneg (beta)" until a Breton speaker reads it. Pirate English is just for fun ("Stow yer booty"), you only get it by picking it, never from your OS. Plurals follow each language's real rules now, Breton's one/two/few/many too. I ran the editor in every language and shortened what clipped. For anyone who wants to start a new language, `scripts/i18n-draft.py` drafts one through a LibreTranslate server you run yourself and marks it "(machine translated)" in the picker.
- **Getting kicked out of Team Create by your own account gets a real box, like Studio.** When you open the place in Studio (or another RbxNative) on the same account, Roblox closes the older session. Studio says so with a "Multiple Sessions Detected" box (RCC-276), and RbxNative only had a line in the Collaborators dock you could easily miss. Now it shows the same box, in our own dialog style, with Studio's exact text copied off real Studio, a line saying it was your account in another session, and Rejoin and Close buttons. Rejoin does what the dock's Rejoin does, and the dock keeps its status line. I checked both ways with real Studio on the test place. The box and the "your account was already in the session" note are in French too now, they slipped past the translation files.
- **RbxNative speaks French now.** All of the editor's own text moved into translation files: menus, the ribbon and its tooltips, every dock, Settings, Home, the wizards, dialogs, toasts and Output messages. English and French ship first. It picks your OS language on its own, and Settings › Appearance › Language lets you pick another one, the switch happens right away without a restart. Roblox class and property names, Luau and your place stay as they are. A missing French string just shows the English one. Want your language in there? `crates/rbx_studio/i18n/README.md` walks you through it.
- **Joining Team Create tells you when it just kicked your own Studio out.** I tried it with real Studio already in a Team Create place on the same account. RbxNative joined fine, and Studio got a "Multiple Sessions Detected" box (RCC-276) without a word on our side, so you could easily miss that your Studio session was gone. Now, if your account was already in the session somewhere else, RbxNative says so once it's connected and tells you what Studio shows. The other way round was already fine: Studio taking the session back gives RbxNative the "your account joined from somewhere else" message with a Rejoin button.
- **The Studio themes' ribbon is 59px like real Studio, not 71.** The theme asked for 59 but the tiles' padding pushed it back to 71. I measured Studio's ribbon pixel by pixel: the icon starts 9px under the ribbon's top, the label line 6px under the icon, and there's 6px left under the label. The strip padding, tile padding and icon to label gap are theme sizes now (`ribbon_pad_top`, `ribbon_pad_bottom`, `ribbon_tile_pad`, `ribbon_tile_gap`), and the two Studio themes use Studio's numbers, so icons and labels land on the same rows as in Studio. Icon and label still sit together in the middle of the tile and never touch the edge, and Default didn't move a pixel.
- **.rbxlx saves write every Content property, like Studio does.** I saved a place from real Studio as .rbxlx to see what it writes for an image or mesh nobody set: every Content property shows up, `null` when it's empty and the default (the sparkles texture on a ParticleEmitter) when the class has one. Our writer skipped the ones a part didn't hold, so it now writes the same thing Studio does. It leaves the Content out when the old Id property next to it (`TextureID`, `SoundId` and friends) is already there, because Studio flat out refuses to open a file where the two disagree. Reading an empty `uri` now gives no content instead of an empty link, which is how Studio reads it too.
- **`tostring` on sequences prints what Studio prints.** In Local Run, `tostring(NumberSequence.new(0, 1))` gave a table address instead of `0 0 0 1 1 0 `. NumberSequence, ColorSequence and their keypoints now print their numbers like Studio does, each one followed by a space, and NumberRange got the same number style (`0.333333 2 ` and not `0.33333334 2 `). Checked every case against real Studio 0.749's Command Bar, small, huge and negative numbers too.

## v0.3.2

- **Team Presence's loopback room doesn't randomly fail to open anymore.** The room port for an editor and Studio on the same machine sat in 40960-49151, which on Linux is right inside the range the system hands out for outgoing connections. Any local connection that had just closed could hold that port for a minute, so the room sometimes couldn't listen and fell back to the tunnel, and its test failed now and then. The room now lives in 24576-32767, under every OS's own range. The Team Presence plugin needs the same change, so Studio users need the updated plugin, an older one still works but goes through the tunnel instead.
- **A fresh HumanoidDescription reads like it does in Studio.** Checked every property of `Instance.new("HumanoidDescription")` in the Command Bar against real Studio 0.749. The avatar defaults were already right (yes, the body colours really are black). What was off was the generic stuff: properties scripts can't touch at all, like `AccessoryBlob`, `IsInSandbox` and `PredictionMode`, gave back an empty value instead of Studio's "is not a valid member" error, and the old `className` spelling read empty instead of the class name. Both fixed for every class, not just this one.
- **New Roblox API properties get their real defaults.** When RbxNative grabs a newer Roblox API dump in the background, it now also takes each property's default from Roblox's full dump, so a property newer than your build starts with Studio's value (`AudioRecorder.Layout` is Stereo, `TextChatCommand.MatchMode` is StartsWith) instead of a guess. That also fixes a save bug: with a new ParticleEmitter property set on one emitter and left alone on another, the binary save refused with "missing a value on some instances", and reading the untouched one gave nil. A dump cached before this keeps the old guesses until the next Studio release. Checked both ways with real Studio 0.749, in .rbxl and .rbxlx: what an older RbxNative sets on the new properties opens right in Studio, and what Studio sets opens right in RbxNative.
- **Team Create tells you what happened instead of a close code.** Before joining, RbxNative asks Roblox which Studio release is live and picks that release's handshake values, or the newest it has. A newer Studio often still takes the old values, and then you just join like normal. If it doesn't, you get "Roblox updated Team Create's handshake, this RbxNative needs an update" in the Output and in the Collaborators dock, not a raw error. Getting kicked because your account joined the same place somewhere else (Studio or another RbxNative) says that plainly too, with a Rejoin button that takes the session back. The dock has a small Team Create card now: joining, in the session with a Leave button, or why it ended. On our side, the daily Local Run watchdog also opens an issue labelled `team-create-watchdog` when a new Studio release ships without handshake values in `crates/rbx_tc/src/builds`, and closes it once they land. Tested live on a real Team Create place, with a faked newer release, a refused handshake and two RbxNative windows on one account.
- **The ribbon goes where you want it, and you can make your own toolbars.** Grab the little grip at the left of the ribbon's tabs and drop it on the top, bottom, left or right of the window, or anywhere else to float it. Right-clicking the ribbon or View › Ribbon does the same. On a side it turns into a column: the tabs become a grid, each group's buttons wrap, and it scrolls with arrows when a tab doesn't fit. Right-click any ribbon button and Add to Toolbar puts it on a toolbar of your own, and View › Toolbars › Customize Toolbars lets you pick from every command the palette has, reorder them, rename and delete toolbars. Toolbars dock to any edge or float, show each command's icon (or its name when it has none), grey out when the command can't run and show the shortcut on hover. Where the ribbon sits and your toolbars are saved with the layout, so each named layout keeps its own.
- **A Studio look for people coming from Roblox Studio.** There's a Roblox Studio Light theme now next to Roblox Studio Dark, with every colour read from Studio 0.749 set to Light through the public `GetColor` API, same as Dark. Both Studio themes also take Studio's sizes, which I measured off real Studio's window pixel by pixel: 24px ribbon icons in 32px buttons, the 80x24 rounded tab plates 4px apart, an 18px menu bar, 22px panel title bars, 12px Explorer indents and 4px corners. Rows and fields keep our 24px minimum so they stay easy to hit. They also switch the ribbon to a new full colour icon set I drew for it, two tone on a 24px grid, one for every ribbon tile plus Undo, Redo, Copy, Duplicate, Cut, Paste, Delete and Save. Settings › Appearance › Icon style turns those icons on or off for any theme. The sizes are theme tokens too, so other themes can use them, and themes that don't set them look exactly like before.

## v0.3.1

- **Team Create without Studio, and without a plugin.** File › Place › Join Team Create joins the place's Roblox-hosted Team Create session straight from RbxNative, the same way Studio does. The place on screen becomes the live one: everyone else's edits (from real Studio or from other RbxNative windows) show up as they happen, as an undo step of their own, and what you change goes to the server, creates, deletes, moves, renames, property changes and script text included. The Collaborators dock lists the people the session itself lists, so it works with Studio users who run no plugin. It needs the place linked to its Roblox place and a sign-in to Roblox. Joining replaces the open copy with the server's place, so save what you want to keep first; Leave Team Create (same menu) lets go. If the server drops the session it says why in the Output (a refused edit, another Studio joining with your account, or a Roblox update that changed the handshake, which needs a new RbxNative). It talks Roblox's replicator over QUIC in a new `rbx_tc` crate; the few values that change with each Roblox client build live in one place, `crates/rbx_tc/src/builds`, and `docs/research/team-create/README.md` has how to re-capture them. Your camera and selection are shown to the others, and theirs show in the Collaborators dock along with the script each is in; typing in a script reaches everyone key by key. A place with Team Create on says so in the Output when you open it. Unions carved by other people draw. Terrain works both ways: what the place already had shows up when you join, what others sculpt shows up live, and what you sculpt or generate goes to them. Everyone in the session shows as avatars on the title bar, like the plugin does. Experience Settings > Basic Info > Team Create lists who is in the session and who the experience is shared with, and you can add people as editors or players there (Roblox only lets friends edit).

## 2026-12-02

- **New Roblox API shows up without a new build.** RbxNative only knew the classes and members in the API dump it was built with, so a place or script using something Roblox shipped after that got "is not a valid member", and the new property had no row in Properties. Now it grabs the current Studio release's API dump in the background, at most once a day and never in Offline mode, caches it, and merges it over the bundled one at the next launch. It only ever adds: a member Roblox dropped stays known so older places still load and save, and a dump that's broken or way too small gets ignored. New classes show up in Insert Object, their properties in Properties with a sensible default, they save and load in both formats, and scripts can create them, set their properties, get `Changed` and connect to their events. A method Local Run doesn't do yet returns nil (or an empty table when it's meant to return one) instead of erroring, with one Output warning per member, and only names Roblox doesn't have still error. Script autocomplete also refreshes its Roblox types on a new Studio release again, it was asking a version URL Roblox stopped updating. Settings › Files & recovery › Updates has a Newer Roblox API switch that says which API you're on, turn it off to stay on the bundled one.
- **Local Run knows Studio 0.749's new API.** The new particle warp and detail layers, `Atmosphere.StartDistance`, `AudioRecorder.Layout` and the two new `TextChatCommand` properties read and write with Studio's defaults, `AnimationPlayer` can be made and behaves like Studio's (it takes Play but never plays yet), and everything Roblox hasn't switched on yet (AnimatedImage, QueueService, `InputBinding:Recalibrate`, the layered clothing toggle and the rest) fails with the exact error Studio gives, so a `pcall` sees the same thing in Local Run as in a real Play. Checked line by line against real Studio 0.749.

## 2026-11-30

- **Opening a place from the command line works on Windows.** `rbxstudio.exe place.rbxl` (and a file association) crashed with "thread 'main' has overflowed its stack" right after the scene was built in a debug build, where opening the same place from Home was fine. Windows gives a program's main thread 1 MiB unless told otherwise; it gets the 8 MiB Linux and macOS give now.
- **Tabs have their width on Windows.** Every tab drew zero-wide, so a tab-indented script showed flush left in the Script Editor and the Command Bar, even though the column in the status bar still counted the tabs. DirectWrite moves the text after a tab over instead of giving the tab a width, and our text drawing only added up the characters' own widths. It follows DirectWrite's position now, and the caret, clicks and selection land on the tab instead of the code after it.
- **Home and Model have all of Studio 0.748's buttons now (#473).** Every tile on Studio's Home and Model tabs is here as a real tile that does the real thing. Select, Move, Scale, Rotate and Transform are labelled tiles like Studio's instead of a bare icon row. Next to them there's Geometric, Studio's dragger modes menu: Geometric or Physical, Collisions, Join Surfaces, Use Bounding Boxes and Snap to Parts, all saved with your settings. Collisions stops a dragged part against other parts instead of going through them, Join Surfaces welds a part to whatever it ends up resting on when you let go (one undo step), Use Bounding Boxes lands drags on a part's box instead of its exact shape, and Physical carries everything welded to what you drag and stops against the rest. Model gets Attachment, Constraint and Weld as split tiles with Studio's menus: Attachment and Bone, all 19 constraints in Studio's order, Weld and No Collision. Click a part to drop an attachment where you clicked, facing out of the surface like Studio's, or click two spots to join them; a rope or rod comes out as long as the gap and visible, a weld goes under the first part, each one is a single undo step. Esc leaves the tool, R turns the next attachment a quarter turn, M is Multiple Constraint Mode, H hides the key help, and the place's constraints and welds show as lines while the tool is on. Weld with several parts selected welds the ones that touch, like Studio. Texture puts a texture on the selected MeshParts from an image the place already uses or an asset id you copied, or takes it off. Studio's Texture is the AI generator, which has no public API, so that row is greyed with the reason. Home's Assets opens a new Asset Manager dock: every asset the place uses with what uses it (click one to select them), and your inventory through your key with Insert, plus search and refresh.
- **Make available offline keeps a script's whole asset path.** Classic gear like the Rocket Launcher writes its sounds in its scripts as `"rbxasset://sounds\\Rocket whoosh 01.wav"`, and the offline pack read script text up to the first backslash or space, so it asked for `rbxasset://sounds` or `sounds/Rocket`, said "couldn't be downloaded" and left the real file out. An asset string inside a quoted string now runs to its closing quote, with `\\` and escaped quotes read the way Luau reads them and backslashes turned into slashes, so it's the same file the place's Sounds point at and it gets packed. A path outside a string, like in a comment, still stops at the first space.
- **The maximize button restores again on Windows.** Once Home or the editor was maximized, its own maximize button in the title bar couldn't bring it back to a normal size: clicking it did nothing you could see, and only double-clicking the title bar worked. That's most noticeable after Close Place, since Home comes back maximized. GPUI's Windows backend always maximized when asked to zoom, where the Mac and Linux ones toggle. It restores a maximized window now and maximizes any other, so the button works both ways like the double click.
- **No more ghost tools after moving them out and deleting their model (#474).** Moving the Tools out of a Model and destroying the Model in one Command Bar run left the last Tool's mesh drawn where it was, in Edit and in Play, until you reopened the place. The 3D view keeps its own copy of the place and catches up from the run's change list, and it took the destroyed Model out before it had moved the later Tools out of it, so that Tool's children went with the Model in the copy and the view never heard they should stop drawing. It moves everything that's still there first and only then takes out what's gone.
- **Debug builds open Settings on a Mac again (#475).** A debug build crashed the moment Settings opened on macOS: wgpu's shader checker, unoptimised, recursed through our shaders deep enough to run out of the small stack macOS gives background threads, in the preview renderer Settings starts. It's compiled optimised in debug builds now, like the rest of the GPU stack. Release builds never had it.
- **Remove key works after an update on macOS.** Settings › Account › Remove key, and the bin on a saved account, failed with "delete password failed: -25244" once you'd updated RbxNative. Each build has its own signature, and the Keychain wouldn't let a new build delete an entry an older build wrote, even though it could still read it. When that happens it now removes the entry the older way, which the Keychain allows without asking.
- **The macOS menu bar greys out what you can't use.** In Offline mode the in-window menus greyed out Publish, Save to Roblox, Data Stores and the rest, but the same items in the macOS menu bar stayed clickable and only printed a warning, and the "coming soon" items were clickable there too. macOS asks the app whether each item can be picked and never looked at our own "disabled" flag, so those items now point at nothing and macOS greys them out like the in-window bar does.
- **A refused key says why (#468).** When Roblox refused a Game Settings save, it always said "This key needs universe:write", even on a key that has it, and the key check still showed it green. A key can hold a permission and still get refused: it's limited to other experiences, or the experience belongs to a group and the key was made on your own account. Now a refused save looks at the key and the experience and says which one it is: the permission is missing, it's only on other experiences (add this one on the dashboard), the experience is a group's (make the key under the group), or the key has everything and Roblox still said no, with Roblox's own message next to it. Play's sandbox rename says the same.
- **Command Bar code is highlighted in the Output.** The Command Bar colours your Luau as you type it, but once it ran, the code showed up in the Output as plain text. Now each run's row shows its code in the same monospace font and syntax colours as the Command Bar, from the theme you're on, so Studio Dark gets Studio's colours there too. A `--` comment still ends at its line even though the row squashes the lines into one. A run that errors or warns gets its code highlighted on those rows too. Plugin and app notes like "MCP server" stay plain, they're labels, not code.
- **Builds ride out a bad download.** The build fetches luau-lsp, cloudflared and slirp4netns and checks each against a pinned hash. Now and then GitHub's CDN answers with the wrong bytes, and the build used to stop right there with "does not match the pinned hash". A wrong hash gets retried like a dropped connection now, so it only fails if the file really changed upstream.
- **Editor warnings read right in the Output.** A warning the editor raises itself (an asset that didn't load, say) showed the word "warning" where a Command Bar run shows its code, with the message shoved to the far right, and clicking it put "warning" into the Command Bar. It's just the message now, left-aligned in the warning colour like Studio's, clicking it doesn't touch the Command Bar, and searching the Output for "warning" doesn't match every one of them anymore.
- **A "Roblox Studio Dark" theme, Studio's exact colours.** There's a fourth built-in theme now, next to Default, Light and High contrast, and it's Roblox Studio in dark mode down to the byte. I set real Studio to Dark and read every colour it uses straight out of the Command Bar with the documented `Settings().Studio.Theme:GetColor` call, all 130 of Studio's style-guide colours across every state, and mapped them onto our tokens. So the panels and menu bar are Studio's #191A1F, the fields are #282931, the borders #202227, the text #BCBEC8, the accent #335FFF, and the script editor gets Studio's own syntax colours. No binary was touched, just the public API. Pick it in Studio Settings › Appearance › Theme and it switches live like the others. I checked it side by side against real Studio dark: the panel, field and menu-bar backgrounds come out pixel-for-pixel the same.
- **The editor builds way faster in debug.** Editing one line in the editor used to mean waiting over two minutes for the rebuild, since `rbx_studio` was compiled optimised even in debug and optimising a crate that big means redoing most of it on every change. Now it's compiled unoptimised and a one-line edit rebuilds in about 19 seconds instead of 143. What actually needed the optimiser was the per-frame pixel work (the viewport's BGRA swap and blur, the UI canvas and plugin widget mattes, the blurred backdrop), so that moved into its own small crate, `rbx_pixels`, which stays optimised: unoptimised it's 10 to 35 times slower, around 70 to 280 ms a frame at 1080p. An edit in there rebuilds in about 13 seconds. Dependencies keep only line tables for debug info, and on Linux the debug info stays in `.dwo` files next to the objects instead of being copied into the binary, so a clean debug build is about 6 minutes instead of 9 and the debug binary is 0.8 GB instead of 2.4. Release builds use thin LTO now, which measured no slower to build than no LTO.
- **Four tested betas graduated out of Beta Features.** Local Run, the Performance heatmap's totals and model ranking, the Module require graph and Pseudo-localization are always on now, no switch to find. Every entry point shows without a beta set: Play (local) and the test controls on the ribbon and Test menu, the Run (local) menu item, the Remote Inspector, Leak Finder, Load test and MicroProfiler docks, Window's Require Graph and Localization, and the Total and Physics rows in the Performance view. An old config that had any of these turned off doesn't hide them, since nothing reads their switch anymore. Live co-editing and Update planning stay behind Beta Features, and Studio's own mirrored betas (UI Particles, Orthographic Camera, Next-Gen Draggers and the rest) are untouched.
- **The top menu dropdowns fold into submenus like Studio 0.748.** File had grown long enough to run off the bottom of a 1080p screen offline, so it groups the way Studio does: Import, Export, Place, Experience and Advanced each gather under one entry, and the open and save commands stay at the top. Window's two dozen docks sit under Studio's own category submenus (3D, Collaboration, Debug, Input, Localization, Performance, Script) with the everyday ones still on top, and Edit's inserts tuck under an Insert submenu. Every command is still one click deeper at most, keeps its shortcut, and is still a single row in the command palette.
- **Script Sync, the real Studio one.** Right-click a folder (or any script container) in the Explorer and there's now a Sync with Directory item. Pick a folder on disk and it writes every script out under Studio's own naming: plain `.luau` is a ModuleScript, `.server.luau` and `.client.luau` are Scripts with that RunContext, `.local.luau` is a LocalScript, and a script that has children becomes a folder with an `init.*.luau` inside. After that it's two-way and live: type in the editor and the file changes, edit the file and the script updates in the place, add or delete a file and the tree follows. If the folder already has scripts that differ when you start, it keeps Studio by default (set `RBX_STUDIO_SYNC_RESOLVE=disk` to keep the folder instead), and if the same script changes in both spots before a sync catches up the file wins and it says so in the Output. Right-click the synced root again for Stop Sync. This is Studio's built-in sync, not Argon or Rojo, so there's no project file, just the directory.
- **Team Presence is on by default now.** Seeing who else is in a place with you, where their camera and selection are, which script they have open, what they've edited lately and the "while you were away" catch-up, all of it used to wait behind a toggle you had to find. From 0.3.0 it starts on: open a place that already has a presence room and you just join it, and a place with no room still sends nothing until someone shares it. The data still goes through the hosted relay (a Cloudflare quick tunnel over the bundled cloudflared, no account), and every payload on the wire is sealed with a key derived from the place secret, so the relay only ever sees ciphertext. Turn it off in Collaborators whenever you want. Live co-editing, actually writing each other's edits as you go, stays behind Beta Features for now, since concurrent typing in one script still needs a real run to prove out.

## 2026-11-27

- **RbxNative stays open when Home sends you to key setup.** Closing Home counted as closing the last window, so the app quit before you could use the publishing wizard. Setup counts as a main window now, and if it can't open, Home stays up. Thanks abid3 (#422, fixes #440).
- **Rendering, ribbon and asset fixes from the second 0.3.0 re-test.** At 125% the ribbon fits every tab down to 1280 pt now: once folding our extras into More isn't enough, the tiles and gaps tighten a step instead of hiding Studio's buttons behind a sideways scroll, and the overflow chevron doesn't hang around after a refit anymore. Group, Ungroup and the solid modeling buttons act on a press even if they were drawn greyed a frame before the selection caught up. The classic Move arrows and the Scale balls are Studio 0.748's size now, measured in real Studio: the arrows start a bit off the pivot and reach about 23% of the view's height whatever the part's size (they were less than half that), with a thinner shaft and a smaller cone, and the balls are 3.3% of the view's height across. Quality 1 doesn't wash a big baseplate into the sky anymore: the low levels faded every pixel past their view distance, Roblox drops whole parts instead and so do I now. The log says which level is drawing and how much Neon glow it gets (none, reduced or full) every time it changes, by hand too. The offline pack fetches what can hold more references (models, font families) before plain files, so its total gets to the real number early and the count ends right on it, and the retired Gotham and Arial font files map to the Montserrat and Arimo files of the same weight. A failed stand-in says why now. A Toolbox insert aimed at a wall lands on top of it instead of half inside. And a camera look whose button-up went to another window ends instead of turning the view with every move.
- **App shell fixes from the 0.3.0 round 2 re-test.** The Windows build could crash with "panic in a function that cannot unwind" when its console pipe was gone: every print ignores a closed stdout/stderr now. Offline mode is one switch for the whole app, every window follows it live (Home, the editor, new windows), and the Toolbox reloads by itself once you're back online. Settings › Account's key card has a Remove key (asked once), which takes the key out of the keychain and the config so Home offers "Set up a key" again, and closing the wizard from Home goes back to Home instead of quitting. Home gets a Help menu on Windows and Linux, comes back maximized after Close Place with a normal smaller size to restore to, and View lists Remote Inspector, Leak Finder and MicroProfiler (still in Window too). Close Place closes the window you used it in when two editors are open, quitting no longer leaves empty recovery `.lock` files, and old ones get swept at launch. On the Mac the native menus show their shortcuts. You can rename a layout straight from the layout switcher (the pencil). Small ones: clicking anywhere on the Settings search box focuses it, Settings opens where you left it, "Play starting" is only logged once Play actually starts and the "Roblox is already running" dialog is logged, Output paths don't show doubled backslashes, the session log's size updates in Explorer while the app runs, and the Graphics quality slider reaches 21 from a click at the end and its number box takes typing. Open Game and Sync Shared stay on offline: they only work with local files.
- **Shift lock turns your character, and Play (local) is lighter on slow PCs.** With shift lock on, the camera locked and offset but the character kept facing wherever it last walked. Now shift lock (and first person) ask for camera-relative rotation the way Roblox's camera does, and the humanoid turns itself to the camera's facing every frame, standing or walking. I checked it in real Studio: the character is on the camera's new facing by the end of the frame the camera swung, so it's way quicker than the walking turn, and ours does the same. A game that turns the root itself every frame keeps the facing it set. On a weaker laptop Low Effort RNG lagged from the start: its Nextbot asks PathfindingService for a path every Heartbeat, and each request walked the whole place for characters and set up a slot for every grid cell before looking at any. A character's collider volume was summed again every physics substep (a mesh one goes tetrahedron by tetrahedron), streaming piled up the same area every look, and class lookups went through a slow hasher. All cheaper now: the game's step is about half what it was (Luau about a third) and the slow frames are a lot rarer. Quality levels 1 to 4 also drop sun rays and depth of field along with bloom, like Roblox's low levels.
- **Game input fixes from the 0.3.0 round 2 re-test.** On Windows the game view never took the keyboard in Play (local): starting Play didn't focus it, and clicking the hotbar or the Esc menu stopped the click before the view got focus, so keys went to the Command Bar or wherever focus was before. Play focuses the game view when it starts and on any click in it now. Shift+1 on Windows also comes in as `!` with no Shift, which let go of LeftShift halfway, so a shifted key only ever presses Shift now. A game TextBox gets focus where it's drawn at 125% and on a Retina Mac: the game GUI was laid out in device pixels while clicks and the game itself work in points, so at 2x it was drawn half size and the click landed somewhere else. It lays out in points and is drawn scaled up now, checked at 1x, 1.25x and 2x (text is a little soft at 2x, it's rasterized at point size for now). On a Mac AZERTY, Shift+: types `/` and opens the chat now, and the key that sits where Slash is does too. The camera acting like the right button was stuck on Mac: Shift leaked into the game while the chat or the menu had the keyboard and turned shift lock on, and a Ctrl+click's release could come back as a left-button release. Buttons are let go when the window loses focus and on any move with no button down, and Shift stays out of the game while a core GUI has the keys. The Command Bar keeps Studio 0.748's keys (Enter adds a line, Ctrl+Enter runs, checked in real Studio), and `InsertService:LoadAsset(id)` and `game:GetObjects("rbxassetid://id")` work in Edit, through the same download the Toolbox inserts with, parented to nil like on Roblox.
- **Dropping a .rbxm on the editor inserts it (#442).** Dragging a .rbxm or .rbxmx from your file manager onto the window did nothing you could see: it went to the 3D importer, which only takes FBX/glTF/OBJ, and the "not a file Import takes" error landed in an Output dock that was shut in your layout. Now a model file goes in like a Toolbox insert: no upload so it works offline, one undo step, the new stuff gets selected and lands on whatever you're looking at. Binary and XML both, and several files at once. There's an Insert from File… now, where Studio 0.748 has it, in the Explorer right-click menu (into the row you clicked) and under File next to Import 3D (into the selection). A model inserted outside Workspace keeps the position it was saved at. A .rbxl dropped on the window opens it like File › Open, and a file that can't be read says why in Output, which opens itself when an insert or import fails so the error doesn't go unseen anymore.
- **Classic gear files come back.** Old places with the classic Sword, Rocket Launcher and friends warned that `rbxasset://fonts/sword.mesh` (and `SwordTexture.png`, `rocketlauncher.mesh`, `GunWaitCursor.png`...) isn't in the content package, and the gear showed up bare. No Studio or client package has had those files for years: in June 2009 Roblox uploaded each one from its own account as a public asset whose description is the old path (`\fonts\sword.mesh`), in a couple of tight id runs. The store search only finds the sounds, so I walked those id runs through Roblox's public asset details with a small script (`scripts/legacy-content-scan.py`) and ship what came out as a list: 265 paths to ids, nothing else, the bytes still come from Roblox when a place needs them. A path the list doesn't have still goes through the Creator Store search, then the old substitutes. 19 of the 20 classic gear paths from the reports now resolve (`fonts/superball.mesh` never got uploaded). Files land in the cache under their old path, so offline works after one online load and Make available offline keeps them. Also fixed Make available offline cutting `rbxasset://sounds/Rocket shot.wav` at the space when the place stores it as a plain string.
- **Second round of Local Run re-test fixes.** FocusLost printed the old Text after you typed into a box and hit Return. That wasn't the Mac IME at all: game scripts cached `script.Parent.Text` the first time they read it, because `script` wasn't on the compiler's list of globals that can change, so any `script.X.Y` read stayed stuck at its first value. Fixed for every platform. Marked text from an input method is committed before the Return or Tab that ends it now, and Escape throws it away. Characters that arrive with no key (Windows Unicode injection, on-screen keyboards, RDP) also tap their KeyCode, so `1`, Tab and friends reach the game like a real key. The orthographic camera turning into a grey/dark split: an orthographic view drew what was behind the camera too, so once the camera looked a bit up the baseplate behind it covered the character. A place camera clips at its eye like Studio's, and a scene rebuild doesn't drop that anymore. Where the near plane cuts the ground away (close in, or looking up) you get the sky straight ahead of the camera as one flat colour, like Studio 0.748, instead of black. Run (local) shows StarterGui like Studio's Run, the game's GUI stays up under the Esc menu, dimmed by its backdrop the same amount Studio dims it, and opening a cloud place doesn't write a presence key or start hosting anymore: it happens when you share the place from Collaborators or publish with presence on, and a key that's already saved on Roblox is just joined.
- **More fixes from the 0.3.0 Windows and Mac re-test.** Home and Model fit a 1920 screen at 125% and a 1600 pt Mac again. I measured Studio 0.748 at 1920, 1600, 1536 and 1280 wide: it never shrinks or stacks its own buttons, Home and Model are full tiles at every one of those, and when a tab doesn't fit it just scrolls sideways with the wheel. So Studio's buttons stay full tiles here too, and only our own extras fold into a More dropdown when there's no room: Home's Layers, Loren, Data Stores, Update Planning, Pre-publish and Security Audit, and Model's Sun tool. It goes back to full tiles as soon as the window has room, and past that the ribbon scrolls with the wheel or the chevrons. Game Settings stays in File › Experience Settings only, that's the only place Studio 0.748 has it (no ribbon button on any tab). The account card on Home opens Settings › Account, and Test › Offline is a dropdown now with its status, Make available offline, Open offline folder and Remove offline data. The offline counter doesn't promise a total it can't know yet: it reads 25/72+ while nested models are still turning up assets and lands on what actually got downloaded. Cancel on the beta restart prompt brings Settings back instead of leaving it closed, deleting a saved layout asks once more before it goes, and three Part inserts in a row stack straight up like in Studio instead of the third sliding off to the side. The session log has a line for every menu, ribbon and shortcut command, every window opened or closed, the save prompt, and Play and Local Run starting and stopping. On Windows, the first click after typing in the Command Bar isn't eaten as a window drag anymore, and clicking Cancel on a dialog doesn't show up in the 3D view behind it. On a Mac, plugin discovery runs off the main thread, so the Documents folder permission prompt can't freeze New from template at 10%.
- **Editor chrome fixes from the 0.3.0 re-test.** The version is 0.3.0 everywhere now (About, the Mac Info.plist, the User-Agent), and the Windows exe finally has a version in its file properties. The Help menu works from Home, so About and the logs folder are there on a fresh launch. Layouts: a space in the switcher's name field doesn't close it anymore, you can rename a saved layout from Settings › Layout, and switching away from an arrangement you never saved keeps it as "Custom (unsaved)" in the switcher instead of losing it. The ribbon sizes buttons to their labels (no more "Data Stor…") and shows a chevron at each end when a tab doesn't fit, so the hidden buttons are one click away. Test › Data and the player count are dropdowns like Studio's, so Live is never one stray click away, and long tooltips wrap instead of running off the window. The Offline pill takes clicks on Windows, every dock toggle on the ribbon has a tooltip, and offline the File menu says "You're offline" on the row itself so it fits a 1080p screen. Save to File As opens in the folder you last saved to (or Documents), not a temp folder. Settings search finds beta features. On Mac, opening a .rbxl from Finder or `open -a` loads it. Insert Part lands on the part you're looking at even when it's selected, isn't lifted out of the Terrain's box, and every new one is called Part like in Studio. Closing a place cleans up its recovery lock file, Home rechecks your key when the network comes back, Close Place brings Home back maximized if the editor was, a request refused offline fails at once instead of retrying 4 times, and My Games doesn't look up the same place's universe again on every refresh, which is what ran into HTTP 429. And offline, the account card in Settings and on Home keeps your name instead of turning into "Your key".
- **Local Run fixes from the 0.3.0 re-test.** Clicking a game TextBox focuses it again without wiggling the mouse first, and what you type comes from your keyboard layout (and the emoji picker, input methods and so on) instead of being guessed from the key, so a Mac AZERTY or an é types what it should, in TextBoxes and in the chat. A focused TextBox gets `/` and Escape like in Roblox, and ContentText is filled in, so FocusLost sees both. In the command bar during Play, `game.Selection` works, errors read like Studio's (no more `__mlua_index` lines) and each print is its own Output row. The edit-mode error showing twice around Stack Begin/End stays, that's what Studio does. The mouse wheel does nothing with an orthographic camera now, same as Studio. In Server & Clients, closing a detached window (its X or its tab's ×) closes that player, or ends the test for the Server one, and Stop closes detached windows too. The Server view doesn't draw StarterGui anymore, the "Playing as Player1 to Player2" note goes to the Server tab's Output, and the Esc menu packs tighter in a short view so your player isn't hidden behind the buttons.
- **See-through Neon and the hover outline fixed.** A see-through Neon part washed out: dark grey turned light grey, blue went cyan and orange went yellow. I measured Neon at Transparency 0.4 in Studio 0.748 over black and over a grey wall, and Studio blends it in the square root of the light rather than in the light itself, so a dark Neon stays dark over a bright background. It's drawn that way now and lands within a few levels of Studio on every colour I tried. It was the same on every OS, not only Windows. And on a GPU where the quality level drops out of multisampling while you work (that AMD laptop iGPU), the hover outline, the selection box and the move handles kept their old sample count, so every frame after the switch failed with an "Incompatible sample count" error and the viewport froze, probably what left the hover ruler stuck where a click ended. They follow the quality level now. Negate was fine: Studio 0.748 keeps the Part too, tagged rbxNegated at Transparency 0.5, and I checked that both ways with a Union in Studio. Neon also depends on the graphics quality level, which is probably why it looked worse on that laptop than on the Mac: the auto level drops a lot lower on an iGPU. I stepped Studio 0.748 through all 21 levels with the same Neon parts. Studio has no glow at all up to 5, a fainter, softer one from 6 to 11 and the full one from 12. Ours came on at 5, looked the same at every level after that, was too red on orange and cut off short. It follows Studio's three steps now and clamps the colour that goes into the glow like Studio does, so orange glows orange and the glow lifts blue's middle to Studio's lighter blue (green 156, was 113) and orange's to 250 (was 238). It also stopped leaking extra glow at every edge and fades out about as far as Studio's. At levels 1 to 5 orange really is plain yellow with no glow, Studio included. Second pass on the retest: with no BloomEffect, or a disabled one, Studio glows exactly like Intensity 1, Size 24, Threshold 2, not the class defaults we fell back to, so we do that now. Plain bright stuff glows like Studio too, a sky pushed up by ExposureCompensation 2 reads red 234 against Studio's 237 (was 216). The full glow grows with the window height like Studio's and the reduced one (levels 6 to 11) stays the same size in pixels, which is what Studio does, I measured both at five heights. Studio drops the sky reflection up to level 5 and brings it back in steps from 6, so a black wall reads (1, 1, 1) at 5 and see-through grey 60 Neon over black reads 16 instead of 21 (Studio 14). Without glow Studio tops out at 253, not 255, and only the glow lifts it to 254 or 255, ours does the same now. And the session log says which quality level Automatic picked, once each time it changes.
- **HiDPI handles and a 3D view that doesn't vanish.** The move, scale and rotate handles' minimum size counted device pixels, so at 200% scaling they came out half the size Studio draws them, and the hover ruler's lines were half as thick; both go by logical pixels now. In a small window, or one GPUI thought was a big HiDPI screen, the docks used to squeeze the 3D view down to nothing. Now it keeps a minimum size and the docks shrink first, and on X11 or XWayland with no Xft.dpi the editor uses scale 1 (or GDK_SCALE) like GTK apps instead of guessing from the monitor's physical size. Same fixes as 0.2.4.
- **Fonts and Neon like Studio again.** A few Enum.Font values (Arial, Builder Sans and friends) fell back to a system font on Macs, and anywhere without a Roblox install or Sober to borrow from. The Studio version I asked the CDN for had stopped moving months ago, and that old fonts package has no Arimo or Builder Sans in it. I ask the same endpoint Vinegar uses now, once per run, and offline the last package I downloaded still answers. Legacy fell back too: it uses the same file as Arimo now and only the first family to load got it. `Font` also writes the same `FontFace` Studio does for every member (Arial stays `Arial.json`, Gotham stays `GothamSSm.json`, both still drawn in Arimo and Montserrat). Neon squares its colour like Studio: a dark grey Neon part was light grey and the glow was way too strong. I measured a grey ramp and five colours in Studio and the middles and the glow land within a few steps now. Orange Neon really is near yellow in the middle in Studio too, only its glow is orange. Also fixed a speckle of brighter pixels on opaque Neon seen at an angle.
- **Fixes from the 0.3.0 Windows and Mac test runs.** Insert Part lands where Studio puts it now: always in Workspace, on whatever you're looking at, snapped to the grid, and stacked on top when the spot is taken. I measured it side by side in Studio 0.748. Union, Intersect and Negate take a MeshPart built from an EditableMesh, and a deleted IntersectOperation doesn't come back as a ghost when the next mesh loads. MeshSize reads the size a Studio-saved MeshPart really has instead of 0, 0, 0. Opening a cloud place you didn't touch doesn't ask to save on close anymore, and a new place from a template stays untitled until you save it, no more Baseplate 3.rbxl piling up in the places folder. Ctrl+Shift+S (Cmd+Shift+S on Mac) is Save to File As. The File menu fits on a short screen, the Properties header says "Properties - Part \"Part\"" like Studio, and the restart prompt after a beta switch comes up in front of Settings. Offline, the pill shows on Home too and opens Settings › Account, Add by link is greyed with a tooltip on every OS, and going back online rechecks your key and refetches the decals and meshes that failed. The Offline tile says Ready once the pack is done. Remote Inspector, Leak Finder and MicroProfiler are in the Window menu (with the Local Run beta on), where the new Studio layout has them. Every request's User-Agent has the real app version. There's a session log in the logs folder on every OS now, rolled at 8 MB, and Help › Open Logs Folder takes you there. And the test builds and the release ship LICENSE.txt and THIRD-PARTY-LICENSES.html.
- **Raw mesh inserts sized like Studio.** A Mesh asset inserted on its own (insert_asset, or a Toolbox item that comes down as a bare mesh) landed at 4×1.2×2 with the mesh squashed into it, because its size went under a property name nothing reads. It's the mesh's own extent now, same as Studio's CreateMeshPartAsync gives, and a mesh past 2048 studs on any axis gets Studio's "Mesh extents size too large" error instead of a part Studio can't make. The Toolbox Meshes sizes from the Windows run (349×776×510 for anime_hair_3, 0.22×0.49×0.27 for Tied Hair) are just what those assets are: Studio's Toolbox drops the same ones in at exactly those sizes, I checked side by side.
- **Local Run fixes from the Windows and Mac test runs.** Play (local) doesn't touch your real DataStores anymore unless you ask: Test › Data has a Live setting now, like Studio's "Enable Studio Access to API Services", it's off by default and the first live run asks before it starts. Keys go by where they are on the keyboard like Roblox's KeyCodes, I checked every AZERTY key in real Studio, so 1 to 0 equip tools on a French keyboard and `!` is Slash. A TextBox gets what you actually typed (é, à, the AZERTY letters) and Ctrl/Cmd+V pastes into it and into the chat bar. Tab toggles the player list, Shift+: opens the chat on AZERTY, the Esc menu's People list scrolls instead of getting cut off on a short window, and the hotbar label uses Studio's font and size so "TestTool" fits on one line. The Command Bar runs in the game during Play like in Studio (the server, or the client you're looking at, Server & Clients tabs too), has `WaitForChild`, reaches every service Studio's edit DataModel has by name (`game.Selection`), and doesn't show `__mlua_index` frames anymore. An orthographic game camera stays at its OrthographicSize instead of zooming way in, the wheel doesn't change it, same as Studio. Stop ends the game in Studio's order: PlayerRemoving with the character still there, BindToClose with the players still in Players, then the characters leave without being destroyed, so a loop reading HumanoidRootPart doesn't error. Server & Clients says "Playing as Player1 to Player2" now.
- **Top bar reorganised like Studio.** Same look, same tabs, but the ribbon is laid out the way Studio 0.748 does it now, so coming over from Studio you find things where you expect them. I measured every tab, group, button and dropdown in real Studio and moved ours to match: Align and Effect on Model, Import on Home, Format and Command on Script, Character, Setup and UGC Validation on Avatar, with Studio's names. Our own stuff sits next to whatever it's closest to. The menu bar is Studio's too now: File, Edit, View, Plugins, Test, Window, Help, and every dock is in Window. And there's a layout switcher at the right of the tabs: pick a saved layout, save the current one as new, or manage them, in one click.

## 2026-11-26

- **EditableMesh follow-ups.** `CreateEditableMeshAsync` and `CreateEditableImageAsync` check who owns the asset now, like Studio: you, a group your key can manage, or the experience's owner, in Edit and in Play (local). I keep the answer on disk so offline still knows it, and offline with nothing kept the load fails like Studio's does with no network. MeshParts and SpecialMeshes inside a ViewportFrame draw as their real meshes with textures instead of grey boxes, so OpenArena's bot heads and menu banner show up. A textured Neon MeshPart doesn't glow anymore and a see-through one keeps its texture's alpha, I checked both in real Studio, that was OpenArena's white muzzle flash. And the "Maximum event re-entrancy depth exceeded" spam is gone, the cap only counts a handler firing its own event now.
- **Windows and macOS CI green again.** Remote play on Windows dropped the connection with os error 997 now and then: Winsock doesn't like a socket whose read timed out, so on Windows the relay's sockets are non-blocking and wait out the tick themselves. The HttpService test's little server now reads the whole request before answering, Windows reset it otherwise. And the fidelity test skips a GUI scene whose font no source has (Builder Sans isn't in Studio's packages, only in an installed client), since its text comes out in the OS's own font, and skips the whole run on a GPU that starts with small materials (WARP on the Windows runner draws 256 px ones, the goldens are full size).

- **Textured MeshParts and see-through Neon like Studio.** An opaque textured MeshPart showed its colour wherever the image was clear, Studio shows the image's own colour there (black for most). Only a body part of an R15 rig shows its Color through, I tried a rig head, the same head loose, renamed and under R6 in real Studio. A see-through Neon part was way too bright and had the same glow as an opaque one, now it matches Studio's brightness and doesn't glow at all, ΔE 0.1 at Transparency 0.4 against 15.4 before. That was the coloured rim round OpenArena's flashes.

## 2026-11-25

- **EditableMesh and EditableImage for real.** Scripts can make them now, in Play (local) and in the command bar and plugins. Every AssetService constructor is there (from nothing, from an asset id, from another editable, `CreateMeshPartAsync` and `CreateDataModelContentAsync`), plus every vertex, face, normal, UV, colour, bone and FACS method, the batch calls, raycasts and closest-point queries, and EditableImage's pixel buffers and draw calls. The viewport redraws whatever a script changes, live. I recorded goldens for every method from a real Roblox server and client, so the ids, the errors, how a quad gets split and the blend maths match. I checked Edit in real Studio too: there the editables work without the Local Run beta, there's no memory budget and a fixed-size mesh can still grow, so ours do the same. OpenArena's weapons, pickups and ejected brass, which get rebuilt every frame, show up and animate in Play (local) now.
- **One permission model for AI assistants and plugins.** Settings › Permissions shows what every agent may do and lets you change it: MCP clients get Studio's MCP Permissions shape (Safe, Balanced, Full access, then Custom, Deny or Allow per capability), and each plugin gets its own card with its capabilities and the HTTP hosts it asked for. Roblox plugins now ask before they inject scripts into your place, like in Studio, and HTTP answers moved out of the plugin's settings into the same store. MCP starts on Balanced like Studio does, so uploads and file access are off until you turn them on. I checked Studio 0.748's MCP Permissions tab, plugin manager and Beta Features side by side, there's no beta for this one.
- **Local Run (beta): play your place without Roblox.** Turn on "Local Run" in Beta Features and Test › Play (local) plays the place right in the 3D view on our own runtime, written from scratch. No Sober, no Studio, no sandbox publish, and it works with no internet. Real Play stays the reference, this is for testing fast and offline. Run (local) runs just the server, like Studio's Run.
- **Scripts, physics and characters.** Server and client Luau VMs on the same Luau version as Studio (0.748, with Roblox's flags), Rapier physics stepped the way Roblox steps it, Humanoids (walk, jump, climb, seats, swimming, R6 and R15), your own avatar when you're signed in (the cached one offline, the Rig Builder noob otherwise), our own PlayerModule and Animate, terrain collision and water, constraints and movers, unions, StreamingEnabled. I recorded about 3,500 goldens from a real Roblox server and client and checked ours against them, 56 rows are still off (mostly buoyancy, pathfinding and terrain edges), listed in `docs/research/local-run/CONFORMANCE.md`.
- **The game API.** 74% of what game scripts can reach (66% of functions, 74% of events, 79% of properties), every service a game normally touches: DataStores and MemoryStore (live when you're online, local when not, read-only guard for your real games), HttpService, MessagingService, test purchases, badges, teleports, TweenService, TextChatService, pathfinding, Input Actions, drag detectors, EditableImage/Mesh, video and text-to-speech. What's in and out is in `docs/research/local-run/COVERAGE.md`.
- **Looks and sounds like the real client.** Lighting, sky, materials, shadows and particles fitted to the real client scene by scene (mean ΔE 1.55 over 76 scenes), runtime GUI with our own clean-room core GUI (health, backpack, player list, chat bubbles, menu), and real 3D sound.
- **Server & Clients.** Test › Server & Clients starts a server and 1 to 8 players, each in its own tab you can detach, like Studio's Clients and Servers. Collaborators can join your run as players over the co-edit room. The Network Simulator shapes Local Run too (latency, jitter, loss, Roblox's remote limits).
- **Tools for debugging a run.** A Remote Inspector (every remote call per player, its size and rate, flagged over Roblox's limits), a Leak Finder (connections, nil-parented instances and tables that keep growing), the MicroProfiler and ScriptProfiler, bot players for load tests (`rbxlua loadtest` and the Load test dock), record and replay (`.rbxnrec`, divergence checked every frame) and whole-game integration specs from `rbxlua test` (see `docs/testing.md`).
- **Make available offline.** Test › Offline packs a place's meshes, textures, sounds, animations and packages so it plays with no network.
- **Orthographic cameras in Local Run's Play.** With the Orthographic Camera beta on, a game's camera set to Orthographic draws flat over black in Local Run like it does in Studio's Play, and `WorldToViewportPoint`, `ViewportPointToRay` and friends project the way Studio's do in all four OrthographicModes. I measured it in real Studio Play: with the beta off Studio ignores the `ProjectionType` write, so we do too. `DiagonalFieldOfView` and `MaxAxisFieldOfView` read and write like Studio's (its diagonal isn't the real diagonal angle, it squares the tangent, I checked at two window sizes), and viewport rays start on the near plane like Studio's.
- **Offline mode for the whole app.** With no internet (or the Offline mode switch in Settings › Account, or `RBX_NATIVE_OFFLINE=1`) every request goes through one gate that says no right away instead of hanging, and an Offline pill sits in the title bar. I ran the whole editor with no network at all: it starts in about 7 s, Home, My Games, recent places, Free kits, the Rig Builder, Play (local) with your cached avatar and the plugins you have all work. What needs Roblox says so in plain words now instead of a raw error chain: the Creator Store search in the Toolbox and in Popular plugins, a plugin install, your key's status on Home. The Free kits downloads used to go around the gate, they don't anymore.
- **Local Run takes places that saved no Players service.** A live game always has one, so Play (local) makes it instead of refusing to start.
- **Solid modeling on meshes (beta).** Turn on "Solid Modeling On Meshes" in Beta Features and Union, Intersect and Negate take MeshParts, carved as their real triangles. A mesh that isn't a closed solid gets Studio's own "The mesh has non-manifold geometry and cannot be used in solid modeling." One thing works differently on purpose. Studio 0.748 turns a mesh union into a MeshPart whose shape only lives in memory: it can't be separated, and it saves and reopens as a plain box, .rbxl or .rbxlx. Ours stays a union with the MeshPart in its tree, so the shape saves, Studio opens it with the same geometry, and Separate gives the MeshPart back here and in Studio. With the beta off a MeshPart still carves as its box.
- **Offline greys out what needs Roblox.** With no network, Save/Publish to Roblox, Publish All, Link to Roblox Place, Version History, Game Settings, Data Stores, the imports (they're uploads), Upload Item and Explorer's Reimport are greyed out with a "You're offline" tooltip, in the menus, the ribbon, the command palette and the Explorer menu. Home does the same for New experience, Add by link, opening a game you never downloaded, Open every place, Configure and Archive. The MCP server's asset tools, `http_get` and starting Play answer "You're offline" right away. It all comes back on its own a couple of seconds after the network does. Ctrl+S still saves the file on this computer like always, and on a place linked to Roblox it now says Roblox didn't get it.

## 2026-11-24

- **Layered clothing from Studio-saved places fits in the 3D view.** Newer Studio saves a WrapLayer's and WrapTarget's cages as `CageMeshContent` and `ReferenceMeshContent` instead of the old `...Id` names, so the viewer and the avatar builder didn't find them and left the garment unfitted. Both read either name now.
- **Selection boxes, spheres and handles fade like Studio, and variant textures sit right on balls, cylinders and corner wedges.** I measured both in real Studio. A see-through SelectionBox, SelectionSphere, Handles or ArcHandles was way too solid because we drew its back side too, now it's within 0.04 alpha of Studio on average (was 0.18). SelectionSphere is as wide as the part's smallest side like in Studio, it used to be way bigger, and its outline is the thick band Studio draws (from 0.8 stud inside the sphere to 0.2 outside, so a small one is a full disc) instead of a thin line, at the same brightness. A MaterialVariant on a ball, cylinder or corner wedge now starts and runs the way Studio lays it out instead of centred and mirrored, and the corner wedge's back slope isn't upside down anymore.
- **Next-gen draggers hide the rest while you drag, and their arrows are Studio's size.** With the Next-Gen Draggers beta on, dragging a plane square, an arrow or a ring now leaves just that handle up, the held ring drawn whole, and the trackball hides all the rings, same as Studio. I read the arrows and squares straight off the adornments Studio draws them with: the arrows don't start at the part's surface, they start a fixed 0.7 handle units out of the pivot whatever the part's size, rotation or selection, so I fixed our gap and the shaft, head and square sizes to match.
- **Check Avatar Item catches degenerate triangles and cages that don't fit.** Three of Studio's checks that only ran on Roblox's side work here now: degenerate triangles, mesh outside the outer cage, and outer cage too far from or inside the mesh. Same messages as Studio 0.748, same limits as Roblox's docs (65% outside, 0.6 studs, 30% inside), and with the Visualizing UGC Validation beta they draw where they failed like Studio does. I checked them against Studio on a real hat mesh and on Roblox's leather jacket with its cage pushed out by known amounts. The outside share and the max distance match. The inside share still comes out lower than Studio's, so that one can miss a fail Studio would give. Also fixed: Studio-saved layered items lost their cages here, and the cage UV check flagged real cages just because their vertices were in another order.
- **The selection outline sits where Studio puts it among adornments again.** Since the adornment blending fix, handle adornments were drawn over the selection and hover outline. Now it's like Studio: the outline goes over depth-tested adornments, under AlwaysOnTop ones, and fades to a fifth where the part's edge is behind a part or an opaque adornment. The move/scale/rotate handles don't get covered by adornments behind them anymore either. I checked each case side by side in Studio.
- **Big video uploads don't eat your RAM anymore.** Uploading a video used to load the whole file into memory, twice, so a 1 GB video took about 2 GB of RAM. Now the length and size are read straight off the file and the upload streams from disk: a 1 GB video peaks at 6 MB, same for a 3.5 GB one. Import 3D's images stream the same way.
- **Credits for everyone whose stuff we ship.** There's a CREDITS.md now with every font, icon set, model source, data file and bundled program we use, who made it, the licence and what it's for, plus the people whose ideas we built on. Same list in the app under Help › About RbxNative, with links. Every package also carries a `licenses/` folder with the texts the fonts, Lucide, Twemoji and friends need to travel with, and Free kits cards show each model's actual artist instead of just Poly Haven.
- **Orthographic cameras in ViewportFrames, checked.** With the Orthographic Camera beta on in Studio I put an orthographic Camera in a bunch of ViewportFrames, every mode and size, camera under the frame and in Workspace. Studio still draws them in perspective at the camera's FieldOfView, so ours already matched and now there's a test pinning it. Play's camera is the real client's, so the only Play camera left to do is Local Run's.
- **Seeing where an avatar item check failed.** Turn on the Visualizing UGC Validation beta and clicking a finding in Check Avatar Item draws it on the item in the 3D view, same colours as Studio: the open edges of a mesh that isn't watertight, and the cage vertices whose UVs moved off the template. Checks Studio doesn't draw don't draw here either.
- **MaterialVariant alpha modes (beta).** Turn on "MaterialVariant Alpha Mode" in Beta Features and a variant's `AlphaMode` works like Studio's beta of the same name. Overlay shows the part colour where the colour map is see-through, TintMask only tints where it's solid, and Transparency cuts the surface out below half alpha. Opaque looks like it always did. I measured each one in Studio side by side. The AlphaMode row shows in Properties with the beta on, and the value saves either way.
- **`PyramidHandleAdornment` draws now.** It's live in Studio, so it's drawn next to the other handle adornments, with Sides (3 to 32), Size, Height, negative values, DoubleSided and AlwaysOnTop matching what Studio shows.
- **Handle adornments blend and stack like Studio, and variant textures start where Studio starts them.** I measured both in real Studio. A see-through adornment matches it within 2 levels now (it was 36 off on average), an opaque white one shows 223 like Studio's unless it's AlwaysOnTop, lines fade faster like they do there, and images take their Color3 tint. Adornments hide each other by depth, AlwaysOnTop ones stack by ZIndex then distance, and ties go to the newer one. A MaterialVariant on a block or a wedge tiles from each face's corner with Studio's directions, top, bottom and slope included, so a texture lines up with the part's edge instead of its middle.
- **Video uploads (beta).** Turn on "Video Uploads" in Beta Features and Import takes `.mp4` and `.mov` too (ribbon Import › Video, Model › Import Video…, or drop the file on the window). Before anything goes up I check what Roblox says it refuses (over 5 minutes, bigger than 4096×2160, 3.75 GB or more) and tell you the upload costs 2,000 Robux, which Studio doesn't. The video lands as a VideoFrame in the GUI you have selected, or in a new ScreenGui. If Roblox says no (account not ID-verified, too long, daily limit) you get that in plain words.
- **Reimport and Auto-Reimport (beta).** Turn on "Auto-Reimport" in Beta Features and a model you bring in with Import 3D remembers its file, like Studio's beta. Right-click it in the Explorer to Reimport, pick another file, or turn on Auto-Reimport, which reimports it every time you save the file in Blender or whatever you use, for this session. Matching meshes get the new geometry and keep your colours, collision settings and anything you put under them, new meshes are added, and the model stays where you moved it. Each reimport uploads the file again, same as in Studio, so the meshes get new asset ids.
- **Union, Negate, Intersect and Separate.** The Model tab has Studio's solid modeling tools now, with the same shortcuts (Ctrl+Shift+G / N / I / U, Ungroup moved to Ctrl+U like Studio). What we save is what current Studio saves, collision data included, so Studio opens our unions, can Separate them, and we Separate theirs.
- **AI assistants can cut holes now.** `SubtractAsync`, `UnionAsync` and `IntersectAsync` work in edit scripts and through MCP, same as in Studio: you get a new union back and your parts stay put. The modeling guide teaches doorways, windows and arches with them, and when framing with parts is still the cheaper call.
- **Studio's new camera and draggers (betas).** Turn on "New Studio Camera Controls" in Beta Features and the edit camera flies like Studio's beta: it eases up to speed and stops quick, the speed follows how far you are from what you're looking at (2.00x by default, right button + wheel changes it), the wheel zooms towards what's under the cursor, Alt + right drag dollies, and F glides in and frames the selection the way Studio does. Adaptive, FPS and Orbit are under the view cube. "Next-Gen Draggers" gives Move and Rotate Studio's new look: its colours, smaller handles, plane squares to drag along two axes, a view ring and a trackball. I measured all of it in Studio 0.748 with the betas on and off.
- **A Command Bar script that selects something and moves the camera moves the view now.** `game.Selection:Set` in the same run as a `CurrentCamera.CFrame` or `Focus` write left the view where it was, because the selection change threw away everything else the run had changed (it also never made it to undo). Studio keeps the camera exactly where the script put it and never moves it for a selection, and so do we now. Also, a camera key held while something else takes the keyboard (click the Command Bar mid-flight, say) doesn't leave the camera flying on its own anymore.

## 2026-11-23

- **Connecting Claude or another AI to RbxNative is a couple of clicks now.** Settings has an AI assistants page (also File › Connect an AI Assistant): the MCP server's status and switch, which clients are attached and their last call, Test connection, and copy-paste setup for Claude Code, Claude Desktop, Cursor, VS Code and any other stdio client, plus Add to Claude Desktop that merges the config for you. The MCP server isn't a beta anymore, it's a normal setting and on by default.
- **Building skills for AI assistants.** Six guides the MCP server hands out (modeling, modular kits, colour, lighting, level design, importing), using Kenney's CC0 kits as the style reference, so an AI builds stuff that actually looks good. Every Luau snippet in them is run by a test so they work as written.
- **Way lighter when you're not doing anything.** With the pointer resting on something at launch, hover fades kept restarting every frame and the whole window redrew nonstop (78% CPU on a big place in our test setup, 2.3% now). Undo steps, autosaves and the renderer hand-off also stopped copying the whole place every time: a copy went from 152 ms and +133 MB to 1.1 ms and +1.6 MB, so a long undo history on a big place doesn't eat GBs of RAM anymore. Selecting lots of stuff is faster too.
- **Collaborators on other computers can reach your room again.** The quick tunnel for Team Presence died a few seconds after it opened, so only Studio on the same computer ever saw you. It stays up now.
- **Asset cache doesn't hand out half-written files.** Two loads of the same asset at once could read each other's half-written cache entry, which showed up as a broken animation once in a while.
- **An idle editor stays idle after a text field is cleared.** A search or filter field emptied by the app while you weren't typing in it (the Toolbox does it on every switch between Creator Store and Free kits) kept an invisible caret blinking, redrawing the whole window twice a second: about 14% CPU instead of 4% with nothing happening, until the Toolbox was closed. Fields only blink while they have focus now.
- **Shareable bug repros from recorded playtests.** Right-click a session in the Playtests dock (or its "…") for Export repro…, which writes one `.rbxrepro` file with the recording, the place as it is now, the editor version and an optional note, and shows the file's size before you save. It says plainly that including the place shares all of it; a published place can be left out, and then only its id and a hash go in. File › Open, dropping the file on the editor or `rbxstudio file.rbxrepro` opens it read-only in a window of its own: the session is already shown on the timeline with its markers, its recorded errors, warnings, chat and marks are in Output with their times, and the sender's note is on top of the dock. A repro from another version, one without its place, or one whose place differs from your copy says so instead of failing, and one from a newer RbxNative tells you to update. Copy bug report (same menu, and on the repro's card) puts a short Markdown summary on the clipboard for Discord or GitHub: when, how long, players, deaths, errors and warnings with timestamps, and markers. The format is a plain zip with a versioned `repro.json`, see `docs/repro-format.md`.
- **Pre-publish check.** View › Pre-publish Check lists what would go wrong once players join, grouped by rule: broken asset ids (malformed, empty where needed, or that Roblox says don't exist, checked with read-only requests and kept for the session, "not checked" when offline), deprecated API (`wait`/`spawn`/`delay`, `Instance.new(class, parent)`, `:connect`, `game.Workspace`, methods the API dump marks deprecated), unanchored parts that fall at start (counted per model), DataStore and MemoryStore calls outside `pcall`, MeshParts over Roblox's 20,000-triangle limit, unions over 10,000 triangles, more than 30,000 parts or 250,000 instances, streamed parts indexed without `WaitForChild`, plus everything the Security Audit finds. Click a row to open the script at the line or select the instance; Rules explains each one. Save/Publish to Roblox runs it first (Skip check, Review, Continue, and "Don't ask again for this place"). `rbxaudit --prepublish [--offline] [--json] place.rbxl` does the same for CI and exits 1 on errors. Rules and thresholds are in `docs/prepublish-check.md`.
- **Free kits in the Toolbox.** The Toolbox has a Free kits tab next to Creator Store: CC0 model packs from Poly Haven with previews, open one, click a model to import it or tick up to 12 and import them in one go. Each one comes in as a Model named after it, scaled to studs, anchored, pivot on its base centre, with `Source`, `License` and `Author` attributes for the credit. Downloads are cached so a pack is only fetched once. Kenney packs work too but you download the zip yourself and hit Add pack (their site doesn't allow automated downloads), and a zip without a CC0 licence file is refused. Quaternius moved to its own non-CC0 licence and Poly Pizza needs an API key, so neither is listed. The MCP server gets `import_model` for the same thing (a local .glb/.gltf/.obj/.fbx or a kit model by id, at a position), and Edit-mode Luau has `Model:ScaleTo` and `Model:GetScale`. Kenney GLBs with their colormap next to them carry it on upload now, and meshes and SurfaceAppearance maps that Roblox's importer puts only in `MeshContent`/`ColorMapContent` show up in the viewport instead of grey boxes.

## 2026-11-21

- **Roadmap caught up with Studio 0.748.** I went through everything that changed in the API dump since Oct 19 in real Studio, not just the dump. `HandleAdornment.DoubleSided` and `ExplorerIconContent` on Folder and Model actually work there. Capsule parts, the Bezier and Spring easing styles, `Lighting.LightAttenuationMode`, the colour LUT on `ColorCorrectionEffect`, the new `ImageCombineType` modes and `SerializationService` are in the dump but do nothing yet (a Capsule still draws and collides as a block in Studio). ROADMAP.md has the full table, Studio's Beta Features list as of today, and an item for each beta we don't mirror yet. Every beta was then switched on in Studio and tried: what each one does live, which ones got built (UI Particles, Orthographic Camera, Luau Exports) and why the rest didn't is in there too.
- **Custom Explorer icons.** A Folder or Model with `ExplorerIconContent` set shows that image as its Explorer icon, like Studio does now. It's fitted into the icon square, folder colour tags don't recolour it (Studio's `IconTint` doesn't either), and until it's downloaded, or if it can't be, you get the normal class icon. Change it in Properties and the row updates right away.
- **`DoubleSided` on handle adornments.** Box, sphere, cylinder, cone and image `HandleAdornment`s are single-sided by default now, like in Studio: a transparent box doesn't show its far side, standing inside one you don't see it at all, and a single-sided image only shows from the side its `LookVector` points to. Set `DoubleSided` and you get both sides back. Before, every adornment drew both sides no matter what. Selection boxes and `Handles` don't have the property and stay two-sided.
- **Luau exports and cyclic requires (beta).** Turn on "Luau Exports and Cyclic Requires" in Beta Features and ModuleScripts can use `export local`, `export const` and `export function` like Studio's beta of the same name: the module hands back a table of what it exports, two modules that export can require each other, and reading an export of a module that's still loading errors the same way Studio does. Mixing `export` with a top-level `return` is a compile error, also like Studio. A ModuleScript that doesn't compile now fails like one that errors: its message goes to Output and `require` says "Requested module experienced an error while loading".
- **Orthographic place cameras (beta).** Turn on "Orthographic Camera" in Beta Features and the 3D view follows `workspace.CurrentCamera` like Studio's beta does: set `ProjectionType` to Orthographic and the view goes flat over black, `OrthographicSize` 40 shows 40 studs top to bottom, and `OrthographicMode` picks the side it measures (width, diagonal or the longer side). Zooming with the wheel writes the size back, a place saved orthographic opens that way, and a script switching it back to Perspective switches the view back.
- **UI particles (`ParticleEmitter2D`).** Put one under any GUI object and it emits like it does in Studio with the UI Particles beta on: in the 3D view's screen GUI, on the UI Editor canvas (live, not a still), and on BillboardGuis and SurfaceGuis. Every property is in: emission area and offset, angle and spread, speed, acceleration, drag, size, squash, colour, brightness, transparency, blend, rotation, LockedToParent, TimeScale and flipbooks, all checked against Studio 0.748 to the pixel where it could be. Particles draw right on top of their parent and under its children, follow the parent's rotation and UIScale, and get clipped by ClipsDescendants. Scripts can `Emit(n)` and `Clear()` from the Command Bar and plugins, and `Content.fromUri` works now so `TextureContent` can be set from a script. Turn on "UI Particles" in Beta Features to get it in the Explorer's insert list and the UI Editor's +, same as Studio.

## 2026-11-20

- **Discord and bug reports one click away.** Home has a "Join the Discord" card above the account card, and the "RbxNative crashed last time" notice now has Report on GitHub (opens a new issue, attach the log from Open log) and Discord next to Open log and Copy.

## 2026-11-19

- **Opening a place on Windows on ARM without a GPU driver doesn't crash anymore.** In a Windows 11 VM on an Apple Silicon Mac (VMware Fusion) every place, templates too, killed RbxNative the moment the 3D view drew its first part, with nothing written anywhere. There's no DirectX 12 driver in that VM, so the 3D view runs on WARP (Microsoft's software renderer), and on ARM WARP's shader compiler blows its own stack on our surface shader. On WARP on ARM the local lights' shadows are now left out, which is what tips it over, so the place opens and draws (slowly, it's a CPU renderer). Lights still shine, they just don't cast shadows there.
- **No GPU that can draw doesn't stop a place from opening.** When no adapter can build the 3D view (no driver at all, a GL-only driver, the renderer panicking while it builds), the place opens anyway: Explorer, Properties, scripts and saving all work, and the viewport says what it found and why it can't draw, with a hint about `WGPU_BACKEND`. Before, the place just failed to open, or the editor went down with it.
- **Crash logs.** A crash now writes `crash-<time>.log` in the config folder's `logs` (panic message, where, backtrace, version, OS and architecture, the GPU in use and the last output), and on Windows a native crash leaves a note there too. The next launch shows "RbxNative crashed last time" with Open log, Copy and dismiss. On Windows, where there's no console, everything RbxNative prints also goes to a `session-<time>.log` beside them. The last 10 of each are kept, and anything that looks like a key, cookie or token is masked. `rbxview --gpu-probe <place>` lists every adapter and opens a place the way the editor does, for checking a machine.

## 2026-11-18

- **Cloudflare rate limits and a dead ntfy.sh don't wreck Team Presence, Play or quitting anymore.** After a lot of relaunches trycloudflare started answering "quick tunnel provisioning failed with status 429" and every launch asked again, so it kept refusing for over an hour, and Play just failed with the raw cloudflared output. Now a 429 turns quick tunnels off for 5 min (doubling up to an hour if it keeps happening), remembered across launches and shared by Team Presence and Play, so nothing asks Cloudflare again before then. While the tunnel is off you keep hosting on 127.0.0.1, so Studio on the same computer still sees you, and the Collaborators panel says "Remote collaborators paused: Cloudflare is rate limiting this network, retrying in N min". Any other tunnel failure retries after 15 s, doubling up to 10 min, instead of tearing the room down every few seconds. Play says Cloudflare is rate limiting this network and when to try again. Quitting with ntfy.sh unreachable took over 3 s because it waited on the goodbye post, now it waits 300 ms at most and skips an extra lookup on the way out.
- **Studio on the same computer stays on 127.0.0.1, even after RbxNative crashes, and goes easy on ntfy.sh.** Kill RbxNative (no goodbye) and relaunch it, and Studio went for the dead host's trycloudflare.com address, so a store install asked for permission to reach it and sat on "Can't reach the rbx-native host yet" while the new RbxNative was already up on 127.0.0.1. The loopback port now answers with an id of the RbxNative install and its announcements carry the same id, so Studio knows a leftover address from its own computer and keeps waiting on 127.0.0.1. A request still queued for a host Studio already left is dropped and asked again, which was the one 26 s rejoin in six. Studio also drained ntfy.sh's per-address budget (429s right after a few relaunches), and once that happened RbxNative couldn't even start hosting. Now the plugin doesn't touch ntfy at all while 127.0.0.1 answers, reads it every 5 to 30 s while it waits (was every 3 s), and holds off for the Retry-After or 30 s doubling to 5 min after a 429. RbxNative hosts on the loopback port even when ntfy refuses, and keeps retrying its announcement with backoff instead of tearing the tunnel down after three tries. The Team Presence plugin needs a new store release for this.
- **A viewer on a GPU it was handed skips the out-of-memory walk.** The
  hidden editor behind Settings from Home builds on wgpu's no-op device,
  which never runs out of memory, so it now builds once at the starting
  quality rung instead of going through the step-down ladder meant for
  a real GPU.
- **Docked tool panels stay put.** Collaborators, Terrain Editor, Toolbox
  and the other panels that start shut got dropped from their dock on
  launch, and the next settings save wrote them down as closed even
  though you never closed them. They open where you left them now.

## 2026-11-17

- **Studio sees you right away when you open the place in RbxNative.** On the same computer Studio said "Connected · 0 rbx-native" about 4 s after RbxNative opened, but you only showed up 10 to 30 s in. RbxNative joined its own room only after its tunnel was up and announced, and Studio doesn't need either of those. Now it joins on the loopback port as soon as the room is up, and the tunnel comes up in the background for collaborators on other computers.
- **Team Presence starts when the key shows up late.** If the Keychain answered after launch, or you saved a key from Home with a place already open, Home got the key but Team Presence stayed on "sign in" until you restarted. Open editors now retry presence as soon as the key is there.
- **Studio gets back to RbxNative in seconds, and stops asking.** Quit and reopen RbxNative and Studio's Team Presence plugin used to sit on "Waiting..." for up to a minute, then ask again whether it could reach a brand new trycloudflare.com address, so nobody at Studio meant no rejoin at all. RbxNative's own check that the new address existed made Cloudflare's DNS remember it as missing for a minute; it now asks Cloudflare's name servers directly, so the address goes out about 8 s after the tunnel starts. And with Studio on the same computer, the plugin now talks to RbxNative on 127.0.0.1, which Studio asks about once, so it reconnects by itself about 5 s after RbxNative opens, before the tunnel is even up. Someone in RbxNative on another computer is still reached through the tunnel, so Studio asks about that address each time they open RbxNative. Needs the updated plugin.

## 2026-11-16

- **Polish from the Mac and Windows test runs.** The graph view follows the
  theme (canvas, nodes, pins and headers, light themes too) and says
  "syntax error on line N" instead of "no errors" when the script won't
  parse. Manage Plugins uses the same toggles as Settings. A plugin's
  own UI parented to nil (F3X's dock, Lemonade's widgets) no longer marks
  the place unsaved or draws a stray strip over the viewport, and
  `Destroying` fires before an instance goes, so Fusion plugins clean up
  without "Parent property is locked" errors. Network Reset goes back to
  Off. Clicking a breakpoint in the gutter removes it. Theme changes made
  from Settings restyle the open windows right away. Idle tabs stay
  readable on see-through themes. Files & Account shows your display name
  and @username and keeps the key card filled while it checks. Home shows
  a loading dialog while a place opens and ignores double clicks, and
  Settings opened from Home comes up right away and only once. F focuses
  the selection from anywhere in the editor, the Explorer too, as in
  Studio, except while typing in a text field. The Play sandbox keeps a name
  you gave it and says where it came from the first time. F8 waits for
  the Roblox menu to close. The alpha readme says the Mac build is signed
  but not notarized. From the Mac retest: Home comes to the front so Cmd+,
  and Cmd+Q reach it, opening a place no longer marks it unsaved by copying
  in the presence key it already has on Roblox, the key card shows its last
  ready state straight away while it checks again, the first Play says
  which sandbox it publishes to, F8 pressed with the Roblox menu open opens
  the panel once the menu closes on the Mac too, and the network popover's
  name row goes away once a preset is saved or applied.
- **Windows: menus show over the running game, Save As opens centred.**
  Menus, context menus and popovers over the 3D view used to draw under
  the embedded Roblox window; they're now cut out of it while open. File
  dialogs open in the middle of the editor instead of the screen's corner,
  and killing the editor no longer leaves the embedded game running
  without a window.
- **Low-memory GPUs step down until the place draws.** Running out of GPU
  memory now walks down smaller materials, lower quality levels and no
  shadows until the scene fits, instead of trying twice and leaving the
  3D view empty. Running out later (a quality change, a bigger window)
  rebuilds one step lower too, and picking a quality level by hand after
  that rebuilds for real.
- **A saved low quality is where the place starts.** Opening a place with
  Manual 1 saved used to build it at the top level first and walk down
  from there; now the first build is already at your level, and you can
  still pick a higher one later. Integrated GPUs also start with a 4096
  px shadow map instead of 8192, so a small card opens without GPU
  errors in the log.
- **Windows opens places faster.** The DirectX 12 path now compiles its
  shaders with DXC built into the editor instead of the old FXC compiler,
  which spent most of the 20+ seconds a place took to open on a low-end
  laptop. The log now says how long building the scene took.
- **Network simulation lets go of the WinDivert driver at Stop.** The
  driver used to keep running until the editor quit; now it's unloaded
  when Play stops and loaded again on the next shaped Play, still with
  no second admin prompt.
- **File menu rows without the blank gaps.** Save to File, Save to Roblox,
  Publish to Roblox and Delete keep their bigger click target but now say
  what they do on a second line instead of sitting in empty space.
- **Mac retest, round 4.** Updating from a build before the icon pack
  fix no longer swaps a Dark icon pack you had for Light just because the
  theme is light: an older settings file keeps the pack it stored. The Mac
  build is signed with a designated requirement pinned to its identifier
  and signing certificate, so it reads the same in every build. The
  Network button and popover only say the first shaped Play asks for a
  password (Mac) or administrator approval (Windows) while it still will:
  not once the Mac helper is installed, not once this window's Windows
  helper runs.

## 2026-11-15

- **Plugin widgets tear out into their own windows.** Drag a plugin's tab
  out of the editor, or pick Float in its menu, and it gets a real window
  with our own title bar, same as Explorer or Output. Push the window
  against the editor's left or right edge, or its top down onto the
  bottom edge, to dock it again. A widget that asks to float
  (`InitialDockState.Float`) opens in its own window too. The window
  remembers where you left it per widget, across restarts, and closing it
  closes the widget (`BindToClose` fires) until its toolbar button opens
  it again right where it was. Torn-out windows step aside while the
  editor asks you something (Save changes? and friends) so they never
  cover the prompt. On Windows our own title bars can be dragged now
  (editor, Settings, every window with our top bar), snap included (a
  snapped plugin window stays a window, it doesn't dock), a plugin window
  stays above the editor when you click the editor, and it reopens
  exactly where it was instead of creeping up a few pixels each time.
 
- **Plugin windows: right edge, restart and tear-out spot.** Pushing a
  plugin window onto the editor's right edge by its title docks it now,
  same as the left edge (it used to need the window's middle over the
  editor). A plugin window left open when you quit comes back on the next
  launch, at the spot you left it, and a tab you tear out opens right
  under the pointer instead of in the middle of the screen.
- **Torn-out windows stay on screen.** A tab torn out near a screen edge
  opens fully inside that screen's work area, its title bar still under
  the pointer where there's room, and a window that was snapped or
  maximized no longer hands that size to the next tear-out.
- **Plugin windows close with the editor.** Closing the editor used to
  leave a floating plugin window on screen, and RbxNative plus the presence
  tunnel kept running until you closed that too. Now the editor's plugin
  windows go with it (once its save prompt is answered, Cancel keeps
  everything), the app quits, and each widget comes back open next launch
  at exactly the spot you left it. A saved spot that's on screen isn't
  nudged anymore either, it was landing 5 px up on a Mac with the Dock at
  the bottom. If a plugin's window doesn't come back, check the
  plugin itself: Lemonade, for one, shuts its widget on every launch until
  you click "I'm ready" on its welcome card (its × only hides the card).
 
- **Snapped plugin windows tear out at their normal size, for real.**
  Maximize or snap a plugin window (Aero snap on Windows, Zoom or tiling on
  a Mac, your window manager's maximize on Linux), dock it, tear it out
  again and it could still come back that big, Linux and Mac hand over the
  big rect as if it was the normal one. Now a window that fills the screen's
  height or a quarter of it isn't remembered at all, so the next tear-out
  opens at the last normal size.

## 2026-11-14

- **Installers.** Every release now has a Windows setup (per user, no
  admin, Start menu, optional desktop shortcut, opens .rbxl and .rbxlx
  files, uninstalls from Settings > Apps), a macOS .dmg and a Linux
  AppImage, next to the zip and tarballs. Or one line in a terminal:
  `curl -fsSL https://rbxnative.chteau.bzh/install.sh | sh` on macOS and
  Linux, `irm https://rbxnative.chteau.bzh/install.ps1 | iex` on Windows.
  Both check the signed checksums and can `--uninstall`. Every kind of
  install keeps updating itself, the AppImage included.
- **The program is called RbxNative.** `RbxNative.exe` on Windows,
  `RbxNative` in the Mac app, `rbxnative` on Linux (`rbxnative --mcp`
  works everywhere). A Linux 0.1.0 install that updates renames itself
  and leaves `rbxstudio` as a link, so old shortcuts keep working.
- **Release posts on Discord** carry the changelog, download links for
  each OS and the install commands.
- **Every plugin widget is its own dock.** The "Plugin Widgets" dock with its sub-tabs is gone. Each plugin's dock widget now gets its own tab, titled after the widget, that you can drag to any edge, tab with Explorer or Output, stack above or below another dock, or float. It opens where its `InitialDockState` says the first time, then remembers where you put it (per plugin and widget) across restarts. Closing it with its × just turns the widget off, so the plugin's toolbar button (or the command palette) brings it back in the same spot. Old saved layouts with the Plugin Widgets dock open fine, that dock is simply dropped.
- **Team Create never just sits there.** If you turned presence on in Studio and RbxNative on a place that had no presence key saved yet, each side made its own key and they waited in two different rooms without a word. Now each editor posts a short fingerprint of its key next to the place, and both the plugin and the Collaborators panel say when the other side has a different one, plus what to do (Save to Roblox from Studio, reopen in RbxNative from My Games). With only Studio open the plugin now says it's waiting for someone in RbxNative because Studio can't host on its own, it tells you when it just made the place's key and you need to save it to Roblox, real errors show in red instead of grey, and the plugin opens its panel the first time so the switch isn't hidden behind a toolbar button.

## 2026-11-13

- **Late Keychain answers count.** If macOS asks for your Keychain password at launch and you answer after a few seconds, the saved key now loads right then and Home refreshes. Before, you had to restart.
- **The in-game panel misses nothing.** The RbxNative panel now gets everything printed before it opened (a game's very first prints too), the latest stats and a breakpoint already paused, so the first pause shows its Continue / Step bar.
- **F8 always opens the panel**, unless you're typing in a text box. Roblox's own menus used to swallow it.
- **Network helper connection ends with the test** on Mac, so nothing stays connected between Plays.
- **Play makes its own sandbox.** With no sandbox set, Play now finds or creates a private experience called "RbxNative Sandbox" on your account and carries on, with a one-time note. Settings › Account › Play has a "Create one for me" button, shows the sandbox's name, and links to it on the Creator Dashboard. It needs your Roblox sign-in; if you already have one, it's reused, never doubled.
- **See-through themes are see-through.** A theme that gives Background or Panels some transparency used to come out solid anyway, because a layer of Default's colour sat under everything. Now the whole window follows the theme's own colours, and the top bars and panels show through the way the website's theme builder shows them.
- **Blur for theme backgrounds.** A theme's background image can be blurred with `"blur"` (0 to 64) so text on see-through panels stays readable. The editor blurs it once when the theme loads and keeps the result, so it costs nothing after that.
- **Blurred themes blur on Linux.** On GNOME with X11 RbxNative now draws the frosted blur behind the window itself, from the windows under it and your wallpaper. KDE and picom are asked to blur it for us. Where the desktop can't blur at all (like GNOME on Wayland), Settings › Appearance says so and the theme shows see-through.
- **Play on macOS runs the game in the Roblox app.** macOS can't put another app's window inside the editor, so instead of a half-working overlay, Play opens Roblox full screen and blurs the 3D view with a note and a Show Roblox button. Stop quits the player too. Full screen needs Accessibility access; without it Roblox stays windowed and Output says what to allow.
- **RbxNative panel in the game (macOS).** Press F8 or click the RbxNative chip in the corner: Output from the client and the server with the same filters as the editor's, client and server stats, and Continue / Step buttons when the debugger pauses, so you don't have to leave full screen. It uses your editor theme's colours.
- **Fewer Mac password prompts.** The Mac build is now signed with RbxNative's own certificate, the same one every build, so "Always Allow" on the Keychain prompt and the Accessibility permission stay after an update instead of asking again. macOS still asks the first time you open it (we're not an Apple-paid developer).
- **Network simulator asks once on Mac.** The first shaped Play installs a small helper and asks for your password, then never again. Settings › Account › Play › Network helper removes it.

## 2026-11-09

- **`Lighting.ClockTime` works.** It reads from `TimeOfDay` like it does in Studio instead of printing 0, and setting either one updates both. The Properties panel row follows it too.
- **Parts with no parent stay out of the place.** A part removed with `:Remove()`, set to `Parent = nil`, or made by `Instance.new` without a parent no longer shows up in the Explorer or gets saved.
- **Pan the view.** Hold the middle mouse button and drag in the 3D view to slide the camera, like Studio. What you grabbed stays under the cursor.
- **Typed API keys.** The key check now tells you to press Enter after typing a key.
- **Save as Template name.** The suggested name is selected, so typing replaces it.
- **Home template clicks.** Clicking a template a few times fast makes one place instead of one per click.
- **Selection in the Command Bar.** `Get`, `Set`, `Add`, `Remove` and `SelectionChanged` work there now and the Explorer follows.
- **Select drags.** Pressing a part with the Select tool picks it up and moves it, even if it wasn't selected. Letting go without moving is still a click.
- **Play keeps Sober up to date.** Before each Play the editor checks
  whether Sober (or Roséline) has a newer build and installs it, with
  "Updating Sober…" on the Play button and a line in Output. Sober stops
  running once it falls behind Roblox, and its refreshes keep the same
  version number, so going by the installed commit is what catches them.
  If the update can't happen, the test goes ahead on the installed build.

## 2026-11-05

- **Roséline for Play.** Play now also runs in Roséline (the macOS Roblox
  client on Linux, `net.buwryy.Roseline`) if you have it. Sober still goes
  first. If Sober isn't installed, Play uses Roséline. If Sober says it
  can't join games (like the update outage right now), Play drops it and
  opens the test in Roséline instead, and the next Plays go straight there
  until you restart the editor. The game embeds in the 3D view, takes the
  keyboard and works with the network simulator like before.

  Everything Sober did works there too. Device simulation: on a phone or
  tablet your scripts see touch (thumbstick, jump button, touch events),
  on a console they see a gamepad and `IsTenFootInterface()` reads true.
  The editor now tells the probe which device it simulates instead of
  relying on Sober's touch/console mode, so this works with any client.
  Only Roblox's own menus stay desktop ones in Roséline, Output says so.
  The controller emulator's pad reaches the game (better than Sober,
  where presses never got through). The keyboard cover types and sends,
  the Android back button opens the menu, the volume warning reads
  Roséline's own setting, and textures the CDN can't serve come from
  Roséline's copy of the client. Roséline's "Launching Roblox..." window
  stays hidden while Play waits for the game.
- **Play when Sober can't join.** When Sober is waiting on an update for a
  new Roblox build, Play used to embed its "Gameplay Unavailable" box as if
  it were the game and sit there. Now Play stops within a few seconds and
  Output says Sober can't join games right now. Roblox closing before the
  game opens also stops Play straight away instead of waiting 90 seconds
  for a window.

## 2026-11-04

- **Image sizes in Properties.** An image id in Properties now has its
  resolution beside it, like `512×512`, and hovering that shows the image
  with its size and id. Works for every image property (Decal and Texture
  textures, ImageLabel images, SurfaceAppearance maps, skyboxes and the
  rest). It reads the image from the asset cache when the place already
  loaded it, so no extra download. A decal id shows the size of the image
  it points at.
- **Sound preview in Properties.** Like Studio, a Sound's `SoundId` opens
  onto a Preview row with a play/pause button and a bar that follows the
  sound. Drag the bar to jump around, pause keeps your spot. AudioPlayer
  gets the same on its `Asset`. It plays at the instance's Volume and
  changes nothing in the place. If the sound can't be fetched or decoded,
  Output says why.
- **Version History: search, date filter and local labels.** There's a
  search box now. It matches every word you type against the version
  number, the date (`2026-10`, `oct`), who saved it, its notes and its
  label, so `chee oct` finds Chee's October saves. Beside it are Studio's
  date presets: All time, Today, This week, This month. Roblox keeps no name
  for a version, so the tag button on a row gives it a local label instead.
  Labels stay on this machine, per place, and the search finds them too.
  The search only sees the pages already loaded and says how many matched,
  Load more goes further back.
- **Colour in Output, if you want it.** Studio Settings › Explorer &
  Output › Rich text colours makes Output draw a printed line's
  `<font color>`, `<b>`, `<u>` and `<s>` tags instead of showing them,
  same parser a `RichText` label uses. `<i>` gets stripped too, but our UI
  font has no italic face so it reads upright. Off by default since real
  Studio prints the tags as typed (checked side by side).
- **Insert parts anchored.** A new switch in Studio Settings › Explorer
  (and the `⋯` next to the insert search) makes every Part or MeshPart you
  insert start Anchored: ribbon Part tiles, Insert Object, the Explorer's
  `+` and a lone part or mesh from the Toolbox. A Toolbox model's parts
  keep what its author set. Off by default, so inserts still fall like in
  Studio.
- **Fullbright.** The Test tab's Fullbright tile (also in the Viewport
  panel's Camera section, and Alt+L, rebindable) lights the 3D view with
  flat light and no shadows, so you can actually see what you're building in a night place
  or a dark interior. It only changes how we draw, `Lighting` isn't
  touched and nothing gets saved.
- **Ctrl+Alt+click selects a locked part.** Locked parts still ignore a
  normal click like in Studio, but holding Ctrl+Alt (Cmd+Option on Mac)
  lets the click land on one without unlocking it. Studio treats
  Ctrl+Alt+click like Alt+click (it picks the part, not its model), and so
  does this, it just reaches locked parts too. Add Shift to add it to the
  selection.
- **Find in Place: search and replace in every script of the place.**
  Ctrl+Shift+F (Ctrl+Shift+H to replace) opens a dock that looks through
  every script, open or not, with match case, whole word and regex
  toggles, a Where filter on the script's name, and results grouped per
  script with a row per match. Replace All writes to the whole place as
  one step, so Ctrl+Z puts every script back, which Studio's own can't do
  for closed ones. Works from any window, no open script needed.
- **Code folding in the script editor, remembered.** Functions, each
  if/elseif/else branch, loops, tables, multi-line comments and long strings
  get Studio's little triangle in the gutter, and collapsing one keeps its
  first and last line showing. Unlike Studio, the folds you collapsed come
  back when you reopen the script, per script on this machine. Find and Go
  to Definition open a fold that hides what they jump to.
- **Warning when a script indexes a name two siblings share.** If two
  children of Workspace are both called "Part", `workspace.Part` (and
  `["Part"]`, `:FindFirstChild("Part")`, `:WaitForChild("Part")`) gives
  you whichever comes first, and that changes when one is re-parented.
  Script Analysis and the editor now flag these as Loren warnings, even
  without luau-lsp, and `loren doctor` lists them with file and line.
- **Search your installed plugins.** Manage Plugins now opens with the
  cursor in a search box on the Installed tab, so you can just start
  typing. It filters as you type by name, creator or kind (try "native"),
  shows how many match, and tells you when nothing does. Plugins you got
  from Popular plugins also show who made them now. Studio's own Plugin
  Management window still has no search.
- **Plugins can copy to the clipboard.** `plugin:SetClipboard(text)` is a
  new rbx-native addition, like `PromptColor3`. It takes its argument the
  way Roblox's own string parameters do, so nil errors and a table warns
  then goes in through `tostring`. Studio doesn't have it, so a plugin made
  for both should check for it first (see `docs/plugins.md`).
- **Export as FBX.** File > Export as FBX… (or right-click in the
  Explorer) saves the selection or the place as one binary FBX file, so
  it opens straight in Blender, Maya or Studio's 3D Importer. You get the
  same hierarchy, meshes, UVs and textures as the glTF export, with each
  part's colour baked into its texture since FBX tools don't tint it
  themselves. Plain parts get a one-pixel texture of their colour, since
  Studio's importer shows a colour with no texture as grey. A part drawn
  with more than one material, like a cylinder's side and caps, becomes a
  group with one mesh per surface, since the importer greys out a mesh
  with several materials too. Neon comes out emissive and Transparency
  carries over.
 

## 2026-11-03

- **Format Document with StyLua, built in.** Shift+Alt+F (or the wand in
  the script toolbar) runs StyLua on the open script, no install needed,
  as one undo step. It uses StyLua's own defaults with Luau syntax, so it
  matches what a Rojo project's StyLua gives you. Code that doesn't parse
  is left alone and the status bar says which line is wrong.
- **Command Bar: Luau highlighting and formatting.** The bar now uses the
  script editor's highlighting, and Shift+Alt+F formats what's in it
  too.
- **A Command Bar run that changes nothing is no undo step.** Running a
  `print` used to push an empty step, so the next Ctrl+Z did nothing and
  the redo stack got wiped. A run now opens its step on its first change,
  and one that only reads leaves the history alone.
- **Old Creator Store models get their meshes back.** A MeshPart saved
  around 2016 keeps its mesh under the old `MeshID` spelling, which Studio
  still reads but we dropped, so models like the Toolbox's "Tree" came in
  as plain boxes. `MeshID` now reads as `MeshId` when a place or model
  loads.
- **Input Actions: a new binding stays in its column.** Hitting + under
  Keyboard & Mouse, Gamepad or Touch used to drop the fresh binding into
  Other as "Unbound" since it has no key yet, so it looked like the click
  went somewhere else. It now sits in the column you added it from until
  you give it a key (or reopen the place, where an unbound one shows under
  Other).
- **Ribbon: no more dead tiles Studio doesn't have.** Team Test is gone
  from the Test tab (Studio's new ribbon dropped it too, and native Team
  Create is off the table anyway), and the UI tab's greyed Anchor, Align
  and Auto Scale are gone since Studio's UI tab never had them. The UI tab
  gets Studio's Style Editor tile instead, lit while the Style Editor is
  up. AdGui in the UI insert menu works now, Studio inserts one whether or
  not the game has an ad unit yet.
- **Toolbox.** The ribbon's Toolbox tile (and View › Toolbox) opens a
  Creator Store dock like Studio's: search Models, Meshes, Images, Audio or
  Videos, an empty search lists the most popular, two-column cards with
  thumbnails. Click one and it lands where Studio puts it, checked in real
  Studio: on whatever's under the middle of the view (bottom of the
  bounding box on the hit point), or 64 studs out if there's nothing
  there, a model's own roots unwrapped, an image as a Decal on the face
  you're looking at, selected, one undo step. Assets with scripts ask you
  to review them and Cancel takes the asset back out. Search and
  thumbnails need no key, the download uses your Open Cloud key like the
  MCP `insert_asset` tool.
- **Command Bar matches Studio's on a few more things.** Checked side by
  side with Studio's own command bar on the same place:
  `BindableFunction`/`RemoteFunction` `OnInvoke` can yield now (it failed
  with "attempt to yield across metamethod/C-call boundary"); setting
  `Parent` fires `Changed("Parent")` and `GetPropertyChangedSignal("Parent")`;
  reparenting a destroyed instance errors with Studio's "The Parent property
  of Part is locked" line instead of doing nothing; `Players:GetPlayers()`
  is empty and `LocalPlayer` nil, and `RunService` answers like edit mode
  (studio, client and server, not running) in the bar and in plugins;
  `BindableEvent:Fire` waits for the next resumption point when the place's
  `Workspace.SignalBehavior` is Deferred; `shared` exists, and `shared`,
  `_G` and plain globals carry over from one run to the next, with `_G` a
  plain table like Roblox's.
- **Copy Path, Expand All, Collapse All in the Explorer.** Right-click a
  row for Copy Path (its Luau path, like `game.Workspace["my part"]`, one
  line per selected instance), Select Children, Expand All and Collapse
  All, same as real Studio's Copy As and Hierarchy menus. Long asked for on
  the DevForum ([collapse all](https://devforum.roblox.com/t/ability-to-collapse-all-folds-in-explorer/69318),
  [copy path](https://devforum.roblox.com/t/ability-to-right-click-copy-path-of-an-instance/2839062)).
  One difference: Studio copies a keyword name as `.end`, which doesn't
  parse, we bracket it.
- **Updater hardening.** A download that stalls halfway can't hang the
  check forever anymore (every request ends within 20 minutes, and a
  package over 512 MiB is refused), Check now runs on its own thread
  instead of holding a pool worker, and each running copy stages its
  update in its own folder, so starting a second editor mid-download
  doesn't wipe the first one's files (only stale leftovers get cleared).
  The Settings switch and the background check can't clobber each other's
  `updates.json` writes, and "What's new" only opens this repo's release
  pages, since the release JSON isn't signed.
- **Save as Template.** File › Save as Template… saves the open place as
  your own template, with a viewport shot, and Home's New row shows it
  next to Baseplate. Click it to start a new place from a copy,
  right-click to delete it. Asked for on the DevForum since 2019
  ([thread](https://devforum.roblox.com/t/allow-developers-to-save-places-as-studio-templates/241595)),
  real Studio still doesn't have it.
- **No more BuilderSans-ExtraBold warning.** Roblox's own `BuilderSans.json`
  names faces (ExtraBold, and Regular/Bold too without a Studio install
  around) that no content package ships, so every launch logged a "does
  not contain the requested file" warning and put a row in Output. A
  native font file missing from its package is quiet now, and a face
  that's gone for good gets struck from its family so the text moves on to
  the nearest face that does exist instead of the plain fallback.
- **Keyring stays out of tests.** `RBX_NATIVE_KEYRING` picks where
  rbxstudio and rbxcloud keep credentials: `none` reads and writes nothing,
  `file:<path>` keeps them in a scratch JSON file (0600) so a test can save
  and read a key without going near the real keyring. Anything else also
  means `none`, so a typo never lands on the real one, and test builds of
  rbxstudio never use the OS keyring at all. The rbxstudio integration
  tests set it, `RBX_NO_KEYRING=1` still works as the old spelling, and
  rbxcloud plus the live probe share one lookup now, so the file store
  works for them on every OS.
- **UGC + import fixes from a review pass.** Check Item on an eyebrow or
  eyelash FBX/glTF stopped claiming RBX_Leader and RBX_Follower were
  missing: the file reader never passed bone names along, so every file
  failed that check. It reads them from FBX skin clusters and glTF skins
  now. An accessory with a dot in its name (`Coat.v2`) is named whole in
  the cage message, and only the real Handle gets to keep attributes, not
  a stray folder called Handle. Import 3D decimating a .glb whose first
  buffer is an embedded data URI (no BIN chunk) no longer writes a broken
  file, and a mesh decimation can't get under 20k says that instead of
  blaming an ASCII FBX.
- **Release dry run.** `gh workflow run release.yml --ref <branch> -f
  dry_run=true` builds all three platforms, packages, writes the license
  notices, signs and verifies `SHA256SUMS`, then keeps the packages as a
  workflow artifact instead of publishing, so the pipeline's proven before
  the first tag (it went green, and the signature checks out against the
  updater's key). Fixed what it turned up: the first release's notes were
  the whole changelog, way past GitHub's 125k limit, so they're cut to the
  newest sections that fit with a link to the rest. The macOS `.app` has
  an icon now (`RbxNative.icns`, made from the app SVG with resvg by
  `.github/release/make-icns.sh`), a `-beta` version no longer becomes the
  Latest release the updater reads, Linux builds on Ubuntu 22.04 so the
  binary runs on glibc 2.35, the signing key file is removed even when
  signing fails, and macOS tar stops slipping `._` files into the bundle.
 
- **Copy Properties / Paste Properties.** Right-click something in the
  Explorer, Copy Properties, select other stuff, Paste Properties: every
  value their class also has gets pasted in one undo step. Works across
  places too, so you can carry a Lighting setup over. Position, scripts,
  ids, refs, tags and attributes stay put. Real Studio never had this,
  [the DevForum asked](https://devforum.roblox.com/t/copy-properties-from-object/224274).
- **Cut-off binary files say so.** A `.rbxl`/`.rbxm` that ends partway
  through a chunk header used to fail with "input too short: expected at
  least 16 bytes, got 8", sizes from inside the chunk reader that say
  nothing about the file. Now it reads "the file is cut off: a chunk header
  needs 16 bytes but only 8 are left in the file", like a cut-off chunk body
  already did.

## 2026-11-02

- **Auto-updates and a release workflow.** rbx-native updates itself now.
  On launch it checks the latest GitHub release in the background, and if
  there's a newer one it downloads it, checks the minisign signature on
  SHA256SUMS and the package's hash, and swaps it in so the next launch
  runs it. That launch shows a small "Updated to vX.Y.Z" toast with a link
  to the release notes. Nothing blocks startup, and offline or rate
  limited it just logs a line and moves on. Settings › Files & recovery ›
  Updates has the switch and a Check now button. It stays off in a
  Flatpak (Flathub updates it), when the install folder isn't writable
  (distro packages), and in dev builds. Pushing a `v*` tag now builds
  Windows, macOS (as an .app) and Linux packages with license notices
  inside, signs the checksums and publishes the release with this
  changelog as notes. Tested the whole loop on Linux against a fake
  releases server, a tampered package gets refused. The Windows and Mac
  swaps are only tested as file logic so far.

- **Flatpak.** `packaging/flatpak/` builds rbx-native as
  `io.github.chteau.rbx_native.Editor`, offline and from source like Flathub
  wants: luau-lsp and cloudflared get built from their tags into
  `/app/bin`, and `RBX_BUNDLE_PROGRAMS=0` tells `rbx_studio`'s `build.rs` to
  embed none of the programs it normally downloads. AppStream metainfo,
  desktop file, icon, `.rbxl`/`.rbxlx` file types and screenshots are in
  there, all three Flathub linters pass, and a `flatpak` CI job builds it on
  PRs that touch packaging, the lockfile or a `build.rs`. Permissions are
  just the window, GPU, network and Discord's socket, the rest goes through
  portals (files, keyring, `roblox://` links, screenshots). Stuff that
  needs the host now says so instead of failing weirdly: Play opens Sober
  through the portal, the network simulator, controller emulator and
  update planning's systemd timer explain why they're off, Figma says
  sign-in isn't in this build, and Argon/Loren mention they can't see host
  tools. Every window carries the app id now too, so desktops match it to
  its launcher icon. The README there has the Flathub submission steps.
 

- **UGC validator, the rest.** Check Item now catches what Studio's Save
  to Roblox refuses before the spec pages do, in Studio's own words: stray
  instances in the accessory (anything that isn't the handle, its one
  attachment, `AvatarPartScaleType`, `OriginalSize`, a
  `SurfaceAppearance`, a `WrapLayer` on layered items or a full
  `ThumbnailConfiguration`), tags, attributes, an anchored handle, a
  scaled layered handle, a missing inner cage ("Missing HSR data"),
  eyebrows and eyelashes without `AutoSkin` EnabledOverride or the
  `RBX_Leader`/`RBX_Follower` joints, and shoes that aren't a
  `LeftShoeAccessory`/`RightShoeAccessory` pair. Shoes get the 8 x 8 x 8
  box Studio uses, and an outer cage a couple of vertices off its inner
  cage is a warning now, since Studio passes it. Import 3D decimates a mesh over 20k triangles like
  Studio's importer instead of refusing it (OBJ, glTF, GLB, binary FBX),
  and on the same 21k sphere both land on exactly 20,000 triangles with
  the same bounding box. All of it checked side by side on about 50 test
  items in real Studio, nothing published.

- **Popular plugins.** Manage Plugins has a Popular plugins tab now (also
  Plugins › Popular on the ribbon). It lists 43 free Creator Store plugins
  I checked run in rbx-native, with their store icon, creator, live votes
  and a "Runs in rbx-native" badge. One click installs: the plugin
  downloads from Roblox with your Open Cloud key and starts right away,
  the others keep running. Uninstall stops it and deletes the file, and
  Update shows up when the store copy changed. The search field finds any
  other free plugin on the store, no badge on those since nobody tested
  them. We ship zero plugin code, the catalog is just ids, names and our
  own one liners. Re-ran the sweep on the top 47 free plugins for it and
  fixed what broke: dock widget creation yields like Studio's (Lighting
  Shading Plugin), `GetSelectedRibbonTool`, gamepad queries,
  `PluginManager():CreatePlugin()`, `GetAvailableThemes`,
  `ResetPropertyToDefault`, `debug.profilebegin`, plugin handles in
  `ObjectValue.Value`, and a module's own error now shows up in Output
  instead of just "Requested module experienced an error". Also fixed
  floating plugin windows ignoring clicks when another plugin has a
  CoreGui overlay up (Archimedes' Render did nothing with Resurface
  installed).

## 2026-11-01

- **Bytecode dock.** The Script Editor can show what Luau compiles the open
  script into, live as you type: the bytecode listing, the compiler's
  remarks (what got inlined, what didn't), and the native code generator's
  IR and assembly for x64 Windows, x64 Linux/macOS, ARM64 or this machine.
  Pick the optimization and debug level like `luau-compile`'s `-O` and `-g`.
  Roblox mode treats `Vector3` as Luau's native vector type, so
  `Vector3.new(1, 2, 3)` folds into a constant and typed `Vector3` params
  show up as vectors, instead of the plain library calls the online
  playground gives you. Click a source line in the listing to jump to it.
  It's Luau's own compiler and dumper (`crates/rbx_bytecode`) with the same
  dump flags `luau-compile` uses. Open it from Script › Bytecode.
  Idea from a [DevForum feature request](https://devforum.roblox.com/t/bytecodenative-code-viewer/4964517).
 

## 2026-10-31

- **Plugin docks stop eating the CPU.** A plugin with a `task.wait` loop or
  a Heartbeat connection gets ticked ~33 times a second, and every tick
  redrew the whole editor even when nothing came out of it. On top of that
  the widget renderer kept redrawing every widget ~5 times a second forever,
  bc its idle wake read camera motion that a GUI only renderer doesn't have.
  Now only a tick that actually changes something redraws, a widget redraws
  when its new render lands, and the renderer sleeps unless images are still
  downloading. Same chat plugin, same place, release build on a real
  display: idle 14% CPU and 38 editor redraws a second before, ~2% and 0
  after; with a status line ticking once a second, ~3% and 1 redraw.

- **Plugin widgets draw like Studio.** Checked against real Studio with a
  chat style fixture (`examples/plugins/roblox/ChatWidget.lua`). A list
  built in code now starts top left and sorts by Name like Studio's
  defaults, instead of centred, which pushed a chat's first messages up
  under the row above it. A label's UIPadding now insets its text, so
  padded bubbles wrap and sit like Studio's. A UICorner left alone rounds
  by 8 px. The wheel scrolls the ScrollingFrame under the cursor by 100 px
  a notch and the bar thumb drags, both measured in Studio, and notches
  that land before the next render add up instead of getting dropped.
 

- **GUI text is as wide as Studio's.** Text was coming out ~3% narrow.
  I measured it in Studio (TextBounds and GetTextBoundsAsync, 7 fonts,
  sizes 8 to 100): the em is TextSize + 1 over the face's line box, not
  TextSize over it, and every glyph advances a whole pixel, rounded to a
  64th first like FreeType does. Kerning gets floored to a 64th before the
  pixel rounding, punctuation or digits at the start of a line don't kern
  into the first letter, and pairs across a space kern too (cosmic-text
  shapes word by word and missed those, so they go through harfrust).
  All 728 strings now land within 1 px of Studio, 727 of them exactly
  (mean miss was 10.3 px, then 0.08). The chat fixture wraps on the same
  words as Studio.

- **Typing in a widget TextBox works like Studio's.** The widget renderer
  draws the box being typed in itself now, so the text sits exactly where
  it did unfocused, and GPUI only adds the caret. Clicking puts the caret
  where Studio does (past a glyph only once you're two thirds across it,
  measured glyph by glyph), dragging selects, double click takes the word
  without its space, triple click takes everything, and a press inside the
  box you're already typing in doesn't end the edit anymore. MultiLine
  boxes take Enter and Shift+Enter as a newline, wrapped lines past the
  box's height aren't drawn, and Up/Down walk the wrapped lines. A single
  line scrolls just enough to keep the caret in, parked on the box's last
  pixel like Studio. Selected text is white on #6BA1F9 (it was coming out
  pale before, the colour went through sRGB twice), the caret is 1 px in
  the text colour and blinks, ClearTextOnFocus still clears first, and
  undo, word jumps, copy/cut/paste are there. Checked side by side with
  Studio on the chat fixture, which has a multi line note box now.
 

- **A UICorner doesn't cut text anymore.** Studio draws a rounded label's
  or box's text right past its corners and edges, we were clipping it to
  the rounded shape.

- **Collaborators panel spacing.** One 8 px step for the edges, the gaps
  and the cards, the status sits under "Share my presence" instead of
  floating under the switch, and the scroll bar gets its own lane.
 

- **Publish as a new experience.** Publishing a file that isn't linked yet
  opens the game picker like before, but it now has a New experience
  button. Name, description, and who owns it (you or a group you can
  create in), same as Studio's Publish As. Roblox makes a private
  experience from the Baseplate template with your sign-in
  (`universes/v1/universes/create`, what Studio's own publish calls), we
  name it, link the file and ask to publish like any picked game. If the
  name gets refused the experience still exists, so it links anyway and
  Output says so.

- **Game Settings does the Creator Hub only stuff now.** Icon, thumbnails
  (add and remove, up to 10), Playability (public or private) and Enable
  Studio Access to API Services moved out of "Not reachable" and save with
  the rest of the page, through your Roblox sign-in. Genre shows what the
  experience has, but stays a Creator Hub link like in Studio, Roblox only
  lets you change it once every three months. No reordering: Studio's old
  order call says OK and moves nothing, so that stays on the Creator Hub.
  Going public needs Roblox's Maturity & Compliance Questionnaire first,
  that's what the 403 on `activate` was. So a private experience that
  hasn't done it shows that and a Creator Hub link instead of the switch,
  same gate real Studio's Manage Audience runs.

- **Game Settings catches the sign-in late.** Opened before the editor
  had read the Roblox sign-in from the keyring, it stayed on the signed
  out rows for good, bc nothing told it the session showed up. Now it
  switches over once it lands.

- **Home's page head stops overlapping.** In the game picker the search
  slid under the owner dropdown and hid its arrow, and the dropdown's text
  sat higher than the search's. The search now makes room and narrows when
  the head is crowded, and dropdown text is centred like the other fields.
 

## 2026-10-30

- **GUI under a script isn't drawn anymore.** A Frame hung off a Script,
  LocalScript, Configuration, Model or anything else that isn't a GuiObject
  or a Folder showed up in our viewport, but Studio draws nothing there, in
  edit or in Play. Now only Folders pass a GUI tree through, same as Studio,
  for ScreenGui, SurfaceGui and BillboardGui. Reported by @TouseefX in #294.
 

- **Play tells you when Roblox itself is turned down.** I couldn't hear
  anything in Play, turns out our launch was fine (Sober's stream plays,
  not muted, same as running Sober alone) but Roblox's own volume slider
  was at 10%, and Sober keeps that between runs. Play now drops a warning
  in Output when it's under 30% so you know to bump it in Esc › Settings.
 

- **Play follows a teleport instead of ending.** A game that sent the
  player to another server (TeleportService, a reserved server included)
  ended the Play with "you left the game" and closed Roblox. The probe now
  marks a leave that `Player.OnTeleport` started, the server it left goes
  quiet, and the editor waits for the player in the next server: the link,
  Output, Invite and the live Client/Server views carry on there. A real
  leave still ends the Play.

- **GUI from a hand-written place looks like Studio now.** A `.rbxlx` that
  leaves properties out got our own fallbacks, which were what Studio's
  Insert gives a new object: white boxes, Source Sans, no `Legacy`. Roblox
  loads a missing property as the class default, so I fill every
  `GuiObject`/`LayerCollector` property a file skips from the reflection
  defaults before the GUI is planned. That's grey (163,162,165), `Legacy`
  at `TextSize` 8, `ZIndexBehavior.Global`, a white scroll bar and so on.
  I saved a place of bare objects back out of Studio and every value
  matched.
- **Text is sized off each font's own metrics.** The em was a flat 1/1.2 of
  `TextSize`. I measured `GetTextSize` in Studio for eight families and the
  line box is the face's hhea ascent plus descent, so Arimo was drawing
  about 9% too small. `Legacy` is Arimo at 1.5 times the `TextSize`, which
  is why "Click me" at 24 looked so much bigger in Studio.
- **No top bar inset in the edit view.** We pushed every `ScreenGui` down
  36 px. Studio's edit view doesn't: `GetGuiInset()` reads 0 and a default
  screen sits at (0, 0). The running game does inset it, but that's the
  real client in Play, not us.
- **ScrollingFrame draws the line between the canvas and the bar.** Studio
  outlines the bar's strip with the frame's border, so you get a
  `BorderColor3` line at the window's edge. We only drew the thumb.
  Screenshots in `docs/screenshots/gui-defaults/`.

- **MCP: build a place end to end, and play it on any keyboard.** Fixes
  from an agent that built and played a whole game through the MCP server.
  Studio's MCP can't save, and its `game:SavePlace()` only errors on a
  local file, so there's a new tool of ours, `save_place`: it saves like
  File › Save, or does a Save As when you give it a `.rbxl` or `.rbxlx`
  path. Its description says it's ours, not Studio's.
  `user_keyboard_input` now sends a key by where it sits on a US keyboard,
  which is what a `KeyCode` means: `W` walks forward on AZERTY too (it
  used to arrive as `Z`), and `Hash` is Shift+3 instead of failing. Keys
  also land when another window is active or covers the editor. The
  client dropped presses unless it thought the pointer was over it, so it
  now gets a crossing event and the focus, nothing moves the pointer, and
  the focus goes back when the call ends with no key held.
  `user_mouse_input` forgets the pointer when a call ends, like Studio's:
  a click with no position in a new call errors with Studio's own text.
  `get_console_output` cuts like Studio's now: whole lines, newest kept,
  up to 20000 characters, behind `[TRUNCATED DUE TO LENGTH LIMIT]`. Play
  also finds Sober when `XDG_DATA_HOME` points somewhere else (an
  isolated test home): the editor points `flatpak` at
  `~/.local/share/flatpak`, and an empty flatpak folder left in that home
  no longer hides it. And the client window is now picked by being
  created after Play started, not by id: the X server gives a closed
  client's window id to the next one, so a Sober window still around when
  Play started could hide the new one until the 90 s wait ran out.
 

- **`require("./x")` works in Edit.** `execute_luau`, the command bar and
  plugins resolve require-by-string paths the way Roblox does: `./`,
  `../`, `@self` and `@game`, walked like Luau's own require navigator,
  with its error reasons. Modules from Rojo-style projects can finally be
  checked in Edit. `multi_edit` also stops refusing a script whose name
  differs from a sibling's only in case (`G_main` next to `g_main`). It
  creates or edits that exact name, since Roblox names are case-sensitive.
  I ran all of it next to real Studio (0.745) and matched what it says.
  The command bar's `require` starts from a context of its own, so
  `require("@game/...")` works there and `require("./x")` says "could not
  get parent of requiring context", while `execute_luau` has no context
  at all ("could not reset to requiring context"). A path that lands on
  something that isn't a ModuleScript says `Unable to require module from
  given path './x'`. A module that errors prints its error once and its
  requirer gets "Requested module experienced an error while loading",
  then and every later time, without running it again. Writing `MeshId`
  or `MeshContent` from a script, the command bar or MCP now fails like
  Studio's: "The current thread cannot write 'MeshId' (lacking capability
  NotAccessible)". `printidentity()` exists now (4 in the command bar, 10
  over MCP), and "not a valid member" errors name the instance too, as in
  `Nope is not a valid member of MeshPart "Workspace.Mesh"`.
  `character_navigation` waits for a character and its Humanoid like
  Studio's does, instead of failing at once, and a walk longer than 30 s
  no longer times out on the way.

- **Game Settings › Security has Allow Mesh / Image APIs.** It's the switch
  that lets a published game create `EditableMesh` and `EditableImage`;
  with it off the client says "EditableMesh is not accessible". I watched
  real Studio's traffic with its HTTP trace logging on: opening Security
  reads `develop.roblox.com/v2/universes/{id}/configuration`, and its
  Game Settings plugin keeps the switch there as
  `isMeshTextureApiAccessAllowed`. That v2 endpoint says 403 "Not allowed"
  to anything that isn't Studio though, so we use the v1 `configuration`,
  which has the same field and is what the Creator Hub patches. Open Cloud
  has nothing for it, so like Team Create it runs as your Roblox sign-in,
  waits for Save, and is read back after the write. Label, description and
  Terms of Use link are Studio's own strings. A group game greys it out
  unless you own the group, like Studio. Turned it on for the Play sandbox
  this way: the "EditableMesh is not accessible" errors went away in Play,
  and real Studio's Security tab shows it on.

- **Play takes places up to 150 MB.** The cap was 10 MiB because the place
  publishing OpenAPI spec says `x-roblox-size-limit: 10485760`. That number
  is stale: Roblox raised the API to 100 MB back in 2021. So I measured it
  against the Play sandbox: exactly 157,286,400 bytes (150 MiB) publishes,
  one byte more gets cut off mid-upload, 200 MiB gets a 413. The cap is
  that now, and the error says 150 MB. The OpenArena port's 92.9 MB place
  got refused before this; it publishes fine. Heads up, Studio's own save
  limit is 100 MB, so a place between the two plays here but won't save
  from Studio.

## 2026-10-29

- **Animation Graph state machines play when the place opens in Studio.**
  Our binary writer put each class's PROP chunks right after its own INST
  chunk, and Studio resolves an `Instance` attribute as it reads the PROP:
  a state machine's `EntryState` pointing at an `ObjectValue` whose INST
  chunk came later loaded as a dead `InstanceHandle`, so the machine played
  nothing. Every INST chunk is now written first, as Studio does. The
  editor also sets `EntryState` to a state machine's first state (it stays
  editable). Removing the entry state leaves the machine without one, as
  Studio does, so a later state does not take over. The preview plays
  nothing without an entry as Studio does, even on an "(Any)" transition,
  and lights no state. `GetParameter` returns the parameter's default
  before it is set. Adding a parameter with the Number/Bool/Trigger/Text
  buttons now works: clicking one used to wipe the typed name first.
 

- **Pseudo-localization preview and string extraction** (beta, behind
  File › Beta Features): a Pseudo-loc tile beside Show UI draws every GUI
  text longer, bracketed and accented, or right to left, in the 3D view and
  the UI Editor, and outlines each text object that no longer fits. Nothing
  is written to the place, so save and undo are untouched. A new
  Localization dock lists those overflows to jump to, and the place's
  user-facing strings, GUI text with `AutoLocalize` on and literals client
  scripts set on `.Text`, which it writes into a `LocalizationTable` in
  Studio's own format as one undo step, skipping strings already in a
  table. Catching a layout that only fits English before a translator ever
  sees the game is the point.
- **Performance heatmap totals and a model ranking (beta).** Behind
  File › Beta Features, the Viewport dock's Performance view gains Total
  and Physics. Total weighs every factor a part costs into one score:
  triangles, decoded texture memory, instances, simulated parts and
  physics constraints, `PreciseConvexDecomposition` (or `Default` on a
  dense mesh), dense meshes casting shadows, lights with `Shadows` on,
  and translucent or Glass overdraw. Both also rank the 20 costliest
  models, each row giving what drives it, its raw figures on hover, and a
  click that selects the model and frames it. The weights are a
  documented estimate for comparing parts of one place, not Roblox's own
  costs.

- **Module require graph (beta).** View › Require Graph, behind File ›
  Beta Features, draws every script and ModuleScript with an edge for
  each `require(...)` the security audit's resolver can follow (services,
  `WaitForChild`, `FindFirstChild`, dot chains, `script.Parent`, locals,
  and require-by-string paths). A require it can't follow (a dynamic
  path, an asset id) is a dashed edge to a box with its text and line.
  Cycles are drawn red, a client script requiring something in
  `ServerScriptService` or `ServerStorage` (which fails at run time)
  amber, and a column beside the graph lists both, the unknown requires
  and the modules nothing requires. A box opens its script; an edge's
  line badge opens the require.

## 2026-10-28

- **Update planning (beta)**: countdown icons on autopilot, MiniDev's
  idea. File › Update Planning… (switch it on under Beta features) lists
  your experiences; for one, pick the current icon (fetched from Roblox or
  a file), the new icon and the update time, and its reusable timers (12,
  6, 3 and 1 hours to start with, each a 512×512 overlay in one of three
  styles we drew, or your own PNG) show on a timeline of what the icon will
  be when. Start update uploads every image at once so Roblox reviews it
  early, then a steps view shows each one in review, approved, upcoming or
  applied, with the "update in" countdown and Cancel. Each step swaps the
  icon through the key's `legacy-universe:manage` route and sends a
  desktop notification; a late run applies whatever is due now and skips
  the rest. Steps fire while the editor is open and from a helper the OS
  runs every minute (a systemd user timer, a launchd agent or a Task
  Scheduler task), removed when nothing is left. None of it has been sent
  to Roblox yet; the findings are in
  `docs/research/update-planning-icon-api.md`.
- **Co-editing with no rbx-native host, and a faster first sync**: the
  Worker relay now keeps the co-editing op log in its Durable Object
  storage, ciphertext only, so a team of Studio users can co-edit with
  nobody running rbx-native. A new host no longer starts from an empty log:
  every peer keeps the entries it read, and hands them to a relay that lost
  them (the hosted relay waits 30 s for that before taking new edits). The
  plugin now seals a big change first and posts it in 512 KiB groups
  instead of one request per 7 KB chunk: 12,000 parts went from 632 POSTs
  over 29 s to 16 POSTs, landing in the log in 2.3 s, measured against
  real Studio on a local relay. Numbers and the design are in
  `docs/research/coedit-hostless.md`.
- **Pre-alpha fixes**: skipping the API key wizard is remembered, so a
  launch without a key goes to Home (Manage key adds one later) and only
  `--setup` brings the wizard back. `--select` names an instance with a dot
  in it (`Workspace.Smoke.spec`): the longest child name that fits wins at
  each step, backing off if the rest of the path then fails. The soft-snap
  search takes its time budget as an argument, which stops its test failing
  on slow CI runners, and the Device Simulator's touch stand-in is split
  into four modules instead of one 1000-line script, behaving the same.
 

- **Alpha test builds**: a hand-dispatched `Test build` workflow builds
  `rbxstudio` in release for Windows, macOS (Apple Silicon) and Linux and
  uploads one zip per OS, with a `README-ALPHA.txt` on opening an unsigned
  build, the API key wizard and where to send feedback. No signing,
  installer or Release, that's still the release pipeline's job. A copied
  binary also no longer reaches back into the checkout it was built from:
  the Tests dock's Loren runner read `vendor/loren` from the source tree,
  so Loren specs failed on any other machine; Loren's runner and specs now
  ship inside the binary next to its project template.

- **Device Simulator tells game scripts about the keyboard and the
  input**: during Play on a simulated phone or tablet, a game's scripts now
  see the editor's on-screen keyboard: `OnScreenKeyboardVisible`,
  `OnScreenKeyboardPosition` and `OnScreenKeyboardSize` follow the cover,
  with their change signals, so UI that moves out of the keyboard's way
  does. On a simulated console `PreferredInput` reads `Gamepad`. Roblox's
  own menus still go by the real values. A second Play crashing GNOME
  Shell could not be reproduced under the same GNOME Shell and mutter
  nested in Xephyr, so it stays open.
- **Controller Emulator reaches the game**: the virtual pad did nothing in
  a Play, though Sober saw it. Sober drops a gamepad's input while its
  window doesn't have the keyboard focus, and using the emulator's window
  takes it. The emulator now tells the embedded client it still has the
  focus before each change of the pad, so sticks, buttons and triggers
  reach the game while the emulator keeps your keyboard bindings. On
  Windows the pad is now a ViGEmBus Xbox 360 or DualShock 4, through a
  `ViGEmClient.dll` you put next to the editor (not shipped, and not yet
  tried on Windows). `examples/gamepad_demo.rs` makes a place that logs
  what a game script sees from the pad.
- **The rest of the Animation Graph guesses, measured**: the runtime's
  last UNVERIFIED behaviours were measured in real Studio, and the runtime
  now matches them. A trigger is seen by exactly one step and reads true
  until the next one clears it. A state-machine transition takes effect
  within the step that sees it. Ties between transitions are no longer
  random: a state's own transition beats "(Any)", then the first listed
  wins. During a transition both sides fire their markers. A marker is
  taken at the start of the step that passes it, not at the end. A
  Priority Select fades to rest once every Trigger is off. Its
  Interruptible setting only holds back a move to a higher input. A pick
  from rest cuts in with no fade. A Mask naming no mask passes everything
  through, Invert or not, and Unsynced blend inputs keep running while
  weightless. `studio_graph.rs` now checks against a committed text dump
  of Studio's numbers, so it runs without Studio. Found along the way, and
  not fixed: Studio ignores the `EntryState` our writer saves, so our state
  machines play nothing there.
- **Animation Graphs play as real Studio does**: the guesses the graph
  runtime made where Roblox's docs are silent were measured in real Studio
  and fixed to match. RandomSequence now picks what Studio picks for the
  same Seed (it's a Mersenne Twister, not Luau's `Random`), Blend2D's
  weights match past the edge of a Polar fan, an interrupted blend drops
  its source as Studio's does, a Select with no matching Selection or a
  Priority Select with no Trigger plays nothing, a mask leaves out the
  joints it doesn't list, and a backwards trim holds its end frame. XML
  places now keep a state machine's entry state, which Studio saves as a
  `__attrRef_EntryState` Ref.
- **Shortcuts survive an undo**: when an undo removed the thing a field
  was open on (Ctrl+Z after Generate in the Accessory Fitting Tool, with the
  new Accessory selected), the first Ctrl+Y did nothing until you clicked
  the window again. Focus now moves to the nearest surviving panel, or the
  window, so shortcuts keep working. Slider rails use the track colour, so
  they show on dock and raised cards in every theme (the Animation panel's
  face sliders were invisible), and Face Preview no longer needs a raised
  card to show its own.
- **Body hidden under layered clothing**: the body no longer pokes out
  from under layered clothing, like the grey patch between the legs of a
  blocky body in pants. The viewport hides what Roblox's own hidden surface
  data says is covered, read off each cage (inline or by `HSRAssetId`), on
  the body and on lower layers. Stock bodies from the Rig dialog and the
  fitting tool point at that data now (Roblox only hands it out with an
  API key), and bodies built from a player's packages keep theirs. Checked against Studio on the same jacket and pants: the
  garment outline is now within 0.07 of Studio's on the blocky bodies (was
  0.12).
- **Check and upload avatar items**: Avatar › Check Item checks an
  Accessory, MeshPart, Model or a 3D file against Roblox's published
  Marketplace limits (triangles, textures, bone influences, size per type
  and body scale, attachments, cages, body boxes) and says what to fix.
  Same verdicts and numbers as Studio's Save to Roblox on the same items.
  Avatar › Upload Item uploads the item as a Model through Open Cloud for
  free, spells out the Creator Hub fees first and opens the item there,
  since Roblox has no API for the paid avatar item step. The checks live in
  a new `rbx_ugc` crate the fitting tool can reuse.
- **Accessory Fitting Tool**: Avatar › Accessory fits a mesh as a rigid
  accessory or layered clothing, tries it on preset bodies, your own
  avatar, animations, body scales and other items, then writes the
  Accessory the same way Studio's tool does. Clothing gets inner and outer
  cages made for it, with an overlay and a nudge. Layered clothing
  now fits cage to cage everywhere it shows, a lot closer to what Studio
  draws, and follows `BindOffset` like Studio does. Eyebrows and eyelashes
  sit in the Accessory list like in Studio but get cages, since Studio
  won't save them rigid. Undo and redo never bring the preview back, and
  undoing Generate puts the item back the way it was.
- **Dynamic heads**: the viewport now poses a dynamic head from its
  `FaceControls`, like Studio. Avatar › Face Preview gets a slider per FACS
  control, the 5 validation expressions in one click and the eye and mouth
  landmarks drawn on the face. Check Item knows a dynamic head and checks
  its 17 poses, facial actions, landmarks, emote size and the schema bits
  Studio wants, with the same verdicts as Studio's Save to Roblox on
  Roblox's own head.
- **Auto-rig a Roblox model**: Auto-rig a mesh… takes a `.rbxm` or `.rbxmx`
  now, not just FBX, OBJ and glTF. Every MeshPart's mesh is fetched and
  fitted to its Size and CFrame like the viewport does it (plain Parts
  come along as their shape), merged into one body and rigged as usual.
  When all the parts share a texture, a SurfaceAppearance or a colour,
  the rig keeps it. An empty model, a model that's already rigged
  (Bones or Motor6Ds), one with unions, and meshes that won't download
  each get a clear message in the toast and Output.

## 2026-10-27

- **SpecialMesh shapes now match Studio**: a Head is Studio's own
  `head.mesh` now (pulled from the content CDN like fonts and textures),
  sized the way Studio sizes it, instead of a ball. A Cylinder mesh stays
  round when Y and Z differ, and Prism, Pyramid, ParallelRamp and
  RightAngleRamp draw nothing, same as Studio. Torso was already right,
  it's a plain box. VertexColor only tints textured meshes now. Particle
  keypoint envelopes work too: each particle rolls once, so a bigger one
  is also more opaque, like in Studio. Every shape was checked against
  Studio screenshots, all within about 2% silhouette diff.
- **Editor leftovers from the E2E sweep**: Studio's own BuilderSans faces
  (ExtraBold included) now load from a Vinegar install on Linux, so the
  "BuilderSans-ExtraBold.otf does not contain the requested file" warning
  at startup is gone and GUI text uses the real face. Auto-rig shows why it
  refused a file (a `.rbxm`, say) as a toast in the Animation Editor instead
  of failing quietly. The `RBX_STUDIO_SAVE_AS` docs now say what it does, one
  save at startup, and a test pins that `GetService("Players")` works on a
  place without one.
- **CLI and file-format hardening**: a hostile binary file can't make us
  allocate gigabytes anymore, since chunk decompression stops at what the
  header declares (and a 1 GiB ceiling), and a cut-off file now says which
  chunk is short and how much is actually left. `rbxview --size` past what
  the GPU can render is an error instead of a wgpu panic. `--help` / `-h`
  prints usage and exits 0 in rbxdump, rbxlua, rbxcloud, rbxaudit and
  rbxmerge. `rbxdump --roundtrip` fills gaps like the editor's save does, so
  editor-saved files stop failing it, and `rbxlua --print-changes` only
  lists what the script did, in the order it did it.

## 2026-10-26

- **Sign in to Roblox right from the first-run setup**: the setup wizard
  gets a skippable "Sign in to Roblox" step, the same code sign-in as
  Settings › Account, so Team Create, Play and presence work without a
  trip to Settings. Start-up checks the saved sign-in and key while the
  splash plays; one Roblox refuses is dropped and setup opens on just the
  steps to redo, saying why. If one dies mid-session the editor shows a
  bar offering to set it up again instead of failing quietly, and a
  refused `RBX_API_KEY` is only reported, since it'd win over a saved key
  anyway.
- **Game Settings can turn Team Create on and off**: Basic Info has a
  Team Create switch now, where studio keeps it, saved with the rest on
  Save, plus who's in the place's live session right now (read again
  every 15 s). Both go through your Roblox sign-in, not the API key,
  since Open Cloud has neither, and a refusal shows Roblox's own
  message. Signed out, the switch is greyed out with a tooltip saying
  where to sign in, like Home's Archive. Archive and Team Create share
  one web helper for the sign-in and the CSRF retry.

- **Home knows which of your games are archived**: Recent and My Games
  ask Roblox (public, no sign-in needed) and tag archived ones ARCHIVED.
  Recent's menu then offers Restore instead of Archive, like Studio's
  Archive tab does, and a row updates as soon as either goes through.
  Recent's search also finds a place by its linked game's name now, not
  just the file name.

- **Home's Archive says what went wrong once**: a refusal read "Roblox
  refused it: Roblox refused it (401): …", and a dropped connection got
  blamed on Roblox too. A 401, which is what Roblox answers when the stored
  sign-in has expired, now says to sign in again. Checked on a fresh
  throwaway experience: the endpoint and the CSRF retry hold up against
  develop.roblox.com, and Recent's menu matches Studio's.
- **Pre-1.0 render and format leftovers, checked in real Studio.** A water
  block from Studio's `FillBlock` drew as a sheet: its half-full rim pulled
  every side and the bottom in to the voxel centres. Water now fills its
  voxel like a liquid, across and up from the floor, so a 12x6x12 block is
  6 studs deep and full width like Studio's. Our own Fill also fills a
  partly covered voxel by its least overlap, which is what `ReadVoxels`
  gives back for Studio's. A place with no Camera, saved without flying,
  opened at Studio's default (0, 20, 20); saving now writes the view you
  see. The binary writer no longer writes a type-0xFF property for an XML
  tag it doesn't know: Studio refuses the whole file when that name is a
  real property, and drops the tag itself when it loads the XML. FACS face
  curves in a saved CurveAnimation play in Studio on a dynamic head, same
  values as ours. The rbx_xml serializer is split into modules.

- **The Command Bar keeps your command after it runs**, like Studio's does,
  so you can run it again or tweak it. Checked in real Studio: the text
  stays after a run, and a syntax error keeps it too. Up skips the line
  that's still in the box and goes straight to the one before. The rest of
  the e2e sweep's scripting list (task/wait, attributes, `.Changed`,
  require, GetService making missing services, output before an error,
  late plugin listeners, `loadstring`/`getfenv`) was already fixed and
  matches Studio.
- **Pre-1.0 editor cleanup.** Leftovers from the e2e sweep. A BillboardGui
  sized in pixels (`{0,200},{0,50}`) now stays 200x50 on screen at any
  distance like in Studio, it used to shrink as you backed off. Ctrl+Shift+P
  focuses the Properties filter like Studio (the placeholder was promising
  it while the key inserted a part, Insert Part has no default key now).
  Menus taller than the window scroll, so Meta Quest 3 in the Device menu is
  reachable. Breakpoint dots get their own room left of the line numbers
  instead of covering a digit, and Watch / Call Stack scroll with a
  scrollbar. Pan, Summon Handles and the animation graph keys follow your
  rebinds (key-up was hard-coded), and Tab can be recorded back for Summon
  Handles. Editing a field to the value it already had doesn't eat your redo
  anymore. Failed settings, theme, accent and beta.json writes show up in
  Output instead of vanishing. `RBX_NO_KEYRING=1` keeps rbxstudio and
  rbxcloud away from the OS keyring (for test runs), and rbxcloud checks its
  arguments before touching the keyring.
- **Studio-saved files read and save right.** A CurveAnimation with a
  quaternion `RotationCurve` opened as an error; now it reads as Euler
  curves sampled the way Studio plays it (slerp, cubic tangents measured
  in Studio), and `MarkerCurve`s inside joint folders aren't dropped
  anymore. Sounds save `RollOffMinDistance`/`RollOffMaxDistance` like
  Studio does instead of the legacy `EmitterSize`/`xmlRead_MaxDistance_3`
  (Studio still loads the old ones). Every place Studio 0.744 writes
  carries Terrain's `VoxelGridAssetContentMap`, which made any `.rbxlx`
  save of it fail; it's left out now and Studio rebuilds it. Opening a
  Studio `.rbxlx` was broken too: Studio wraps long Base64 across lines,
  so terrain, attributes and shared strings read as garbage, and an
  `int` `TeamColor` turned the `.rbxl` we saved from it into a file Studio
  refused. Smooth terrain and saved CurveAnimations checked in real
  Studio both ways.
- **Archive on Home's Recent menu archives the experience like Studio.**
  It used to archive the start place as an asset through Open Cloud,
  which isn't what Studio does. Now it sends Studio's own call with your
  Roblox sign-in, so it needs you signed in (Settings > Account > Roblox
  sign-in in the editor); without that it's greyed out and the tooltip
  says where to sign in. It still asks first and shows Roblox's reason
  if it says no.
- **Avatar Settings saves the way Studio does.** Checked against a place
  Studio saved: a ticked empty row is just ticked with id 0 (we wrote -1),
  Tops and Bottoms tick every kind they cover and the id goes on the
  asset's own kind (a T-shirt id lands on the T-shirt pair, looked up on
  the catalog), ids live in the `Custom…Id` pairs with the `…Override`
  props left at 0, and the height boxes take up to 25 like Studio's even
  though the slider stops at 10. Heads up: Studio keeps these settings per
  experience and loads them over the place's, so edits here don't show in
  Studio's dock for a published place.
- **Command Bar and Output work like Studio's now.** Checked each one in
  real Studio first. The bar is multi-line: Enter adds a line, it grows to
  10 lines then scrolls, Ctrl+Enter runs, Ctrl+Up/Down walk the history and
  the text stays after a run. A failed run prints Studio's block: the error,
  `Stack Begin`, one `Script 'CommandBar', Line N` row per frame, `Stack
  End`, then the error again (the bar's chunk is `CommandBar` now, like
  Studio's), and a Play error's stack reads the same way. File shows Ctrl+N
  / Ctrl+O next to New and Open, straight from the shortcuts registry. The
  Properties filter placeholder follows a rebind right away instead of after
  a relaunch. Home's Recent menu closes on Escape, and a click outside it
  only closes it, the way Studio's start page does, so it can't open the
  place underneath anymore. A keychain read that never answers no longer
  keeps the splash up forever: startup gives up after 5 s and opens Home
  with a note saying the key wasn't loaded.

## 2026-10-25

- **Images and scripts survive a `.rbxlx` save.** We wrote `Decal.Texture`,
  `ImageLabel.Image` and every other asset id as a plain `<string>`, and
  script `Source` too, so Studio dropped them all and every image was gone
  when you opened the file there. Now each property goes out under the tag
  Studio saves it with, looked up in the API dump: asset ids as `Content`,
  `Source` as `ProtectedString`, `Tags` and the other blobs as
  `BinaryString`. Opening a file Studio 0.744 saved works now too: it
  stores `Tags` as a `SharedString` and we dropped them, so tagged parts
  showed no tags.
- **UGC creator roadmap entry and research.** New `ROADMAP.md` item and
  `docs/research/ugc-creators/README.md` covering what Studio gives people
  who make avatar items, what rbx-native already has, what's missing and
  what Roblox doesn't expose. Docs only.
- **A splash screen at start-up.** A bare `rbxstudio` now opens a small
  window where the two halves of the logo spin in from far away and land
  on the README logo, in under a second, while the stored key loads.
  Home or the setup wizard opens as soon as both are done. Reduce Motion
  shows the finished logo straight away, and opening a place from the
  command line skips it.
- **Recent on Home has an icon view and a menu per place.** A list/icons
  switch sits next to Recent (it sticks across restarts), and the icons
  show the linked game's thumbnail. Right click a place, or hit its `…`,
  for Studio's start page menu: Configure Experience and Configure Place
  open the place with Game Settings on that page, Open Place page goes to
  roblox.com, Archive asks first then archives the start place through
  Open Cloud (needs `asset:write`), and Remove from list drops it from
  Recent. A file that isn't linked to Roblox only gets Remove, the rest
  say why they're greyed out. Home also has a small footer now saying
  it's an unofficial community project, not affiliated with Roblox.
 
- **Avatar Settings dock.** Avatar › Settings (the orange guy with the
  gear, first on the tab like in Studio) opens Studio's Avatar Settings
  dock: General, Body, Clothing, Accessories and Movement down a sidebar,
  the Player Choice and Consistent Gameplay presets, the avatar type in
  the "…" menu, and every section from the docs (scale, custom parts and
  clothes and accessories, build ranges, limit bounds, collision, packs,
  clips, abilities). It edits the place's `AvatarSettings` rules directly,
  so every change is one undo step and gets saved with the place, older
  twin properties kept in step the way Studio writes them.

- **`AvatarSettings` stays hidden.** Studio never lists it in Explorer or
  offers it to insert, so we don't either, not even with every service
  shown. It's still in the place and saved as is. Services newer than our
  list (like `ConfigureServerService`) are hidden by their API dump tag
  now instead of showing up as stray folders.
- **The MCP server does everything Studio's does.** It serves real Studio's
  full 28-tool list with the same names and arguments, so a client or prompt
  made for Studio just works (the descriptions are our own). New: run Luau
  on Edit, Client or Server, start and stop Play, read the console, grab
  screenshots (also of the game during Play), spawn subagents through the
  client's model, walk the character and send real mouse and keyboard input,
  search and insert assets, upload images, read Roblox's docs, and pull
  skills. The UI skills pick a style that fits the game instead of the usual
  dark card look, and the growth skills cover analytics, monetization,
  retention and promotion. The AI generation tools are listed but refuse,
  since Roblox keeps that backend to Studio.

## 2026-10-21

- **The editor tabs close.** Script Editor, UI Editor and Animation Editor
  get a × like Studio's script tabs (middle click and Delete work too).
  Closing the open one drops you back on the place. The "+" lists the
  closed ones to bring back, and opening a script, a GUI or a rig brings
  its editor back by itself. Which ones are closed sticks across
  restarts. The "+" also sits level with the tab labels again instead of
  below them.

- **`EnumItem` attributes work in scripts and the Attributes panel.**
  `GetAttribute` and `GetAttributes` used to give `nil` for one, and
  `SetAttribute(name, Enum.X.Y)` errored. Now they read and write the real
  item, so plugins and the command bar match Studio. The Attributes panel
  shows it as a dropdown of its enum's items, and editing any other
  attribute on that instance no longer fails.

- **`SurfaceAppearance.Color` tints the colour map only.** Where an
  `Overlay` map is clear, the part's own colour now shows as it is, like in
  Studio, instead of tinted too. An emissive face cut into a tinted pumpkin
  glows white again, not orange. Exports bake it the same way.

## 2026-10-20

- **An MCP server for the open place (beta).** With Settings › Beta
  features › MCP server on, an AI client pointed at `rbxstudio --mcp` can
  read and edit the place the editor has open, through the tools Roblox's
  own Studio MCP server names: `search_game_tree`, `inspect_instance`,
  `script_read`, `script_search`, `script_grep` and `multi_edit`. Every tool
  takes the arguments real Studio's `StudioMCP` lists and answers in the
  shape it answers with, checked against it side by side, so a client or
  prompt written for Studio works here unchanged. `multi_edit` applies
  several exact-text replacements to one script all or none, as a single
  undo step through the same write a script tab makes, and creates the
  script when nothing is at the path yet. Each editor session has its own
  id, so `rbxstudio --mcp` serves all of them at once: `list_roblox_studios`
  lists them, `get_studio_state` reports the play state, and every other
  tool takes a `studio_id`, which can be left out with only one editor
  open. The bridge reaches each editor over a loopback port guarded by a
  random token in that editor's own file under `<config>/mcp/`, readable by
  its owner alone. Answers are read on the UI thread, so they match what
  the Explorer shows, except `script_grep`'s Luau pattern matching, which
  runs on a copy of the scripts so a slow pattern cannot freeze the editor.
  (@Vikmanou)

- **A Security Audit dock, and `rbxaudit` for CI.** View › Security Audit
  (also a ribbon toggle) audits every script in the place, something
  Studio has no equivalent for: remote handlers that let a client's
  arguments reach currency, `Health`, `CFrame`, `Parent`, `:Destroy()`,
  `Instance.new`, data store writes, `MarketplaceService`, `require` or
  `loadstring` unchecked (type checks, `tonumber`, `math.clamp`,
  whitelist lookups and early returns count as checks); handlers that
  treat the Player argument as data; remotes nothing on the server
  listens on, and calls on remotes the place doesn't have; `require`
  targets that aren't ModuleScripts; and server-only services reached
  from the client, or `InvokeClient` on the server. Loren's client routes
  (`Service.Client` methods, `ClientEvents` listeners, `Middleware`) are
  audited like remote handlers, a notch lower when a `Spec` or `Middleware`
  gates them. A number only counts as checked with both a lower and an
  upper bound, and client data is followed into the script's own
  functions. Each finding has a severity and opens its script scrolled to
  the line. The audit runs in the background, so a big place doesn't stall
  the editor. `rbxaudit place.rbxl` prints the same findings and exits 1 on
  any high one.

- **Recorded playtests, replayed in Edit mode.** Play now records each
  player's root part and camera (10 Hz by default; Off/5/10/20 in the new
  Playtests dock) plus joins, deaths, respawns, damage, chat, game
  warnings and errors, and `shared.rbxnative.mark(name, data)` calls from
  game code, a guarded call that is a no-op in a published game, where
  `shared.rbxnative` is nil. Each session is saved as a compact `.rbxrec`
  file in the editor's own config folder, one folder per place, never in
  the place. The Playtests dock (View menu, Home ribbon) lists them with
  date, length, players and deaths, renames and deletes them, overlays
  any number in the 3D view as ghost capsules with trails, cameras and
  event markers on a shared timeline (scrub, play, 0.5–4×), and lays
  presence, death and stuck-spot heat maps on the ground, drawn through a
  new filled-quad path on the viewer's overlay layers. A reset is logged
  as a death only, not also as a 100-point hit, and a recording that
  can't be read stays in the list with the reason and a Delete button.
  Studio has nothing like it.

- **Every place of a game in one window.** Roblox Studio edits one place
  per window; File › Open Game… (or a card's new "Open every place as one
  game" on Home, which downloads the experience's places) opens them all
  together, listed in a `.rbxgame` manifest beside the place files,
  nothing about the game is written into a place file. A Places bar swaps
  the place on screen at once, each keeping its own undo history,
  selection, camera and script tabs, and a place is only read when first
  shown. Find in Game searches every script of every place (place ›
  script › line, click to open) and replaces with a preview, one undo step
  per place. Model › Mark as Shared tags a Model, Folder or ModuleScript
  with an `RbxNativeSharedId` attribute, and Sync Shared copies the active
  place's version to every place holding the same id, with each asset's
  diff and a per-place switch. Sync keeps references into the asset by
  path, points the copy's references out of it at the same path in the
  target, and never copies the source's `UniqueId`s. A place left off
  screen for 30 s drops its render scene and GPU device, and rebuilds it
  when shown again. Save All and Publish All report per place. A
  `.rbxlx` save now writes a string XML can't hold (Terrain's
  `PhysicsGrid`) as `BinaryString`; as text it made Studio refuse the file.
 

- **A built-in Luau test runner.** A place's TestEZ specs (ModuleScripts
  named `*.spec`/`*.test`) run headlessly in the command bar's sandbox,
  each file over its own fresh copy of the place, on a simulated clock so
  `task.wait(30)` takes no time. `describe`/`it`/`expect` with TestEZ's
  matchers, hooks, `SKIP`/`FOCUS`, and Jest-Lua's `toBe`-style names
  beside them. A failure names the script and line it was raised on.
  Loren's `return function(t)` specs run through Loren's own runner in the
  same tree. `rbxlua test <place or project folder> [--filter] [--root]
  [--format json] [--junit]` exits 1 on a failure; the Script Editor's new
  **Tests** dock shows the specs as a tree, runs all or one, shows what each
  test printed and how it failed, opens a failure at its line and can rerun
  after each save; `.github/actions/rbxlua-test` runs it in CI. Script
  Analysis knows `describe`/`it`/`expect` now. `docs/testing.md` lists what
  the sandbox lacks (HTTP, data stores, RunService frames, physics) and how
  each behaves.

- **A Performance view for the place being edited.** The Viewport dock's
  new Performance section tints every part by what it costs: part
  density per 32-stud cell, triangles, decoded texture memory (shared
  images counted once, MaterialVariant maps and clothing included),
  collision (fidelity, CanCollide, unanchored assemblies) or draw
  batches, on a colour-blind-safe ramp, with a legend, the place's
  total, the part under the cursor read out beside it, and the 20
  costliest parts, each a click away from being selected and framed.
  Figures are worked out on a thread of their own from the asset cache
  and follow edits part by part. The first copy of the place goes over
  a few milliseconds per frame, so turning the view on never stalls the
  editor, and turning it off stops and joins the thread. Nothing is
  written to the place.

- **Select by query.** The Explorer's search field has a query mode (the
  `</>` toggle beside it): `Part where Material = Plastic and Anchored =
  false`, `BasePart where Size.Y < 1`, `* where Name ~ "Door" under
  Workspace.Map`, `has tag Lava`, `attr Health > 50`. Classes match their
  subclasses, components (`Size.Y`, `Color.R`) and enum names work, the
  tree narrows to the matches with a count under the field, and Enter
  selects them all, the viewport outlines them and one Properties edit
  changes every one as a single undo step. A query that doesn't parse says
  what and where, and a misspelt enum item suggests the closest one. The
  Command Bar takes `:select <query>` too.

- **A Data Stores window.** File › Data Stores… (also on Home's ribbon
  and in the palette) browses and edits the experience's data stores
  through Open Cloud: stores, scopes and keys, each entry with its
  metadata and version history, create, edit, increment, delete and
  rollback; ordered data stores sorted by value; and the memory store's
  sorted maps and queues. Every write is confirmed by name, live
  experiences need an explicit tick, a stale edit shows the newer copy
  instead of overwriting it, and a missing key permission names the scope
  to add.

- **Delete buttons are centred again, and a wrong icon name can no longer
  hide.** Several Delete buttons asked for a `trash-2` icon the kit's
  catalogue doesn't have, which drew nothing but kept its space, pushing
  the label off centre. They use `trash` now; a debug build asserts every
  icon it draws exists, and a test checks every icon name written in the
  editor's source.

- **Editor layers and 3D notes.** A Layers dock (View › Layers) groups
  instances into named, coloured layers, assigned from the dock, the
  Explorer row menu or Ctrl+Alt+L, and hides, locks, solos or isolates
  each one in the edit viewport only. Hidden parts are neither drawn nor
  clickable, locked ones can't be clicked or dragged and dim in the
  Explorer, and nothing ever writes `Transparency`, `Locked` or `Parent`.
  Notes pinned to a point or an instance float over the viewport as
  labels and are listed in the dock; clicking one points the camera at it.
  Pin Note sits a note on top of the part and opens its text right away.
  Layers and notes are plain attributes and an `ObjectValue` folder, so
  they travel with the place through both file formats, co-editing and
  merge, while who hides what stays in each user's own editor data.
  Save/Publish to Roblox upload a copy without them (a Studio Settings
  toggle, on by default), and File › Export Clean Copy… writes one to
  disk.

- **Loren, by fabi, as the optional built-in framework.** rbx-native now
  ships [Loren](https://github.com/fabideveloper/Loren-Framework), fabi's
  Roblox framework (Services and Controllers booted in dependency order,
  packed networking with typed specs and middleware, `Loren.Testing`), for
  anyone who wants one; a place that ignores it changes in nothing. Its
  runtime, template and unit specs are vendored from 2.0.0-beta.2 with his
  MIT licence (`vendor/loren`), and its `loren` CLI is ported to Rust as
  `rbxstudio loren` (init, make, inject, add, refresh, serve, migrate,
  update, types, doctor): the same files and messages as the Node CLI,
  checked side by side, with its test suite ported too. `serve` runs Argon,
  the protocol the editor's live sync speaks. Home › New gains a Loren
  project, and a Loren dock shows the place's Services and Controllers in
  boot order with their dependencies, cycles and Loren's own "Did you
  mean" checks. Loren's 1,061 unit specs run in the Luau sandbox as a
  test, and one measured speed-up to its Codec is kept as a patch to
  offer upstream. Thanks, fabi.

## 2026-10-19

- **Creator Roadmap catch-up against the live API dump.** Checked the
  Renderer and GUI items against API dump version-4f087c32742644ab (the
  live one, already embedded) and real Studio. `UIGradient` now draws the
  `Elliptical` type the dump added, and the UI Editor's Fill section gets
  type and tile toggles and a `Scale` field for a gradient, which Studio's
  own Properties window hides. `SurfaceAppearance` draws its emissive mask,
  strength and tint. A part `shape` this build does not know says so once
  in Output instead of silently drawing as a block. The orthographic
  `Camera` properties, `UIBlur` and `ParticleEmitter2D` are in the dump
  but Studio does nothing with them yet, so they stay planned.

- **Two tests no longer collide when suites run side by side.** The
  viewer's XML sniffing test and the graph probe's save test wrote a fixed
  file in the system temp directory, so two concurrent runs could delete
  each other's file mid-test; the names are now per process.

- **rbxmerge no longer pairs unrelated new instances.** Two parts added
  independently on each side of a merge both carried the all-zero
  `UniqueId` our binary writer gives script- and editor-created instances,
  so the merge treated them as one and reported a spurious conflict. An
  all-zero id now counts as no identity.

- **Input Actions bindings get Studio's default Deadzone, and corrupt
  terrain is rejected cleanly.** A binding added from the dock now starts
  at `0.1, 1` like Studio's, instead of an empty field that saved nothing;
  a terrain blob with an out-of-range chunk key is refused as malformed
  instead of panicking in debug builds.

- **File › New, File › Open…, recovered places, and no more lost work on
  close.** New (Ctrl+N) makes a Baseplate place and Open… (Ctrl+O) picks a
  place file, both behind the same unsaved-changes prompt as closing; the
  document tab's + offers both. View › Command Bar now toggles the bar and
  remembers it, Model › Insert Object… does what Ctrl+I does, and Home
  lists autosaved copies no running editor holds, with Open and Discard.
  Fixed on the way: the titlebar X and the window manager's close dropped
  unsaved work without asking, one Ctrl+Z could undo two Properties edits
  after a selection change mid-drag, Save As to `Place.RBXLX` wrote binary,
  and autosave kept the old name after Save As.

- **Every ribbon tile does something or says why it can't.** Material,
  Color, Lock and Anchor apply to the selection in one undo step (locked
  parts are no longer picked in the viewport), Import opens the importer,
  Show UI hides ScreenGuis in the viewport, the viewport Settings tile opens
  its Settings page, and the Script tab's Find, Replace and Analysis tiles
  work. Toolbox and Team Test stay disabled with the real reason, other
  creators' assets and Team Create need Roblox's own servers. Beta Features'
  Reset page works, and Argon's never-read Live Hydrate setting is gone.
  Also fixed: a Properties dropdown didn't refresh when its value changed
  from elsewhere, such as an undo.

- **The Command Bar runs real scripts.** It now yields: `task.wait`,
  `spawn`, `delay` and friends resume on later frames with the editor still
  usable, each resume capped at 10 s of CPU instead of hanging forever.
  Attributes, `.Changed`, `GetPropertyChangedSignal`, Bindable events and
  functions, the two-argument CollectionService calls, HttpService JSON,
  `require(ModuleScript)` and `GetService` creating a missing service all
  work, sharing one engine with the plugin host. Output printed before an
  error is kept, errors name the script rather than a Rust file, Up/Down
  walk the history, and a run is one undo step even across frames. Plugin
  `Changed` now names the property by its API name, and late listeners no
  longer receive changes made before they connected.

- **Input action manager.** A new Input Actions dock (View menu and Home
  ribbon) lays out the place's `InputContext`s, `InputAction`s and
  `InputBinding`s as a table with one column per device family, edits
  every saved property through the undo history, follows the selection,
  and has a Check mode that flags missing device coverage, duplicate
  bindings and properties the action's type ignores. Built from the API
  dump's classes and checked against a place saved by real Studio, since
  the Input Action System has no visual editor of its own yet.

## 2026-10-18

- **Team Presence is end-to-end encrypted, and live co-editing is in beta.**
  Presence, its journal and ntfy messages are now sealed with
  ChaCha20-Poly1305 under a key derived from the place secret, so the relay
  and a public ntfy topic see only ciphertext; old cleartext clients are
  refused with a version error instead of being ignored. The plugin's own
  Luau cipher matches the Rust one on shared test vectors, checked inside
  Studio itself. On top of that, Beta Features › Live co-editing shares
  edits through the hosted relay: property changes, inserts, deletes,
  reparenting, renames and script text, between rbx-native editors and
  with Studio through the plugin's Co-edit toggle. Remote edits are undo
  steps of their own, concurrent script edits merge (conflicts kept side
  by side), and a late joiner catches up from the relay's log.

- **Branch and merge place files.** A three-way merge of place DOMs
  (`rbx_dom::merge`), matching instances by `UniqueId` and merging every
  property, attribute, tag and script line on its own, with structured
  conflicts instead of conflict markers. `rbxmerge` plugs it into git as a
  merge driver, and File › Merge Place… plus a resolver window in the
  editor settle what it could not, because a place here is a local file
  that people branch like any other.

## 2026-10-17

- **Network Simulator on Windows and macOS.** The Network tile is no
  longer Linux-only. On Windows the first shaped Play asks for
  administrator approval and shapes RobloxPlayerBeta's UDP traffic through
  WinDivert (its two files go next to the editor); on macOS it asks for an
  administrator password and uses pf's dummynet, with jitter spread over
  several pipes since dummynet has none. Neither has run on a real
  Windows PC or Mac yet; the research note has a test checklist for
  each.
- **Device Simulator: keyboard cover, Android back button and display
  scaling.** The Device menu can show an on-screen keyboard over the
  simulated screen, drawn like the iPhone's, the iPad's or Gboard with
  QWERTY or AZERTY keys and an emoji page, whose keys type into the Play
  client (and in Play it rises on its own while a TextBox or
  the chat bar has focus), send Android's back button to the Play client, and scale the
  Edit preview to fit, to actual resolution or to the device's physical
  size. During Play the badge now shows what the real client reports,
  its viewport size, touch and ten-foot state, and warns when the size
  differs from the device's, so the simulation checks itself. Phones and
  tablets get Roblox's thumbstick and jump button in Play, worked with
  the mouse, since the client never receives real touches. The game's own
  touch code runs too: its scripts see the mouse as a finger
  (`TouchStarted`, `InputBegan` with `Touch`, tap, long press, pan and
  swipe, on the service and on its buttons and frames), the wheel as a
  two-finger pinch (Ctrl for a rotation), and a touch device in
  `TouchEnabled`, `MouseEnabled`, `KeyboardEnabled` and `PreferredInput`.
  Dragging over the world turns the camera, as a finger does. Scrolling
  the editor's panels during Play no longer zooms the game.
 
- **Server Authority places are supported in the editor.** Setting
  `Workspace.AuthorityMode` to `Server` in the Properties panel now also
  enables the five properties Studio sets with it (`NextGenerationReplication`,
  `PlayerScriptsUseInputActionSystem`, `SignalBehavior` Deferred,
  `UseFixedSimulation`, `StreamingEnabled`) in the same undo step; going back
  to `Automatic` leaves them alone. On such a place the Attributes section
  states the replication limits and flags attributes that predicted
  instances will not replicate (past the first 64, names or string values over
  50 characters), and Play writes one Output line saying that prediction and
  rollback run in the real client and server. The sandbox's mirror now says
  when an instance an edit targets may simply be streamed out.
- **Controller Emulator.** Test › Controller opens Studio's emulator for
  a Generic Gamepad, PS4, PS5, Xbox or Generic Handheld: click and drag
  the drawn pad, or drive it from the keyboard with per-device mappings
  you can edit. Since no script can fake gamepad input, it plugs in a
  real virtual controller through Linux's uinput, with the ids and layout
  the matching kernel driver gives the genuine pad, while the window is
  open during Play, and lets Sober see it for that session. Whether Sober
  picks it up is not yet live-tested.
- **Device Simulator.** The Test ribbon's Device menu previews a phone,
  tablet, desktop, console or headset screen: the 3D view letterboxes to
  the device in a bezel and lays every `ScreenGui` out at its logical size,
  clear of an iPhone's notch and home indicator as `ScreenInsets` asks, and
  Rotate swaps the orientation. In Play the embedded client takes the
  device's size at 1:1, so `ViewportSize` is genuinely the device's, and
  Sober starts in touch or console mode to match, not yet live-tested.
  Pixel density is not simulated: Sober has no way to report one.
- **Play: Network Simulator.** A Network tile in the Test ribbon opens a
  "Network simulation" popover shaped like Studio's: a Preset menu with
  Studio's five built-ins (Ideal Fiber to Bad Connection (3G)) and saved
  customs, Inbound and Outbound latency, jitter and packet loss, and
  Apply, Save and Reset (Delete for a saved preset). On Linux with Sober,
  Play starts the client inside an unprivileged user + network namespace
  (`unshare`, the bundled `slirp4netns` for internet, `tc netem` for the
  delay), so the game's own UDP traffic is shaped and the game really
  lags; Apply changes a running test at once. TCP downloads and this
  editor's live view are not shaped, matching Studio's scope. The default
  is Off rather than Studio's Ideal Fiber, since the test server is
  already across the internet. Anything missing (namespaces turned off, no
  `tc`) falls back to an unshaped launch with the reason in Output;
  Windows and macOS say what they would need.

## 2026-10-16

- **Hover states fade in and out.** Every hover highlight in the editor,
  dock tabs, ribbon buttons, Explorer and Properties rows, toolbar icons,
  settings and dialog controls, and the toolkit's own widgets, now eases
  between its resting and hovered colours over 120 ms instead of switching
  in one frame, and turns back from wherever it got to when the pointer
  leaves early. Reduce motion (the desktop setting or the View menu)
  restores the instant switch. GPUI has no property transitions, so this
  lives in a small marked patch to the vendored GPUI (`vendor/README.md`)
  rather than at each of the 140-odd call sites.
- **Plugins: edits from timers can be undone.** Changes a plugin makes on
  its own, from `task.delay`, `Heartbeat`, or a selection or change
  handler, used to reach the place with no undo step, so Ctrl+Z skipped
  them. They now gather into one step that ends at the plugin's next
  `ChangeHistoryService:SetWaypoint`, the user's next action, or Ctrl+Z.
  The plugin host copies the place only when a script first writes to it,
  so ticking plugins that leave the place alone cost nothing extra.
- **Plugins: most popular community plugins run.** Of the 30 most-voted free
  plugins on the Creator Store, 28 now start and answer their toolbar
  buttons without an error, F3X Building Tools among them: its tool dock,
  panels and move handles draw over the 3D view, clicking selects, dragging
  a handle moves the part and Ctrl+Z undoes it. An activated plugin
  (`plugin:Activate`) now gets the 3D view's mouse (`PluginMouse` and
  `UserInputService` events, with the cursor's position) instead of the
  editor selecting, a press-to-release being one undo step. Scripts get
  Roblox's environment rules, `getfenv(0)`, writable `_G`/`shared`,
  `require("./Sibling")`, waits inside `coroutine.wrap`: and LocalScripts
  run. Services a place lacks (`ScriptEditorService`, `ContentProvider`,
  `ContextActionService`, `GuiService`, …) are made on demand; `Players`
  name/thumbnail/friends lookups and `MarketplaceService:GetProductInfo` go
  through Roblox's public web APIs; `typeof` names Roblox types; the
  deprecated lowercase spellings (`part:findFirstChild`, `cf.p`, `c:lerp`,
  `signal:connect`) answer; and many smaller members landed (tags,
  remotes, GUI tweens, `Font.fromName`, `DateTime` formatting,
  `utf8.graphemes`, int16 vectors, the `FindPartOnRay` family, …). Images
  in plugin GUIs now appear once they finish downloading. Two plugins still
  fail: one depends on script start order, the other needs its own GUI kit
  in the place.

## 2026-10-15

- **Plugins: Archimedes runs.** Scriptos's Archimedes arc builder, a
  Roact plugin from the Creator Store, now works from its plain `.rbxm`:
  its window over the 3D view, direction buttons, **Render**, **Render
  All** and undo. A `ScreenGui` a plugin parents to `CoreGui` is drawn as
  a transparent layer over the 3D view; only buttons, text boxes and
  `Active` objects take the pointer there. Widgets feed their real
  `AbsoluteSize`/`AbsolutePosition`/`AbsoluteContentSize` back, render
  without the game top-bar inset, and send presses on a button's label to
  the button. Plugin scripts sit under a `Plugin` instance;
  `SelectionChanged` reaches the plugin that set the selection; settings
  store enum items and vectors the way Studio's own files do; the theme
  is Studio's own Dark palette, read from Studio; `ArcHandles` are
  coloured per axis like Studio's. Luau gained what Archimedes and the
  usual plugin libraries reach for, most of `CFrame` (`lookAt`,
  `fromMatrix`, `ToObjectSpace`, `Lerp`, …), the `Vector2`/`Vector3`/
  `UDim2`/`Color3` helpers, `Random`, `Ray`, `TweenInfo`, `DateTime`,
  `RaycastParams`, `Region3`, `Faces`/`Axes`, `UserInputService`,
  `TextService`, `TweenService`, `Workspace:Raycast`, `Camera:
  ScreenPointToRay`, the `FindFirstAncestor*`/`FindFirstChild*Of*`
  finds, and now matches Roblox where it did not: an instance or enum
  item is one value however it is reached (so it works as a table key),
  a binding error reaches `pcall` as its message, `Text = 5` writes "5",
  `AutomaticSize` grows to fit scale-sized children's content (measured
  in Studio), and `typeof` names signals `RBXScriptSignal`. A Luau
  rbx-native plugin without `dom.write` can no longer edit the place.
  The colour pickers no longer trip a debug-build panic on duplicate
  swatches.
- **Plugins.** Real Roblox Studio plugins now run inside the editor: the
  `.lua`/`.rbxm`/`.rbxmx` files in rbx-native's plugins folder and in
  Studio's own Plugins folder (the Vinegar prefix on Linux) each get a
  sandboxed Luau VM with an allow-listed slice of the plugin API,
  toolbars and buttons on the Plugins tab, `DockWidgetPluginGui`s drawn by
  the editor's own GUI renderer in a Plugin Widgets dock (clicks and text
  input reach the plugin), `Selection`, `ChangeHistoryService`,
  `HttpService` (each new host asks first), `RunService`, signals and
  `task`. A plugin's `Handles`/`ArcHandles` show in the 3D view and can be
  dragged, firing `MouseDrag`. rbx-native's own plugins describe
  themselves in a `plugin.toml` and are either Luau (with an `rbxnative`
  global) or WebAssembly run under `wasmtime` with a fuel budget and
  per-permission access to the place. Every plugin also gets
  `plugin:PromptColor3`/`PromptBrickColor` (the editor's own pickers),
  `plugin:CreateFloatingWidget`, and `plugin:GetDebuggerManager()` to set
  breakpoints and watches and step the script debugger. Manage Plugins
  switches each one on or off, and plugin output has its own **User
  Plugin** context in the Output panel. Running a real plugin turned up
  gaps the Command Bar shares, now closed: `Font.new` takes
  `Enum.FontWeight`/`Enum.FontStyle` items, `UDim2.new` takes two `UDim`s,
  an object property can be cleared with `nil`, a new `Handles` shows
  every face, and `Vector3.FromNormalId`/`FromAxis` exist.
- **Game-printed tables as trees in the Output.** During Play, a table a
  game script prints or warns opens as the same expandable tree as a Command Bar
  print, and the row names the script and line that printed it (Show
  Source), which a click opens. Play inserts a `print`/`warn` stand-in at the
  start of each game script in the published copy, on the first line, so
  line numbers stay as written.

## 2026-10-14

- **Test purchases during Play.** Game passes, developer products, catalog
  items, bundles and subscriptions can be bought in a test without spending
  Robux or money. Play rewrites the published
  copy's `MarketplaceService` lookups into a stand-in, so game code needs
  no change. Prompts open a copy of Roblox's test-purchase dialog that
  matches Roblox's own to the pixel, with the same motion, backdrop and
  Buy delay, then "Purchase completed". A bought pass is owned for the
  rest of the session, as is a catalog item, bundle or subscription. A
  product goes to the game's `BindReceiptHandler` or `ProcessReceipt` with
  a `DEV-` receipt, and every `…PurchaseFinished` signal fires as in Studio.
  An id with nothing behind it shows Roblox's Error view.
 

- **Output: context filter, Show Context/Source, an Info kind and
  expandable tables.** Now that Play messages carry a Server or Client
  side, Output filters by context (All Contexts, Edit, Server, Client).
  The overflow menu can hide a Play message's tag (Show Context) or its
  `Script:line` (Show Source). `TestService:Message` and other info lines
  from the game get their own blue Info kind and filter bucket. A table
  printed from the Command Bar shows as a tree you can open and close, as
  in Studio. Show Tables Expanded by Default, Show Memory Address for
  Expandable Tables and Log Mode control it.

## 2026-10-13

- **A theme browser, download progress, theme fonts and themeable
  viewport overlays.** Settings › Appearance › Theme now shows a card for
  every theme, with each installed theme's preview image, and Install
  from GitHub shows how far the download has got. A theme can ship its own
  fonts and name the interface's and the code's families in `theme.json`.
  The 3D view's overlays (selection and hover boxes, guides, markers, the
  orientation sphere, readouts) are `viewport_*` colour tokens a theme
  can change.

- **Classic Baseplate and Flat Terrain on Home.** Home's New row now has
  Studio's three plain templates. Each new place matches what real
  Studio's own template holds, measured from Studio: Baseplate gets its
  grid texture, spawn decal, Sky and lighting effects; Classic Baseplate
  is the studded 512-stud floor under the old flat lighting, with no
  spawn; Flat Terrain is a 2048×2048 plain of grass voxels, 64 studs
  deep, with its top at y = 8.
 

- **A Game Settings dialog.** Open it from Home › Game Settings or from
  File. It has Studio's tabs and edits the linked experience's settings
  together with the place file's own. Each row says where its value
  lives, because an API key reaches only part of what Studio's dialog
  writes:
  - Name, description, devices, voice chat, the private-server price and
    the place's max players are saved to Roblox through Open Cloud.
  - The voice, avatar and security properties are saved in the file, as
    one undo step.
  - Genre, thumbnails, collaborators, paid access, localization and the
    live avatar settings are listed with the reason they are out of
    reach, rather than offered and silently dropped.
 

- **Light no longer leans on a dark ground anywhere in the chrome.**
  Appearance › Theme's three cards now draw each mini window from that
  theme's own palette instead of hex values copied beside it, so a change
  to a built-in theme shows on its card. The roadmap's other items were
  already done: the accent presets meet Light's contrast bars and show
  Light's own accent as a preset, and a GitHub repository named `light`
  or `high-contrast` installs under its owner's name. The literals left
  (Dashboard screenshots, shadows, the picker's thumb, the Baseplate
  thumbnail, viewport overlays) don't sit on the chrome's ground.
 

- **A joint gizmo for posing.** Selecting a limb of a posed rig now puts
  Move or Rotate handles on its joint, the shoulder or hip it turns
  about, whichever tool the toolbar holds, the way Studio's Animation
  Editor draws its own. `R` switches between the two, as in Studio.
  `Motor6D` and `AnimationConstraint` rigs work alike. The joint's pivot
  is only lent to the handles while they are read, so the part's own
  `PivotOffset` is no longer rewritten in the document.

- **Published animations play back by AnimationId.** The roadmap feared
  a separate, undocumented format behind a published animation; there is
  none. Asset delivery hands back an ordinary binary model with one
  `KeyframeSequence` in it, which the editor already reads, and a later
  walk with face poses (913402848) is now a test fixture beside the stock
  R15 ones. Right-click any `Animation` in the Explorer, such as the
  rig's own `Animate` walk, and **Play Animation** downloads it, opens it
  on that rig and plays it. Animation Graph Clip nodes that name a
  published id download it before the preview starts. Every play
  downloads afresh, so an animation its owner has overwritten under the
  same id plays as it is now; the shared asset cache keeps the latest
  copy, replaced whenever the download differs, and plays it offline.
 
- **Auto-rigged cages checked against a real upload.** WomanBody13,
  auto-rigged with smooth bends and published (model 134707049711522),
  came back from Roblox's importer with a `<Part>WrapTarget` on each of
  its 15 parts, each holding its own cage mesh, `CageOrigin` and
  `ImportOrigin`, and all 15 came across onto the rig. Loaded into Roblox
  Studio, the body wore the free Denim Jacket and Cargo Pants: the jacket
  follows the slim torso and the T-posed arms, where on a stock blocky R15
  beside it the same jacket balloons. The publish test now builds its
  stand-in upload in that same shape.
- **Auto-rigged bodies get outer cages.** The auto-rigger now bends
  Roblox's own Mannequin cages onto the fit and uploads each one as
  `<Part>_OuterCage` beside its part, so layered clothing has a cage to
  wrap. The template vertices and UVs are kept (a garment pairs with them
  vertex for vertex); only their positions move: blended between the
  bones so the seams stay closed, pushed out of the body along the cage's
  own normals, and relaxed where they fold. After Publish the
  `WrapTarget`s Roblox makes come across onto the rig, and an upload
  refused because of its cages is sent again without them. The cages are
  downloaded anonymously, not shipped. A refused key now says the key has
  expired instead of blaming its permissions.

## 2026-10-12

- **Quality bands are a setting.** Studio Settings › Viewport › Advanced
  now lets you move where each quality band ends, the seven numbers
  beside `SUN_BASE` and friends, tuned at `2 4 6 7 8 9 15`, instead of
  showing a faded `SOON` row. A field takes only a level between its
  neighbours, the reset arrow brings back the tuned ends, and the choice
  is kept in `settings.json`. The defaults render exactly as before.
 

## 2026-10-11

- **Auto-rigger and skeleton view.** Animation Editor › Rigging ›
  **Auto-rig a mesh…** turns an unrigged character (FBX, OBJ or glTF)
  into an R15 rig. It fits the skeleton and cuts the mesh into the 15
  body parts. With **Smooth bends** each part is skinned to its
  neighbours, so elbows and knees bend without cracks. The rig is
  previewed before upload, its joints can be adjusted, and Publish
  uploads it through Open Cloud. The viewer now draws skinned meshes,
  and a new skeleton view shows the rig's bones the way Blender does.
 
- **Animation Editor.** A fourth document tab (Avatar › Animation), laid
  out like Blender's Animation workspace: the 3D view with a side panel,
  a dope sheet of the rig's joints under it, and a playback bar. Key
  joints at the playhead, select, drag, copy and delete keys, pick their
  easing, add animation events, and turn a limb with the Rotate tool to
  key it. Clips save as `KeyframeSequence`s in
  `ServerStorage.RBX_ANIMSAVES`, as Roblox's editor does. Playback poses
  the rig without touching the undo history, and the rig is saved at
  rest. `Motor6D` rigs and Avatar Joint Upgrade `AnimationConstraint`
  rigs are edited alike, through the new `rbx_animation` crate (pose
  easing, per-joint sampling, and an `Animator` blending tracks by
  priority and weight as Roblox documents it). Animations come in from
  Blender as FBX, glTF or the Rbx Animations addon's export text (also
  RoMixamo's clips), and by `AnimationId`. A second tab authors and
  previews Animation Graphs natively: state machines, blends, layers,
  masks, one-shots and Luau-subset expressions over live parameters.
 
- **Animation Editor: IK, curves, faces, and the rig on its own stage.**
  - **IK**: posing with IK (Body Part or Full Body, with pinned parts).
  - **Curve Editor**: per-channel curves with tangent handles and
    Generate Curve.
  - **Faces**: FACS face channels keyed from sliders.
  - **The 3D view**: shows only the rig, on a Blender-style floor grid.
  - **Rigs**: come from the Rig Builder's stock R15/R6 rigs.
  - **Drafts**: unsaved work is kept as a local draft and offered back
    when the rig is reopened.
  - **Animation Graphs**: match the Studio plugin's own file layout and
    defaults. Tied transitions are picked at random as Roblox does,
    blends phase-sync, and each node shows its live weight while
    previewing.
 

## 2026-10-09

- **Layered clothing no longer buried or torn on real garments.** The
  Black Detective Trench Coat's reference cage stands 0.8 studs above the
  rig body; the wrap now slides the reference onto the body (trimmed
  translation ICP) before matching vertices, which removes the collar spikes,
  ragged shoulders and holes. Avatar import also reads legacy string content
  ids, so the Headless Head and body packages apply, and the Output line for
  an approximately fitted garment says so.

- **Layered clothing fits the body in the viewer.** A `MeshPart` with a
  `WrapLayer` is deformed from its reference cage onto the body's cages
  (nearest-vertex blend, `Order` push-out), so a jacket covers the torso
  instead of floating undeformed. Avatar import now logs per asset whether
  it was served anonymously or through the stored key (and which key
  source), and a CDN 401 on the anonymous route falls back to the key.
- **Rig Builder: layered clothing and makeup.** Layered clothing
  (jackets, sweaters, shorts, skirts, shoes) is welded to the R15 body part
  it is cut for, and makeup (face, lip, eye)
  is painted into the head's colour map; both say so in Output. A 401 on
  clothing now names the `legacy-asset:manage` scope to add to the key.
  Layered garments now sit on their body part (the sleeves of a sweater
  line up with the arms), makeup shows on heads built from a `SpecialMesh`
  as well as `MeshPart` ones, a dynamic head keeps a neutral `FaceControls`
  and records its mood animation as `MoodAnimationId` on the Head's
  `FaceControls`, and a refused dynamic head says it keeps the stock head
  and face. Not applied: cage deformation (the mood and FaceControls
  poses play since, see 0.4.1). Keys need `legacy-asset:manage` (all experiences) for clothing and
  makeup the anonymous route refuses; assets the key's account does not
  own may stay undownloadable.

- **Insert a rig.** Avatar › Rig Builder (also Model › Insert Rig… and the
  command palette) opens a dialog to insert an R6 or R15 character
  `Model` with a `Humanoid` and `Animator`, `BodyColors` and the standard
  `Animate` script, built to match Roblox's own avatar models: Masculine or Feminine,
  Classic, Rthro Normal or Rthro Slender, as a mannequin, as your own
  Roblox avatar, or as any player by UserId (no API key needed; body
  scales, colours, accessories including layered clothing, clothing, body
  parts and animations). R15 rigs are `MeshPart`s with Roblox's current
  body meshes and attachments; their joints are `AnimationConstraint`s
  (with ball-socket limits and no-collision pairs) unless the place turns
  the Avatar Joint Upgrade off. Rthro Slender and the Feminine Rthro shape
  are this editor's own presets, not Roblox's. A player's rig type can be
  overridden (R6 or R15) and the dialog shows the type it builds; every
  worn asset that is not applied is named in Output; the rig's
  `HumanoidDescription` records the avatar's asset ids and colours; the
  Mannequin carries the reference's `Bone`s and socket friction; classic
  heads carry the face `Decal`.
- **Classic clothing draws.** Shirts, pants and T-shirts on a rig (and in
  any place) now show in the viewport: R6 limbs wear the template's cuts
  as decals, R15 limbs are re-mapped onto the same template and composited
  over their body colour. Imported players' templates are stored as
  `rbxassetid://` (legacy `asset/?id=` links are normalised) and a T-shirt
  becomes a `ShirtGraphic` of the rig. Clothing the anonymous asset service
  refuses is named in Output, and the limb keeps its body colour. A T-shirt
  is a centred square on the torso front, clothing also covers bodies that
  carry their own texture, and editing a Shirt, Pants or ShirtGraphic in
  Properties repaints at once.
- **Chunked `.mesh` files (versions 6.00 and 7.00).** The current Rthro
  bodies and R15 heads are Draco-compressed (`COREMESH`); the mesh decoder
  now reads them, so they render as meshes instead of boxes.

## 2026-10-08

- **Import 3D models and images as Roblox assets.** Model › Import 3D
  Model… (or dropping a file on the window) uploads an `.fbx`, `.obj`,
  `.gltf` or `.glb` through Open Cloud and places the resulting model of
  `MeshPart`s in `Workspace`; Import Image… puts a `.png`/`.jpg`/`.bmp` on
  the selected part as a `Decal`. A mesh over Roblox's 20,000-triangle limit
  is refused up front with the offending mesh named.

## 2026-10-07

- **Import from Figma in the UI Editor.** The canvas's `+` menu has
  "Import from Figma…": connect once (Figma's OAuth 2 with PKCE, through the
  browser and back to `127.0.0.1:47823`; the sign-in is kept in the OS
  credential store beside the Open Cloud key), paste a frame link, and the
  frame lands under the open `ScreenGui` as one undo step. Classes are
  inferred (a frame with a click reaction is a `TextButton`, a text field
  shape a `TextBox`, an image fill an `ImageLabel`, a vector-only group one
  rendered `ImageLabel`, an overflowing clip a `ScrollingFrame`), with
  constraints turned into position, size and anchor, auto layout into
  `UIListLayout`/`UIPadding`, and corners, strokes, gradients and drop
  shadows into their modifiers. Pictures go up through the Open Cloud key
  as decals, each once: a cache remembers what was uploaded. Signing in
  needs the app's client secret at build time, from `RBX_FIGMA_CLIENT_SECRET`
  or the gitignored `.env` at the checkout's root.
- **Figma import, second round.** The import is now a window of its own: a
  list of recently opened files, a field for a file or frame link, and the
  file as a tree that loads one level at a time down to any node, with a
  preview of the selected row. Picking a node opens a review step (name,
  class dropdown, confidence and notes per row, low-confidence rows marked,
  flatten-to-image per row); only Import changes the place, as one undo
  step. Inference now covers wrapping auto layout (`UIGridLayout`), mixed
  text styles (RichText), rotation, fill and hug sizing (`UIFlexItem`,
  `AutomaticSize`), line height, TextScaled with a `UITextSizeConstraint`,
  clipping, gradients on fills, text and strokes, image and pattern fills
  behind children, and stacked fills; a compatibility table at the top of
  `infer.rs` lists what maps, what is approximated and what is dropped,
  and every approximation leaves a note. JPEG fills upload as JPEG.
  FigBloxUI's Shop_Frame imports to a near pixel match with Figma's own
  render.

## 2026-10-06

- **Graph mode in the Script Editor.** A Code | Graph toggle in a new
  toolbar over each script shows its code as a node graph in the spirit of
  Unreal Blueprint, for people new to scripting and for accessibility.
  The script's Luau stays the only copy: places still save plain Luau,
  and the graph is drawn from the code each time Graph mode opens. Every
  Luau construct becomes nodes (functions, loops, tables, operators,
  types, comments as notes), familiar calls get friendly plain-language
  nodes, and every script in the test places comes back from the graph
  byte for byte; a script with a syntax error opens as one code block
  under a warning. Graph edits rewrite only the statements they touch, as
  one undo step. **Optimize graph** tidies the layout (flow left to
  right, few crossings, no overlaps), and node positions are remembered
  per script on this machine, never in the place. Wire dragging with type
  checks, resizable groups, a minimap, screen-reader labels and keyboard
  navigation; the Code side gains the same toolbar and a status line with
  the cursor position and this script's problems. (@Vikmanou)
- **Discord Rich Presence, switched on from Studio Settings.** A toggle in
  Studio Settings › Account that shows the open place, what's being edited
  (a script name, the viewport or the UI Editor) and elapsed time on the
  user's Discord profile. Off by default; a second toggle hides place and
  script names for anyone working on something unannounced. Connects over
  Discord's local IPC pipe (named pipe on Windows, Unix socket on Linux
  with Flatpak and Snap path probing) on a background thread; no Discord
  running means silently nothing. (@Vikmanou)
- **ViewportFrame authoring in the UI Editor.** A selected `ViewportFrame`
  opens a sheet over the canvas that draws its contents large, through the
  same bake the GUI paints, with a camera to fly, orbit and pan whose pose
  is written to the frame's `CurrentCamera` (created on the spot) and to the
  hidden pose a saved place keeps. Fit, reset and top views, a Workspace
  picker that clones models and parts in, and the frame's lighting and
  image fields beside it, updating live; a whole flight is one undo step.
  Edits inside a frame now redraw it, in the 3D view as on the canvas.
  @chteau
- **Drop shadows in the UI Editor.** The bundled API dump is Roblox's
  current one, so `UIShadow` (and the other classes newer than the old
  snapshot) is known to the Properties panel, scripts and both file
  formats. The GUI renderer draws each enabled shadow under its parent in
  the parent's rounded shape, offset, spread and blurred as set, and the
  design panel gets Figma's Effects section: one foldable group per shadow,
  in draw order, with its colour, offset, blur and spread, an eye to hide it
  and a `+` that adds one.
- **Faster checks.** Test builds keep line tables but drop full debug info,
  about a third less for the linker to write per test binary.
  `cargo-nextest` and `sccache` were measured and left out, since neither
  made the gate faster here.

## 2026-10-05

- **A Viewport font size of its own.** Studio Settings › Appearance now
  sizes the text drawn over the 3D view, drag and speed readouts, guide
  labels, the measurement box, the orientation indicator, separately
  from the panels, 8 to 24px and multiplied by the UI scale, the way VS
  Code keeps `editor.fontSize` apart from its zoom. The place's own
  BillboardGui and SurfaceGui text stays as authored, as it does in
  Studio.
- **Keyboard focus apart from selection in the Explorer.** The tree's
  keyboard cursor is its own state now, drawn as the inset focus ring over
  whatever fill the row has, so a multi-selection no longer hides where the
  keyboard is. Following the APG tree pattern's multi-select model:
  `Ctrl`+Up/Down moves focus without touching the selection, `Ctrl`+Space
  adds or drops the focused row, `Shift`+arrows extend from the anchor and a
  plain arrow still moves and selects. Tabbing into the tree with nothing
  selected focuses its first row instead of selecting it. Every selected
  row now tells assistive technology it is selected, and over a tagged
  Folder's colour the ring turns white or black when the accent would not
  show.
- **Save, Publish, Delete, Play and Stop are 44 px targets by default.**
  The File menu's Save and Publish rows and the Edit menu's Delete row,
  the Play and Stop tiles (Stop now has a tile of its own), every
  confirm or destructive button, dialogs, the colour picker's Apply,
  Delete layout, Reset layout, the Explorer menu's Delete row, Delete
  stop, clear WCAG 2.5.5 whether or not Large Click Targets is on, each
  measured by a layout test.
- **Quick Open and the command palette.** As in Studio, Ctrl+P (View ›
  Quick Open…) finds any instance in the place by name or path, a script
  opens in the Script Editor, anything else is selected, and Ctrl+Alt+P
  (View › Command Palette…) or a leading `>` finds any command instead:
  each live menu item, the transform tools, the ribbon's live commands
  (Part shapes, UI inserts, Local, Align, snapping, pivot, Sun, Terrain
  Editor, now read from one list the ribbon builds from too), and a
  "Focus" command per dock and document that puts the caret in it, so
  panels can be reached without the mouse. Rows rank prefix first, then
  word starts, then scattered letters, with this session's recent ones
  floated to the top, and each shows its shortcut. Up/Down/Home/End, Enter
  and Escape work from the field, a screen reader follows the highlighted
  row, and focus goes back where it was on close. View › Style Editor no
  longer does nothing when no window manager marks the window active.
 
- **A `Content` property can name an object.** A Content row that takes
  one, the 14 of the dump's 81 whose creator-docs entry says so, such as
  `Decal.TextureContent`, `ImageLabel.ImageContent`,
  `MeshPart.MeshContent` and `VideoFrame.VideoContent`: keeps its URI field
  with a pick button beside it, which arms the same Explorer pick a `Ref`
  row uses; a row already naming an object shows it by name, with `×` to
  clear it back to none. Only the class creator-docs says each property
  takes is accepted (`EditableImage`, `EditableMesh`, `VideoCapture`), and
  any other pick is refused under the row, as a `Ref` row refuses; legacy
  ContentIds (`Decal.Texture`, `MeshPart.MeshId`) stay URI-only, since
  they are saved as text with no way to spell an object. A picked object
  survives a binary and an XML save.
- **Smooth terrain and the Terrain Editor.** `Workspace.Terrain`'s
  voxels are read and written: `SmoothGrid`'s layout was worked out from
  a real place, whose terrain re-encodes to its original bytes, and
  `PhysicsGrid` is rebuilt beside it the way Roblox writes it. Terrain
  draws in the viewport with the parts' own material packs, blended where
  materials meet, tinted by `MaterialColors`; water is bright and clear
  in the shallows, rippling, reflecting the scene and glinting in the sun;
  and `Decoration` grows swaying grass on Grass, all scaled by the quality
  level. Home › Terrain Editor carries Studio's whole toolset, Import
  (heightmap and colormap), Generate (biomes, caves, seed), Clear, Select,
  Transform, Fill, Sea Level, and the Draw, Sculpt, Smooth, Paint and
  Flatten brushes with every option and shortcut `terrain-editor.md`
  lists, Alt-click's material picker included, each stroke one undo
  step, and the Properties panel edits `MaterialColors` per material.
 
- **Terrain edits stay quick on big maps.** A brush stroke no longer
  re-encodes, re-decodes and re-meshes the whole place each step: the
  editor previews only the chunks the brush reached and writes once on
  release, `SmoothGrid` and `PhysicsGrid` re-encode only the chunks an edit
  changed, and the viewport decodes only the chunks whose bytes differ. On
  a 2048-stud generated map a Draw step went from about 60 ms to under
  3 ms, and a release from about 300 ms to about 20 ms.

- **Freeze Rotation.** Explorer › right-click › Freeze Rotation clears a
  turned instance's `Orientation` to `0, 0, 0` while it keeps looking as it
  did, Blender's Apply › Rotation: a model's pivot loses its turn with no
  part moving, a block turned by quarter turns is re-described unturned
  (size axes swapped, surfaces and decals moved to their new faces), and a
  `MeshPart`'s triangles are baked into a new mesh, uploaded through the
  stored key as a real Roblox asset and checked before it is swapped in.
  The pivot stays where it was, unturned, and attachments and joints stay
  put, so the place remains one real Studio opens and draws the same.
  Asked for on the DevForum since 2021, and something Studio has no answer
  to.
- **Pick a `Ref` in the 3D view.** With an instance property armed
  (`Weld.Part0`, `ObjectValue.Value`, a model's `PrimaryPart`), a click in
  the viewport sets it as well as a click in the Explorer does, the way
  Studio's docs describe it ("within the game view or Explorer window").
  It lands on what a click would select, the whole model plain, the part
  with `Alt`: unless the property only holds a part, when it takes the
  part under the cursor. The hover outline previews that candidate, the
  cursor turns to a crosshair, no tool's handles or drag start under the
  click, and a click on the sky leaves the pick armed.

## 2026-10-04

- **Whole-place export, and exports that look like the viewport.** File ›
  Save to File As… writes the whole place under a name of your choosing
  (`.rbxl`/`.rbxlx`) and carries on editing that file, as Studio's Save As
  does; File › Export as glTF… writes `Workspace` with the instance tree
  kept, as Studio's own glTF export does. Unions Studio
  writes today (their parts inline in `ChildData2`) are carved instead of
  drawn as boxes, nested ones are followed, and real unions no longer fail
  the boolean on Roblox's float noise, in the viewport as well as the
  export; a union with no geometry at all draws as nothing, as in Studio,
  and cylinders keep a round cross-section on a non-square part. A
  material across a tilted facet exports the viewport's three-way blend,
  a textured mesh keeps its `Material` pack under its image (both baked
  into a texture of the part's own, never coarser than the pack), and
  Neon, Glass and ForceField export as emission, transmission and a shell
  that clears face-on and lights at its rim rather than flat colour.
 
- **Scale works from the pivot.** A selected model's Scale balls now
  stand on its box squared to its pivot, or, in World space, on the world
  axes anchored at the pivot, grown to take in a pivot standing outside
  the parts, the way Studio's own Scale tool frames it; a lone part still
  scales on its own box. Pulling a ball scales the model from the opposite
  face with the pivot carried along as a scaled point, holding `Ctrl`
  scales it about the pivot instead (and can be pressed or let go
  mid-drag without a jump), a model of one part scales as a model, and a
  resized part's pivot offset stretches with it.
- **Place version history, browse and restore.** File › Version History…
  lists the linked place's saved and published versions with who saved
  them and when, a page at a time and filterable by contributor. Any
  version can be opened as a local copy in a new editor, or restored:
  its file is uploaded as a new version, exactly as Roblox's own restore
  does since Open Cloud has no revert call, after the same confirmation
  every upload asks for, with the choice to publish it too. Before, the
  editor could only ever write a new version.
- **`Instance:GetFullName()` in Luau.** The Command Bar and scripts can
  now ask for an instance's dotted path (`Workspace.Terrain`), as Roblox
  documents it: the `DataModel` is left out, an unparented instance's path
  starts at its topmost ancestor, and dots in names are not escaped.
 
- **Edit Pivot and Reset, on the Model tab.** Studio's pivot tools
  (`studio/pivot-tools.md`): a sixth tool whose arrows, rings and
  free-drag ball move and turn a part's or model's pivot without moving
  the geometry, snapping onto the selection's corners, edge middles, face
  middles and centre, drawn as magenta points, while Snap is on, and a
  Reset that puts the pivot back on the bounding box's centre. Move's and
  Rotate's handles now stand on a lone selection's pivot, so a turn goes
  round it; dragging a model carries its `WorldPivot` along; and deleting
  a model's `PrimaryPart` leaves its pivot where it was instead of jumping
  back, as the docs ask, while clearing it puts the pivot back on the
  bounding box's centre. The hotspots stand on the model's box squared to
  its pivot, so they turn with it; Local space turns Move's and Rotate's
  handles with the pivot too; a whole model scaled at once keeps its pivot
  where the drag showed it on release; and the Snap checkbox is remembered
  between sessions. A model's blue selection outline turns with its pivot
  too, following every pivot edit, and Snap offers each part's own face
  middles and centre as well as the model box's.
- **Save and Publish to Roblox from the File menu.** File › Save to
  Roblox and Publish to Roblox upload the open place as a new saved or
  live version of its Roblox place, replacing the greyed-out Publish
  placeholder, the Open Cloud client could already do it, the editor just
  had no way to ask. A place opened from Home is already linked; any
  other file picks its game once from Home's own My Games list (or adds a
  place by its ID or link) and remembers it. Every upload asks first,
  naming the experience and place and whether it goes live, an
  overwrite on Roblox can't be taken back from the editor. A refused upload says why in Roblox's own terms, in a dialog and in
  the Output dock, rather than failing quietly.
- **Save to File and mesh export from the Explorer.** An Explorer row's
  right-click menu gains Studio's Save / Export rows: **Save to File…**
  writes the selection as an `.rbxm` (or `.rbxmx`) model file with the
  same serializers a save uses, services included, and **Export
  Selection…** / **Export as glTF…** write its parts as `.obj` or a
  single-file glTF 2.0, the geometry the viewport draws, real downloaded
  meshes included, for opening in Blender or any other 3D tool. A
  part's colour, a mesh's own texture, a `SurfaceAppearance`'s four PBR
  maps (with its tint and alpha mode) and a `Material`'s texture pack,
  tiled the way the viewport tiles it, all travel with it, and an image
  several parts share is written once.
- **The Transform tool.** The ribbon's 5th Tools button, Move's arrows,
  Scale's balls and Rotate's rings, all grabbable over the same selection
  at once, the roadmap could previously only confirm as `creator-docs`'
  umbrella name for the other three together. Checked against
  `Enum.RibbonTool.Transform` in the API dump this project syncs daily and
  Roblox's own enum reference instead: both give it the exact summary
  "provides combined move, scale, and rotate handles in a single gizmo".
  `5` picks it, continuing Move/Scale/Rotate's own `2`/`3`/`4`, including
  on AZERTY keyboards.
- **Hold `Tab` to summon the gizmo's handles to the cursor.** Studio's
  handle summoning, as Roblox's own DevForum announcement describes it:
  the active tool's handles come to the point under the cursor and go
  home when `Tab` is let go. Rotate turns about the summoned point, snapped
  onto a face's edge or vertex within Studio's published 16 pixels and
  marked in magenta (Roblox describes the snap for Rotate only, so Move
  and Scale don't snap; Transform does, for its rings), and Scale's balls stay
  within the selection's bounds. Move and Transform also gained a small
  grey ball at the gizmo's origin that drags the selection like grabbing
  its body, so summoned handles far from the part can still carry it.
  F3X's `Shift`+`X`/`Shift`+`C` snap chord and `H` help overlay were
  looked at and deliberately not adopted: they are a plugin's
  conventions, not native Studio's.
- **Dragging a multi-selection from any of its Explorer rows.** Pressing a
  selected row other than the selection's anchor used to narrow the
  selection to that row before the drag could start, so only the anchor
  row carried the whole selection. The narrowing now waits for a release
  that never became a drag, as in a desktop file manager: press-and-drag
  on any selected row moves all of them, and a plain click still selects
  just that row.
- **Summoned handles no longer snap on curved meshes.** On a dense mesh
  such as a sphere or a character's body, Rotate's `Tab` summon used to
  snap onto whichever tiny triangle edge was nearest. A mesh face's edge
  now counts only where the surface really creases (more than 30 degrees,
  this editor's choice, Roblox publishes none) or the mesh is open, and a
  corner only where two such edges meet; a curved region has neither, so
  the handles land on the cursor's own point with no magenta dot.
  Low-poly facets, flat faces and boxes, wedges and cylinders snap as
  before.

## 2026-10-03

- **A standing audit of how the Properties panel renders every Roblox
  type.** A new test walks every property the live API dump declares a
  default for and fails if one ever falls into the panel's plain-text
  catch-all without being one of the few types that are genuinely just
  typed text by design, confirming the type-coverage pass is complete
  (`CFrame`, `BrickColor`, `Ray`, `Vector3int16`, `Faces`, `Axes`,
  `NumberRange`, `UDim`, `UDim2`, `Rect`, `OptionalCFrame`,
  `PhysicalProperties` and `Font` already each have their own widget) and
  keeping it that way as new types arrive through the daily dump sync.
  @chteau
- **Script Templates window.** File › Script Templates… (or the ribbon's
  Script menu › Manage templates…) opens a window for the starter scripts
  the Model and Script menus offer, so adding one no longer means a file
  manager and a text editor. Create a template from empty, a class's
  starter or a copy of another; rename, duplicate, move it to another
  class, import `.luau` files or delete it; edit it with autosave; and
  customise or reset each class's default starter. Files that can't be
  used as templates are listed with the reason, and the menus update the
  moment anything in the templates folder changes.

## 2026-10-02

- **No stale tooltips after a scroll.** Scrolling a panel with the wheel
  under a still mouse no longer leaves a tooltip behind, a property name
  hovered just before the scroll used to open afterwards over whatever
  row had moved under the pointer, and stay. Hover is now re-checked once
  the scroll lands, in every window, so the highlight and the tooltip
  follow the row that is actually under the pointer.
- **Property category order.** The Properties panel now lists categories
  in Studio's own order, Appearance, Data, Transform, Pivot, Behavior,
  Collision, Part, then the rest by name, instead of alphabetically, with
  Tags above Attributes at the bottom as in Studio. (@Vikmanou)

## 2026-10-01

- **Explorer ordering fixes.** A duplicate now sits right after its
  original instead of at the end of its parent, as it does in Studio, and
  stays there once saved. A service ticked to show under Default services
  (Chat, say) takes Studio's place for it, between SoundService and
  TextChatService, instead of the end of the list.
- **`GetPivot` and `PivotTo` in Luau.** The Command Bar and scripts can now
  read a part's or model's pivot with `:GetPivot()` and move it with
  `:PivotTo(cframe)`, a model carries all its parts along, using the same
  pivot the Properties panel's Origin row already showed. (@Vikmanou)
- **Renderer calibration.** Studio Settings › Viewport › Advanced now lets
  you nudge the three constants the renderer was tuned with, the sun's
  base strength, how thick Atmosphere haze is per stud, and Plastic's
  highlight, for a place that looks off against Roblox. The defaults
  render exactly as before, and each has a reset. (@Vikmanou)
- **Search the Explorer.** The search field above the Explorer tree now
  filters it as you type, showing every matching instance under the path
  to it. A result can still be expanded and browsed without clearing the
  search, which real Studio doesn't allow, and searching doesn't lose your
  selection. Escape clears the search and brings the whole tree back.
  (@Vikmanou)
- **Ctrl/Shift-click in the Explorer.** Ctrl-click (Cmd on a Mac) now adds
  a row to the selection or takes it out, and Shift-click selects every
  visible row from the last row clicked to this one, as in Studio;
  Ctrl+Shift-click adds that range to the selection. Both used to replace
  the selection. Shift with the Up and Down arrows, Home or End does the
  same from the keyboard. (@Vikmanou)
- **Named dock layouts.** Studio Settings › Layout can now save the current
  arrangement of docks under a name and switch back to it with a click,
  which panels sit where, how big, and which float or are closed. The one
  in use is marked Active, and each can be deleted. (@Vikmanou)
- **Auto-Recovery.** While a place has unsaved changes, the editor now
  writes a copy of it in the background every few minutes, so a crash or a
  killed window costs minutes of work instead of everything since the last
  Ctrl+S. Studio Settings › Files & recovery turns it on or off (on by
  default), sets the interval (1 to 10 minutes, four by default) and opens
  the folder the copies are in. Saving deletes the place's copy. A copy
  left by a session that crashed is kept, moved aside under a timestamped
  name when its place next opens. Two editors open on the same place each
  keep their own copy, so neither's save or crash check touches the
  other's. (@Vikmanou)
- **File › Open Auto Saves** opens the folder Auto-Recovery's copies are
  in, the way Studio's own File menu does. (@Vikmanou)
- **Menus work from the keyboard.** In every dropdown menu (the `⋯`
  overflow menus, the ribbon's insert menus, the Argon and Wally pickers),
  Up and Down now move through the rows, Home and End jump to the ends, and
  Enter or Space picks the highlighted one. Before, an open menu could only
  be closed from the keyboard, not used. (@Vikmanou)
- **The Explorer's right-click menu from the keyboard.** Shift+F10 (or
  the Menu key) opens it on the selected row, and inside it the arrows,
  Home/End, Enter and Escape work as in the other menus; closing it puts
  focus back where it was. (@Vikmanou)
- **Script font size.** Studio Settings › Appearance › Script font size is
  live: the Script Editor's text, 8 to 32 px, saved with the other
  settings. It sits on top of the UI scale, so the Script Editor now grows
  and shrinks with the rest of the window too, which it didn't before.
  (@Vikmanou)
- **Pick an instance for a reference property.** A `Weld`'s `Part0`, an
  `ObjectValue`'s `Value` and every other property that points at an
  instance were read-only, and an unset one wasn't listed at all. Now an
  unset one shows as `nil`; click it, then click an instance in the
  Explorer, and the property points there, the way Studio does it. Escape
  backs out, `×` clears it, and a pick of the wrong kind of instance (a
  `Folder` for a `Part0`) is refused with a message. (@Vikmanou)
- **Edit a `Content` property as an asset URI.** A `Decal`'s `Texture` or a
  `MeshPart`'s `MeshId` was read-only in the Properties panel; it is now a
  field. An empty field (or `0`) clears it, a bare number becomes
  `rbxassetid://<id>` the way Roblox's own `Content.fromAssetId` does, a
  number that is no asset id is refused, and any other URI is kept as typed.
  A `Content` pointing at an instance in the place stays read-only; wiring
  an instance picker to it is what is left. (@Vikmanou)
- **Your script templates in the Model menu.** Templates in the
  `script_templates` folder were only in the ribbon's Script menu; the menu
  bar's Model menu now lists them too, at its end after Group/Ungroup,
  named the same way (`Insert Enemy AI (Script)`). (@Vikmanou)
- **Choose the Explorer's default services.** Studio Settings › Explorer &
  Output › Default services is live: click a service to list or hide it in
  the Explorer while Show all services is off, and reset to go back to
  Studio's own set. Only what you change is saved. (@Vikmanou)

## 2026-09-30

- **Light and High contrast themes.** Studio Settings › Appearance ›
  Theme's two faded cards are live: Light puts the editor on a pale
  neutral ground with dark text, a deeper indigo, light syntax colours in
  the Script Editor and the class icons' light variant; High contrast is
  pure black with white text and solid borders, every label at 7:1 or
  better. Both are built in like Default, switch instantly, and can't be
  shadowed or uninstalled. A theme's `theme.json` can now say
  `"mode": "light"`, and the accent colour's fix darkens a colour that
  fails on a light theme instead of offering nothing.
- **Install and uninstall themes from Settings.** Appearance › Theme takes
  a GitHub repository link and installs the theme in it without freezing
  the editor, then switches to it; a link or download that isn't a theme
  says why right under the field. The theme in use can be uninstalled
  from beside the dropdown, which goes back to Default.

## 2026-09-29

- **The editor is much lighter when nothing is moving.** The 3D view used
  to draw, copy back and repaint the whole window at the display's full
  rate even over a still place; it now draws only when something could
  change the picture: an edit, the camera moving, an asset arriving, or
  effects that move on their own (particles, beams, trails, ForceField).
  An idle editor went from 29% of a CPU core to about 1.5%, and the
  Viewport dock's frame rate reads Idle meanwhile. A big place animating
  its own effects costs less too (39% to 32% on a 16 742-instance place),
  since the Explorer no longer re-walks the whole place every frame. The
  3D view also reserves far less video memory: 596 to 272 MiB for a small
  place at the lowest quality level, 1366 to 1124 MiB for a big one at the
  highest.

## 2026-09-26

- **Studio Settings (`File › Studio Settings…`, `Alt+S`).** One window
  for every preference the editor keeps, on ten pages, each row changing
  the same setting the menus and docks change, so they always agree.
  The free camera's mouse sensitivity, speed and smoothing can now be
  set, and the snap increments and Output timestamps are remembered
  between launches. Appearance adds your own accent colour, checked so
  buttons, links and focus rings stay readable (a colour that fails is
  offered lightened until it passes) and applied to the whole editor at
  once, plus colours for each transform tool. Argon's settings can be
  edited per game or per place. `Ctrl F` searches every setting by name,
  description or `settings.json` key.
- **Scripts can be debugged in the Script Editor.** The Debug button (F5)
  runs the open script against the place, and clicking the gutter sets a
  breakpoint. Right-clicking the gutter offers the other kinds Studio
  has: conditional, logpoint and temporary. The Edit Breakpoint popup
  takes a condition and a log message. A paused script shows where it
  stopped. You can resume it, step into, over or out, or stop it. The new
  Watch dock lists the paused function's variables and evaluates your
  own watch expressions. The Call Stack dock shows how it got there, and
  clicking a row shows that function's variables instead. Breakpoints
  move with their lines as you edit, and one on a one-line loop stops on
  every iteration.
  When the script finishes, its changes land as one undo step. If you
  edited the place while it ran, they are discarded, with a warning. It
  uses Luau's native breakpoints and steps instruction by instruction
  only while it has to, so a debug run is about 1.5× slower than a normal
  one, and it runs on a thread of its own, so the editor stays
  responsive while a script is paused.
- **The script editor now uses `luau-lsp` for autocomplete, hover and
  error squiggles, and a new Script Analysis dock lists every problem in
  the place.** `luau-lsp` is built into `rbxstudio`, so there is nothing
  to install; the editor starts it the first time a script opens. It
  sees the whole place through a Rojo-format sourcemap, so
  `require(script.Parent.Module)` and `workspace.Baseplate` both resolve,
  and Go to Definition follows a name into the module it came from.
  Roblox's API types and documentation are cached per Studio release and
  only fetched again when Roblox ships, so completion knows every class,
  member, service and `Enum`, with descriptions. Script Analysis covers
  scripts no tab has open, and clicking a problem jumps to it.
- **Themes reach the whole editor, and switch without a restart.** A theme
  is now a folder with a `manifest.json` (name, author, description,
  version, preview), and it can restyle everything the editor draws: every
  colour, the spacing and the type scale, the toolkit's widgets and the
  class icons. It can also make the window transparent or blurred, add a
  glow to hover states, and put a background image behind or over the
  chrome. The editor's own look is now the built-in Default theme, which
  can't be uninstalled and renders pixel for pixel as before. Anything a
  theme leaves out, icons included, comes from Default. Naming another
  theme in `appearance.json`, or saving a file of the active one, applies it
  within a second. `THEMES.md` documents the format. Installing a theme from
  a GitHub link works underneath but has no button until the settings
  screen exists.
- **`ForceField` follows Roblox's own description of the material.** A
  plain part is now a still shell that is faint face-on and solid at its
  edges, instead of an invented honeycomb. A `MeshPart` with a `TextureID`
  animates the way Roblox describes: the image's red channel is matched
  against a window of values that wanders over a 12-second cycle, and its
  alpha sets how strongly those texels show. This runs in the viewer
  window, the browser build and Studio's viewport. A `--screenshot` stays
  the same still frame every run, and the new `--elapsed <seconds>` renders
  any moment of the cycle. A shell now shows its far side through its near
  one, glows where it cuts through other parts at quality levels 16 and up
  (Roblox turns that off at 15 and below), and goes solid wherever a mesh's
  vertex colours have their alpha lowered, which is how Roblox lets a mesh
  draw a border on a flat stretch of shell. A `ForceField` mesh is also drawn
  see-through now; before, only plain parts were.

## 2026-09-25

- **A bare `rbxstudio` opens a launcher instead of refusing to start.**
  The first launch walks through creating an Open Cloud API key on the
  Creator Dashboard (with a deep link to its API Keys tab), then checks
  the pasted key against Roblox and lists every permission it holds or
  lacks, required and optional, with restricted grants named. The key is
  stored encrypted in the system keychain (Keychain, Credential Manager or
  Secret Service), never in a plaintext file; an old `api_key` file is
  moved there and deleted. Every later launch opens Home: New (Baseplate,
  Open a file), Recent (with the Roblox place each file came from), and
  My Games (personal and group experiences with their icons, and adding
  one by its place ID or link), where picking a game downloads it and
  opens it in the editor without overwriting a local copy unasked. The
  sidebar's key card opens Roblox publishing, to check, replace or remove
  the key. `rbxstudio <file>` still opens the editor directly.
- **Inventory → Read is a required API key permission.** The Inventory
  API's list of created places is the only way an unrestricted key can
  reach its owner's private experiences, so without it My Games would
  miss them silently. `rbxcloud check` prints the same pass/fail list the
  launcher shows.
- **`rbxstudio --setup` opens the API key wizard even with a key
  stored**; a key saved there replaces the stored one. When the system
  keychain can't be reached, the wizard still finishes: the key works
  until the app closes and Done says it wasn't stored. Home's Open file
  now reports a file picker that can't open instead of doing nothing.
 
- **My Games opens from a cache and picks an owner from a dropdown.**
  The last listing and its icons are kept on disk per account, so Home
  shows them at once and refreshes in the background ("Updating…"),
  downloading only icons that changed. A dropdown next to the title
  switches between your own games and each group you manage; a group's
  games are fetched when it is picked, since Roblox rate-limits the group
  listing to a few requests every five seconds, which made fetching every
  group up front take tens of seconds. The personal listing's lookups run
  in parallel: about 2.5 s instead of 25 on an account with 40 created
  places and 15 groups.

## 2026-09-24

- **The Script Editor gets its table-stakes conveniences.** Ctrl+F and
  Ctrl+H open the editor's own Find/Replace bar. Ctrl+Shift+F is Find All
  / Replace All over every open script. Alt+F is Studio's Script Function
  Filter. Ctrl-click, or Go to Definition in the right-click menu, jumps
  to where a name was declared, resolved by block scope from the lexer's
  tokens without waiting for `luau-lsp`. Multi-cursor editing and column
  select were already in GPUI Kit's editor. Ctrl+D adds a cursor at the
  next match of the selection and Shift+Alt+L one at every match, through
  a vendored `gpui-base` with the one selection API the kit keeps
  private.

## 2026-09-23

- **Fixed: the Script Editor coloured code with a light-theme palette.**
  GPUI Kit only swaps its syntax palette for the one a theme file's
  `highlight` block defines, and the editor's theme has none, so navy
  keywords and dark-red builtins landed on the editor's near-black
  background. Themes without a block now get the kit's dark palette; a
  user theme with its own block keeps it.
- **The Argon review's Diff window is redesigned.** It opens at 1100×720,
  resizable, with the batch's changes listed on the left under Additions,
  Updates and Removals, an added container's contents as a tree under it,
  and the selected change on the right: its properties before and after
  in the Properties panel's own words, a script's source as a unified diff
  with hunks that expand what they hide, and what an added or removed
  container holds. Accept and Cancel sit in its footer. Under 760 px the
  list becomes a picker bar over the detail. The Diff Lines Limit setting
  now caps the rows drawn rather than adding a trailer line.

- **The Viewport dock is laid out to the redesign.** Its settings sit in
  four sections, Rendering, Camera, Overlays and Dragging & snapping, as
  columns when the dock is wide, a 2×2 grid at a middling width, and one
  column when narrow. Every row is a label with its control flush right:
  the graphics-quality dropdown, the screen size as a width × height
  field with a swap button and a preset menu, the frame rate with its
  frame time, and a switch for each view setting.

- **The Wally dock is rebuilt to the redesign.** A rail with Home,
  Installed and Updates sits beside the page; below 720 px it becomes a
  band over it. Home shows the registry's featured packages and, as you
  type, search results with a realm switch (Shared / Server / Dev, the
  sections a package may go in, as Wally allows them), a version picker
  and Add. Installed reads the place's own `_Index` folders back, with
  each package's realm and description; Updates lists what the registry
  has newer, with an Update button that replaces the old version in
  place. The registry unreachable, the dock says so and offers Try
  again; install results and registry errors go to Output.

- **The Argon dock is rebuilt to the redesign.** The connection sits on
  the left: the Argon mark, the CLI's version, and a status badge for
  Disconnected, Connecting, Connected, Error and a pending review; under
  it one line of context, then the `host : port` field, a "?" that opens
  a "Getting started" popover, and the Connect / Disconnect / Dismiss /
  Accept and Cancel buttons. The plugin's settings fill the right as
  cards under Connection, Sync, Two-Way Sync and Workflow headers, with a
  Global / Game / Place switch (Game and Place only once a published
  project is connected) and Restore defaults. The dock lays out for its
  own width: two columns above 900 px, stacked below it, one column of
  cards under 588 px, a wrapped action row under 388 px, so it reads the
  same docked at the bottom, at the side, or floated. While disconnected
  the dock says whether the Argon CLI is installed (its path in a
  tooltip) or links to Argon's install page, and the settings column
  keeps its scroll thumb in view. The Argon and Wally dock menus are now
  called "Argon dock options" and "Wally dock options".

- **Disconnecting from Argon no longer freezes the app.** Disconnect,
  and closing a place while connected, used to wait for the connection's
  background poll to finish, which could hold the whole window for over
  half a minute. The connection is now dropped at once and winds down on
  its own.

- **Auto Connect stays quiet without Argon.** When the Argon CLI isn't
  installed, opening a place no longer tries to connect and fails; the
  dock stays Disconnected and Output notes that Auto Connect was skipped.
  Connect still works by hand, for a server in WSL or on another
  machine.

- **Connecting to Argon no longer duplicates the place.** Before, every
  instance the server sent was added on top of what the place already
  had. Now, on connect, the place and the server's project are matched up
  by name and class: instances the server knows are updated in place,
  and instances it doesn't know are removed, unless Keep Unknowns is on
  or the project marks them as kept. Initial Sync Priority decides who
  wins: Server (the default) changes the place to match the files, Client
  changes the files to match the place, None connects without changing
  either. Override Packages off keeps server changes out of anything
  under a `PackageLink`. When the connect would change more instances
  than Changes Threshold allows, the dock asks first, as it does for a
  live batch.
- **The rest of Argon's settings do what they do in the plugin.** Auto
  Reconnect retries five seconds after a dropped connection; HTTPS
  connects over TLS; Two-Way Sync (off by default, as in the plugin)
  decides whether edits go back to the files at all, with Only Code Mode
  and Syncback Properties choosing what goes; Display Prompts and Changes
  Threshold decide when a batch asks first, and the threshold is now
  "more than", as in the plugin, instead of "five or more"; Open In
  Editor sends a synced script to your OS editor instead of opening it
  here; Log Level filters what Argon writes to the Output dock; Diff
  Lines Limit caps how much of a script the diff window shows.
- **Argon's own settings, per level.** The Argon dock's settings model is
  now the plugin's: the same 15 settings with the same defaults, resolved
  Place → Game → Global → default, stored in `settings.json` under `argon`
  with only the overrides. The Game and Place levels are identified by the
  connected project's own game and place IDs (an unpublished project has
  neither). The first setting wired up is Auto Connect, on by default as in
  the plugin: opening a place now tries the remembered Argon address at
  once, so a machine without `argon serve` running sees the dock's error
  state instead of Disconnected until it's dismissed.

- **The snap popover follows the redesign board.** Opening the ribbon's
  snap pills now shows a 248px surface with one section per unit: a
  title row with the unit and a switch, then a single-field stepper with
  its − and + at either end and the value centred in mono. A switched-off
  section goes flat and out of the Tab order, and both pills take the
  accent hairline while the popover is open. Same increments, same
  shortcuts, same IDs. The pills themselves grow to the board's 26px with a
  13px icon and a 6px gap, and a switched-on toggle's knob is pure white
  everywhere in the editor, as the palette specifies.

- **The editor ships its own fonts.** Manrope and JetBrains Mono (both OFL,
  licences in `assets/fonts/`) are embedded and registered at startup, so
  the chrome no longer falls back to the platform font on a machine that
  doesn't have them installed.

- **The editor's chrome is restyled: sober, near-black, one accent.** Every
  surface, border, text colour, radius and type size in `tokens.rs` (and the
  toolkit theme mirroring it, `assets/themes/dark-soft.json`) now follows
  the redesign reference: three surface tones, three text tones, faint
  white hairlines, and `#6C7FDB` reserved for active and selected state.
  Booleans in Properties are pill toggles now, not checkboxes. Section
  headers are small uppercase labels, rows sit 7px apart without separator
  lines, and a toggle is pinned to the right edge of its row. The ribbon's transform tools sit in
  one bordered card, the snap values are bordered pills, document tabs
  float with an accent underline, and a dock with a single tab shows a
  plain title instead of a tab pill. The Output dock spans the full window
  width under both side docks, its four level filters are one segmented
  control, and its search box fills the strip. The Command Bar gets a `>`
  prompt and a `Luau` badge. The 3D view also stops being letterboxed to the
  UI Editor's canvas resolution unless the UI Editor is actually open.
  Properties also gains the reference's breadcrumb (class icon, name,
  parent) under its filter, controls parked at the row's right edge with
  the name taking the rest of the row, and every field, search box and the
  Command Bar show an accent border while focused. Icons, logo, layout and
  behaviour are otherwise unchanged.

## 2026-09-22

- **The Argon review prompt has a real Diff window, and the connection
  address is remembered.** A "Diff" button on the batch review prompt opens
  a second window (`shell::argon_diff_window`, the same fixed-size floating
  shape as the `ColorSequence`/`NumberSequence` graph, own title bar and
  all) listing every addition, update and removal in the pending batch,
  an addition's own name/class and nested-descendant count, an update's
  changed properties as "before → after", a removal's name/class. It holds
  no copy of the batch: every frame it re-reads whatever review is
  currently pending, so it closes itself the moment Accept or Cancel (still
  the dock's own buttons) resolves it. Also: the address Connect last
  actually succeeded with is now saved to `Settings` and reused on the next
  launch, instead of always starting back at `localhost:8000`.

- **The Argon dock talks to the real thing.** Connect now opens an actual
  HTTP+MsgPack connection to a locally-running `argon serve`
  (`crate::argon_client`, the same protocol `argon-rbx/argon`'s own Studio
  plugin speaks), long-polling for changes in the background and applying
  them to the DOM as one undo step, additions, property/name/class
  updates and removals, with a review prompt ("N additions, N updates, N
  removals") before a large batch lands, the same threshold Argon's own
  plugin uses. Local edits sync back out too: an instance added, changed or
  removed in `rbxstudio` while connected is pushed to the server on a short
  debounce. Verified end to end against a real `argon serve` session.
  `ExecuteCode` messages (server-sent Luau) are decoded and always
  discarded, running code a network message asked for is a boundary this
  client doesn't cross, unlike the reference plugin. Two known gaps: a
  reparent doesn't sync back out (Argon's own wire protocol has no field
  for it), and an update's omitted properties are left alone rather than
  reset to their class default.

- **The Wally dock searches and installs for real.** Typing in the dock's
  search field now hits the real `api.wally.run` registry (debounced) and
  lists results; picking one resolves its whole dependency graph, a BFS
  matching Wally's own resolver (`crate::wally_client::resolve`), erroring
  cleanly on an unsatisfiable requirement rather than installing the wrong
  version, and installs every resolved package into the DOM as one undo
  step, in Wally's own real on-disk shape: each package's content under
  `Packages/_Index/<scope>_<name>@<version>/<name>`, a sibling alias
  `ModuleScript` per dependency edge, and a top-level alias only for the
  package actually picked. No separate "install via Argon" path exists,
  the same DOM insertion reaches a connected Argon session automatically
  through the write-back sync above, and is native when one isn't
  connected. Two known gaps: no `wally.lock` (two installs can pick
  different compatible versions of a shared dependency), and version
  discovery is search-based, so a non-default registry isn't supported.
 

- **The Script Editor has its own docks: Argon and Wally.** Two new bottom
  docks, tabbed beside Output, show up only while the Script Editor is the
  open document, and the Viewport dock steps aside while they're there,
  since the 3D view isn't on screen either way. The Argon dock is shaped
  after Argon's own Studio plugin: it actually checks whether the `argon`
  CLI is on PATH and shows the real version if so, and its address field is
  a real, editable one, but Connect stays inert, the same way an unbuilt
  ribbon command stays visible and greyed rather than disappearing, since
  Argon's live sync protocol isn't public yet (see ROADMAP.md). Wally's
  dock is the same shape (an Add Package action, inert for the same reason
its resolver is its own effort).

- **The 3D view shows a GUI at the screen it was built for.** A `ScreenGui`
  laid out on a 1920×1080 canvas used to be laid out again at whatever size
  the viewport panel was, so it never looked the way it was built. The
  Viewport dock has a Screen setting now, the same one as the UI Editor's
  resolution: pick a device, type a size or turn it, and the scene is
  letterboxed to that screen's shape with the GUI laid out at its size, as
  Studio's device emulator shows it. The viewport follows the canvas's
  resolution from the start, 1920×1080 until another is chosen; "Viewport
  size" goes back to the panel's own.

- **The UI Editor's canvas works like Figma now, and keeps up with a drag.**
  Its sidebar leads with a design panel, position with align-to-parent and
  an anchor grid, W/H with an aspect lock, auto layout, opacity, corner
  radius (per corner too), fill with hex and a gradient, stroke, and
  constraints, where every number's label scrubs and a value Roblox keeps
  on a modifier makes the `UICorner`, `UIStroke`, `UIPadding` or layout it
  needs as you edit it. The insert bar draws: pick a tool (or press F, T,
  B, X, L, G) and drag the element out where it goes; a switch beside it
  picks whether the canvas writes Offset or Scale. The canvas shows the
  selection's size, rounds corners from handles, shows an auto layout's
  gaps and padding as bands you drag and reorders a list by dragging a
  child, edits text in place on a double-click, and takes Sketch's keys,
  paint order, fit and zoom to selection, Space to pan, Shift and Alt on
  every drag. A drag step on a text-heavy screen went from 27 ms to 4 ms:
  laying the screen out again after each edit no longer re-shapes every
  label (see BENCHMARKS.md). Open Explorer rows now stay open across an
  edit.

- **The Style Editor is the UI Editor, with a canvas.** Editing a
  `ScreenGui` meant picking its descendants out of the Explorer and typing
  `UDim2`s into Properties, with the 3D view the only picture. The document
  now opens on a Figma-style canvas beside the unchanged style sheets
  (its Stylesheet sub-tab): select a `ScreenGui` or anything in it and that
  screen alone is drawn, by the viewport's own GUI renderer, with no scene
  behind it, at a device preset, a typed size or turned on its side. Click
  or marquee to select, drag, resize and rotate one element or the whole
  selection at once, nudge with the arrows, snap to siblings and the parent
  along smart guides, hold Alt for distances, align, distribute, group into
  a fitted `Frame`, insert elements from a floating bar, and make a screen
  responsive in one click (offsets folded into scale, fixed shapes kept by
  aspect ratio), every edit one Ctrl+Z, written the way a typed Properties
  value is, and measured the way the renderer lays it out: inside the
  parent's `UIPadding`, through `UIScale`, aspect and size constraints. A
  part's `SurfaceGui` or a `BillboardGui` goes on the canvas too, at its
  own canvas size. While it is up the Explorer lists only
  the UI, and the Properties, Output and Viewport docks step aside for a
  property sidebar built from the same rows; leaving it puts them back as
  they were. A new `GuiObject` inserted anywhere is now a visible box rather
  than a 0×0 one.

- **Properties shows a part's `Origin`, and typing one moves it there.**
  Studio lists where a part or model's pivot stands in the world under
  Transform; it was missing here, so filtering for "origin" or "position"
  found nothing. The row reads `GetPivot`: a part's `CFrame` times its
  `PivotOffset`, a model's primary part or `WorldPivot`: and an edit moves
  the instance the way `PivotTo` does, carrying a model's parts and its
  pivot together as one undo step, with a rotation left untouched kept
  byte-for-byte. The filter now also finds a `CFrame` row by its Position
  and Orientation fields. On a US keyboard, `Shift`+`2` reaches the move
  increment field again: GPUI reports it as the `@` it types.

- **The docks move.** A panel's home used to be the order of three
  `.child()` calls in the render code, so there was nothing a gesture could
  change. It is data now, and the tab is the handle: drag a dock's tab to
  another edge, onto another dock's strip to become a tab of it, or onto a
  dock's half to split the edge and make a new dock there, the half that
  lights up is the size the new dock will be, because it *is* that half. An
  edge holding nothing grows a ghost dock while a drag is in flight, easing
  open and shut, so an edge you emptied can be filled again. Drag a tab past
  the window's own edge and the dock tears out into a window of its own,
  rendering the same editor rather than a copy of it; close that window and
  the panel goes back where it started. A dock closes from the × on its tab
  and comes back from the ribbon's Home tab or the View menu, whose three
  entries had been placeholders since the menu was written. Everything,
  which panel is on which edge, in which dock, showing which tab, how big
  each edge is, what is floating and what is shut, survives a restart.
  "Move to Left/Right/Bottom", "Float" and "Close" are on every dock's own
  menu too, and that is not decoration: the accessibility guidance this
  project follows treats drag-only rearrangement as a failure rather than a
  gap, so the drag is the fast path and the menu is the one that has to
  exist. Both go through one transform, so they cannot disagree.

- **A dragged part squares itself onto what it lands on.** Dropping onto a
  wedge's slope, a ball or a cylinder's side turns the selection onto that
  face the way Studio's `snapRotationToPrimaryDirection` does, keeping the
  grab-time orientation otherwise (`Alt` holds it as is), and every one of
  those surfaces now gets its own frame for the grid snap and guides, a
  ball's latitude and longitude, a cylinder's cap and side, a mesh's face
  from the triangles under the cursor. After a handle drag the distance
  label turns into Studio's measurement box: type a length and the
  selection moves by exactly that, as one undo step. The handle trails a
  line back to where the drag began, every guide is Studio's one pixel
  wide, the line pass now draws after the tone map, so a hairline keeps
  its colour, and a key press over the viewport no longer wipes the hover
  ruler and cue until the mouse moves.

- **A `SurfaceLight` lights its whole face.** It shone as a cone from the
  face's centre, so its patch was half the width of the frustum its own
  guide draws; the shader now measures from the nearest point on the face,
  and the lit area is the guide's.

- **`BrickColor`, and the numbers Studio computes, in Properties.** The
  full 208-colour table from Roblox's docs backs a `BrickColor` row that
  reads the nearest palette colour off `Color` and writes a pick back to
  it, and `rbx_lua`'s `BrickColor` uses the same table now, so the two
  cannot disagree. `Mass`, `CenterOfMass`, `CurrentPhysicalProperties` and
  the assembly's mass and centre show read-only, computed only where
  Roblox documents exactly how. A file that stores `Color` or `Size` under
  its canonical name renders them, names are normalised once, at load,
  and a script reading a property the file never stored gets Roblox's
  default instead of nothing.

- **The Viewport dock works from the keyboard and at any UI scale.** Its
  settings are one Tab stop walked with the arrow keys, the way Properties
  is, every select shows a focus ring, and the dock keeps its proportions
  at 0.5× and 2×.

- **A binary save no longer zeroes what an instance left unset.** When one
  Part of a place stored a property and another did not, the writer filled
  the gap with the type's zero, a Part inserted from the Explorer saved
  with `CanCollide` off and no size, and one copied Part's `archivable`
  was enough to make Studio drop every other Part on its next save. The
  gap is filled with the class's own default now, infinite ones included,
  and a load never renames a property to a name Studio cannot read back
  (a package link keeps `PackageIdSerialize`). Move and Scale show only
  the handle being dragged, as Studio does, and draw over the guides
  rather than under them.

## 2026-09-21

- **`Highlight` draws.** The class a script reaches for to call attention to
  something had nothing behind it here at all, parenting one to a model did
  nothing. It now draws what Roblox documents: a silhouette outline around
  the adornee and a solid interior over it, each with its own colour and
  transparency, and both `DepthMode`s, so a highlight either shows through
  whatever stands in front of it or stops where the object stops being the
  nearest surface. The silhouette is the object's own, not the box around
  it, a ball outlines as a circle, a wedge as a triangle, a downloaded mesh
  as its own polygon, because the covered geometry is re-drawn, position
  only, into a mask the frame is then painted from, through the same buffers
  the shadow pass already instances. A place with no highlight in it compiles
  none of the six pipelines and allocates no mask.

- **Tags stopped showing up twice in Properties.** The panel listed every
  property the instance carried and left out only the ones the reflection
  dump tags `Hidden`: but `Tags` and `AttributesSerialize` are not in the
  dump at all, so both got an ordinary row showing their packed bytes,
  sitting a few rows above the Attributes/Tags section that is their real
  editor. Two editors for one value, one of them useless. Neither gets a
  row now, which is also what Studio does.

- **The insert picker's classes carry their own icons, and the kit grew
  five drawings to cover them.** A list of several hundred class names with
  nothing but text beside them is a list you read rather than scan, so each
  row now draws the same identity icon the Explorer tree gives an instance
  of that class, through the same `explorer::resolve_icon`, so the two can
  never disagree. A row whose parent cannot take the class fades its icon
  along with its label, since a kit tile carries its own colours and
  greying the words alone left the row looking half-disabled. Rasterized
  tiles are memoized now: the picker rebuilds its list on every keystroke,
  and re-rendering an SVG per row per frame is not something that survives
  contact with a real place. Five classes a creator reaches for had no tile
  in Roblox's own metadata and so had no tile here, `StyleSheet`,
  `StyleRule`, `StyleLink`/`StyleDerive`, `IntersectOperation` and
  `BodyColors`: and now have one each, drawn to the kit's own spec in both
  the dark and light variants; twenty-two more are pointed at the family
  tile they belong to (a `FileMesh` is a mesh, a `KeyframeSequence` is an
  animation). What still falls back to a Lucide glyph is the long tail:
  `ReflectionMetadata*`, the `Studio*` plugin objects, the `DataStore*`
  option bags and the debugger's own instances.

- **The Explorer edits the place from its own rows.** Inserting used to
  mean two keyboard shortcuts or a trip to the ribbon, and renaming meant
  finding the `Name` field in Properties. Hovering a row now reveals a `+`
  (`Ctrl+I` from the keyboard) that opens a searchable list of every class
  the API dump marks browsable, inserting straight under that row; a class
  that parent cannot take is greyed rather than missing, so you learn the
  constraint from the list instead of from its absence. Right-clicking a
  row opens Cut, Copy, Duplicate, Paste Into, Rename, Insert Object…,
  Group as Model, Ungroup and Delete, each greyed by exactly the guard its
  own handler returns early on. `F2` renames in the row. Cut is real now
  rather than a greyed placeholder, in the menu, the Edit menu, the ribbon
  and `Ctrl+X`: and, in the same spirit, deleting a *service* is refused
  everywhere instead of quietly producing a place with no `Workspace`.
  Real Studio's two insertion preferences ride along behind the picker's
  own `⋯`, persisted: numbered names for new instances, and whether
  selecting expands the tree to reveal what was selected.

- **Bounded properties get a slider.** A `Transparency`, a `ClockTime`, a
  `GuiObject`'s `Rotation`: anything whose value has a real floor and
  ceiling, now shows a rail beside its number field, and the two edit the
  same value: drag the rail or type the number. The reflection dump carries
  no bounds, so which properties have one and how finely each steps is a
  named table (`properties::ranges`), and a range there only decides how far
  the rail reaches, the field still takes anything the parser does, so a
  frame really can be rotated 400°. A drag commits every step, so the
  viewport follows the rail rather than waiting for it to be let go, and the
  whole gesture still undoes in one. This is the first slider in the editor;
  it is built from `gpui_base`'s unstyled parts and skinned as a field box,
  because the toolkit's finished one sizes itself in `rem` and would ignore
  the UI scale.

- **Numeric properties open like Studio's, and the panel has one left
  edge.** A `Vector3`, a `UDim2`, a `CFrame` and every other multi-number
  value used to take the row's whole width and lay its components out side
  by side, three fields sharing a 150px column, each too narrow for a
  digit, under a name on its own line. Each one is now an ordinary
  name/value row showing the value whole (`0, 5, 0`, the spelling a script
  would use, and still typeable as one), with an expander that drops its
  components underneath: `X`/`Y`/`Z` for a `Vector3`, `Position` and
  `Orientation` each over their own three for a `CFrame`. Collapsed is the
  default, and a collapsed row does not build its component fields at all,
  a `BasePart` selection is five such rows, so that is most of what the
  panel used to lay out and paint every frame. Rows are separated by a
  hairline instead of a gap, and property names, attribute names and tag
  chips all start in the same column the expander chevrons leave for them.
 

- **An image a Properties edit first names now actually arrives.** Pointing
  an `ImageLabel`/`ImageButton` at an asset the place had never shown
  re-planned the GUI with the new reference but never asked the loader for
  it, and a reference nobody asks for never lands, so the label drew the
  placeholder until the next reload. A patched GUI now asks for its images
  the way it already asks for its fonts.
- **A `Decal`/`Texture` edit is no longer quietly undone by the next asset
  that lands.** Editing one of the faces themselves, a new `Texture`, a
  different `Face` or tint, one added or deleted, patched the renderer but
  left the *decor plan* as the file was read, and the plan is what every
  later landing re-assembles the decals from. The very image the edit asked
  for was enough to put the old one back. The plan is now re-read from the
  DOM for the part a face edit touches, as it already was for a part that
  moves.

- **`NumberSequence` and `ColorSequence` have a real editor, and are
  creatable as attributes.** Both types used to render as read-only text,
  which is also why neither could be added as an attribute: the Attributes
  section routes a value through the exact per-type widget an ordinary
  property gets, so a type with no editor had no row anyone could change.
  A sequence row now *draws* its value, a gradient ramp, or the curve,
  and clicking it opens a graph in a second window of the editor's own:
  fixed-size, floating above the main window, moved by the editor's own
  title bar rather than the platform's. Keypoints drag, a click on empty
  plot inserts one on the curve it split, dragging one out through the top
  raises the value axis (there is no "Max Size" box to fill in first), a
  `NumberSequence`'s envelope band has its own handle, and a
  `ColorSequence`'s stops are markers under the ramp with the panel's
  existing colour picker behind the swatch. Roblox's own constructor rules
  are enforced (2–20 keypoints, non-descending time, first at 0 and last
  at 1) because the renderer's `eval_number`/`eval_color` walk the list
  assuming exactly that. The window keeps no copy of the value: it
  rebuilds from the DOM every frame and commits through the same textual
  path a typed row takes, so the viewport repaints on every drag step, an
  undo or a script shows up in the graph immediately, and a whole drag is
  still one undo entry.

- **The rest of the renderer's API-dump gaps.** A sweep of
  `assets/API-Dump.json`'s renderer-relevant classes against what
  `rbx_viewer` actually draws turned up four that drew nothing at all, and
  they draw now. `Fire`, `Smoke` and `Sparkles`: documented as
  preconfigured particle emitters, are read into the same emitter
  definition a `ParticleEmitter` produces, a `Fire` as the two emitters its
  docs describe; every emitter also reads `TimeScale` now and can hang off
  an `Attachment` rather than only a `BasePart`. `AdGui` shows its own
  `FallbackImage` on the face it adorns, which is what Roblox documents an
  ad surface as showing when no ad is available. An `Explosion` and a
  `DynamicMesh` are recognized as having nothing a place file can draw,
  one is a one-shot that plays when it is parented, the other carries no
  properties at all, rather than left unaccounted for.
- **The `Handles`/`*HandleAdornment`/`Selection*` family draws.**
  `SelectionBox`, `SelectionSphere`, `SurfaceSelection`, `Handles`,
  `ArcHandles` and the six handle shapes are resolved into world-space
  primitives on the CPU (`scene::adornment`) and drawn as unlit geometry
  inside the scene pass (`renderer::adornment`), depth-tested by default,
  over everything while `AlwaysOnTop`, with `ZIndex` ordering those among
  themselves. What the docs leave unpublished (a handle's proportions, the
  axis a cone points down) is marked in the code as this renderer's own
  choice rather than presented as parity. Input is not part of this: the
  docs are explicit that a handle listens only under a `PlayerGui` or the
  `CoreGui`, which is the plugin API's business.
- **A selected part is outlined by its own shape.** The Explorer's
  selection and the hover cue traced the oriented bounding box of whatever
  they covered, which is the wrong shape for a `Ball`, a wedge or a
  `MeshPart`. A part now draws through the same mask-and-composite pass a
  `Highlight` does, so it outlines as its own silhouette; a container has
  no shape of its own to trace and keeps the box around everything beneath
  it.
- **`PointLight` casts a shadow.** It was the one local light that never
  did: a point light has no axis to point a single shadow map down. It
  takes six 90-degree faces into a depth array of its own now, and the
  shader picks the face a fragment belongs to from the major axis of the
  light-to-fragment direction, the same projection-and-compare the cone
  lights already use, rather than a second set of cube-map conventions to
  get wrong. Sized so it pays its way: the faces are half a cone light's
  map across, a quality level allows a quarter as many point lights as
  cone ones, and the six passes are redrawn only when the cubes would hold
  something different rather than every frame.
- **`Glass` refracts, and a `ForceField` is a shell rather than a tint.**
  The scene pass ends when the opaque half is done and everything that
  blends over it goes in a second pass, which is what lets a pane read the
  frame behind itself and displace it along its own mapped normal. The
  copy that makes it possible is only allocated, and only taken, in a
  place that actually holds glass. A `ForceField` part keeps its tinted
  shell and gains a lattice of cells and a rim that brightens edge-on;
  Roblox publishes no pattern for the texture-less look, so the code says
  plainly that the rendition is this renderer's own, and that it does not
  animate, because a shimmer with a clock in it would make every
  `--screenshot` differ from the last.
- **The Align tool previews where things will land.** Opening its popover
  now draws a ghost box at each object's aligned placement, the docs'
  "dynamically previewing the point of alignment before confirming",
  redrawn as the toggles and the selection change and cleared when it
  closes. The overlay takes plain world matrices and knows nothing about
  Align, so the next tool that needs one adds no pass.
- **Change Class.** Right-click an Explorer row and a `Part` can become a
  `WedgePart`, a `Frame` a `TextButton`, a `Script` a `LocalScript`, the
  whole selection at once, in one undo step. The instance changes class in
  place rather than being rebuilt, so it keeps its referent, and everything
  that pointed at it, a `Weld.Part0`, a `PrimaryPart`, the selection, an
  open script tab, still does, which a plugin that destroys and recreates
  the instance cannot offer. A property the new class has no room for is
  dropped, one still at the old class's default takes the new class's own,
  and tags, attributes and anything else the API dump does not describe
  always survive; the picker says what a class would drop before you pick
  it. It is the insert picker with another purpose: related classes and
  this session's recent picks come first, and the search ranks a prefix
  over word starts over scattered letters, so `tl` finds `TextLabel`. A
  service's class stays put, and the Output panel says so.
- **The sun goes where you point.** A Sun tool on the Model page places the
  sun, or, from its Moon tile, the moon, by pointing at the scene instead
  of typing a time and a latitude. Four gestures: drag it across the Sky;
  press a surface and it shines straight onto that Face; press an object
  and drag to where its Shadow should fall; or press a surface and it moves
  to where its Glint reaches the camera. Every step writes `TimeOfDay` and
  `GeographicLatitude` and is patched rather than rebuilt, so the sky and
  the shadows follow the cursor, the Properties panel follows too, and the
  whole drag is one undo. The inverse of the sun model lives beside the
  formula the renderer lights with, so the two cannot drift; a cone of the
  sky no latitude inside ±90° reaches is held at its rim, and the readout
  says so rather than writing a latitude past the pole. A line through the
  anchor toward the light, and in Shadow a marker where the shadow lands,
  is drawn through the same overlay the Align preview uses.
- **Change Class and the Sun tool read the real shapes and defaults.** A
  value still at the old class's stock takes the new class's own stock,
  read from each class's recorded defaults rather than one table shared by
  every part: a stock `Part` becomes a 2 × 2 × 2 `TrussPart`, a stock
  `PointLight` a `SpotLight` reaching 16 studs. A default recorded in
  another type than the file keeps its key in is left alone rather than
  written wrong. The Sun tool's Face and Glint aim off the surface a part is
  drawn with, a wedge's slope, a ball's or a cylinder's curve, the triangle
  of a downloaded mesh, rather than the box around it, through a
  `pick::surface_hit` that resolves shapes the way a click does.

- **Studio's light guides.** Select a `SpotLight`, `PointLight` or
  `SurfaceLight` and the viewport draws how far it reaches, the way Studio's
  "Show Light Guides" does: three great circles of `Range` around a point
  light, a spot's cone out to its spherical cap with the axis line running
  past the rim, and a surface light's frustum from its whole face. The lines
  take the light's own `Color`, follow a Range/Angle/Face edit live without
  a reload, and, as Studio's own announcement says, appear only for a
  selected, enabled light, never for the part it hangs on. They go through
  a new editor line pass that the dragger guides share, and the toggle lives
  in the Viewport dock.

- **A dragged part lands where Studio lands it, and shows why.** A free
  mouse drag now snaps to the Move increment the way Studio's draggers do,
  along the face under the cursor, from that face's nearest corner, not from
  the world origin, and Shift suspends the snap while it is held rather
  than inverting it. The guides are read off Studio's own DraggerFramework:
  a white ruler to the two nearest edges while hovering, a yellow one with
  minor and major ticks while dragging, a yellow line across the face when
  the part lines up with one of its edges or its centre, and, on a Move
  handle, the axis line with a dot wherever the selection's leading face,
  trailing face or pivot would meet a nearby part, which the drag takes
  over the grid step when it is the nearer of the two. Each guide is a
  Viewport-dock toggle named after the Studio setting it mirrors. The
  selection outline also stops staying behind at a moved part's old
  position: its mask was rewritten on every move and never uploaded.
 

- **Properties lists what Studio lists, and a multi-selection shares it.**
  The panel used to show only what the file happened to store, so a
  hand-written Part had six rows. It now builds the class's whole sheet from
  the reflection database, fills what the file left out from each class's
  defaults (recorded beside the API dump from rbx-dom's MIT-licensed
  database, since Roblox's own dump carries none for inherited properties),
  and shows `Color`, `Size` and `Shape` rather than the `Color3uint8`,
  `size` and `shape` a file saves, while an edit still lands under the name
  the renderer and the writer read. Select several instances and it shows
  what they share: a value they agree on reads normally, one they don't
  reads blank (per component, for a vector) or as a dash on a checkbox, and
  an edit applies to all of them as one undo step.

- **The viewport's settings got out of its way.** The quality dropdown, its
  "…" menu and the quality label floated over the scene; they live in a
  Viewport dock now, a tab beside Output by default, with the live frame
  rate beside them, counted only while that dock is on screen, so closing
  it costs nothing. A panel coming back to an edge joins the dock already
  there as a tab instead of splitting it, and the View menu brings a hidden
  tab forward rather than closing it. Properties and Output lost their dead
  space: names share one left edge with their section headers, the name
  column is 20px narrower, the bottom dock fills its edge instead of
  centring in it, and Output's search and filters sit at the right end of
  its strip.

- **Fire, Smoke and freshly inserted lights draw what they should.** A
  `Fire` or `Smoke` saves its `Size`, `Heat`, `Opacity` and `RiseVelocity`
  as `size_xml`, `heat_xml` and so on, and the viewer only ever read the
  plain names, so every real file's values, and every edit to them, were
  ignored. It reads the saved names now. A light inserted from the Explorer
  stores nothing, and a `SpotLight` or `SurfaceLight` without a `Face` was
  simply skipped; every missing light property now falls back to the class
  default Roblox itself uses, which also means an unstored `Shadows` is off,
  as the Properties panel already said.

## 2026-09-20

- **A `CFrame` attribute no longer takes every attribute after it down with
  it.** The attribute blob's decoder gave up on type `0x14`, and because
  entries are packed end to end one unknown id leaves no way to find the
  next name, so a place with a `CFrame` attribute showed *none* of that
  instance's attributes past it, and re-saved the blob unread. It is
  decoded and encoded now, checked byte for byte against the two examples
  `rojo-rbx/rbx-dom`'s attribute format prints, and `CFrame` is a type the
  Attributes section can create and edit through the same twelve-number
  field a property gets. The axis-aligned rotation table it needed already
  existed twice in `rbx_binary`, once per direction with a comment saying
  they had to agree; it lives once in `rbx_dom::rotation` now and both use
  it. (@jleeclient)

- **Paste Into, and live Copy/Paste/Duplicate on the ribbon.** `Ctrl+Shift+V`
  (and Edit ⟩ Paste Into) pastes the clipboard into the *selection* rather
  than `Workspace`, and into each selected instance when there are several,
  the docs' "convenient way to paste the same clipboard items into multiple
  parents", one undo step for the lot. Plain `Ctrl+V` used to swallow the
  shifted chord; it does not now, and the whole modifier set is matched, so
  `Ctrl+Alt+V` (AltGr on some layouts) is no paste and `Ctrl+Shift+D` is no
  duplicate. The ribbon's Copy, Paste and Duplicate
  tiles were disabled placeholders; they run the same code the keys do. The
  roadmap listed skipping a non-`Archivable` descendant as still open, but
  that was already done and tested; only the bullet was stale. (@jleeclient)

- **Starter scripts can be your own.** A `script_templates` folder in the
  config directory (`Script/`, `LocalScript/`, `ModuleScript/`, one `.luau`
  file per template) adds each file to the ribbon's Script menu under its
  file name, and a `Default.luau` in a class's folder replaces the built-in
  starter every new script of that class gets. Read once at startup; a file
  that is unreadable, not UTF-8 or past 256 KiB is skipped rather than
  stopping the editor. (@jleeclient)

- **Icon packs and themes can be installed.** An icon pack is a folder of
  SVGs under `icon_packs/` in the config directory, named by class
  (`Part.svg`) or by the kit's tile (`humanoid-description.svg`); it is
  layered over the built-in kit, so a pack of three icons is a pack, and the
  Explorer's overflow menu lists whatever is installed. A theme is a
  toolkit `ThemeSet` JSON file under `themes/`, named in `appearance.json`.
  Drawings are scaled from their own size rather than assumed 16x16, and one
  that will not parse falls through to the kit. A theme reaches the
  toolkit's widgets only: the chrome this editor draws itself still reads
  compiled-in tokens. (@jleeclient)

- **A Command Bar result is not shown twice.** Every run put its outcome in
  the label above the input *and* as a permanent row in the Output dock. The
  label now shows only while the Output dock is collapsed, when it is the one
  place the result would otherwise be lost. That rests on every outcome being
  a row in the dock, which a save was not: `Ctrl+S` reported through the label
  alone, so a failed save would have gone silent under default settings. A
  save is logged as a `Save` row now, and a test pins it. (@jleeclient)

- **Escape abandons an Explorer drag.** Letting go after a mistaken pickup
  reparented whatever it was over; Escape stops the drag first, so nothing
  drops and no undo step is pushed. (@jleeclient)

- **The menu bar answers F10, and a bare Alt tap.** It was the last thing
  in the editor a keyboard could not reach at all, a WCAG 2.1.1 (Keyboard,
  Level A) failure, and the one the previous pass named as still open.
  Either key moves focus into it from wherever focus was; Left/Right walk
  File/Edit/Model/View and wrap, Enter, Space or Down opens one, and Escape
  closes the menu and then leaves the bar, putting focus back exactly where
  it came from. It is not a Tab stop, on purpose: Tab walks the editor's
  regions, and nobody wants a fifth one in the way of the ribbon. Telling
  an Alt *tap* apart from Alt-the-modifier, which this editor uses live,
  to lock a Ball's Scale handle round and to cycle the selection, is a
  small state machine: anything at all arriving while Alt is held cancels
  the tap. The toolkit's ready-made menu bar keeps its current title
  private with no way in, so the bar itself is ours now; the dropdowns are
  still the toolkit's, keyboard contract and all.

- **The Output dock has a Warnings filter.** An app-level warning, an
  asset that will not resolve, a texture that fell back to a default, was
  showing up under both *All* and *Output* and had no bucket of its own, so
  there was no way to ask what was only a warning. There is one now, beside
  All/Output/Errors, which is what Studio's own window does; each bucket
  holds exactly one kind of row, so *Output* is a run's output again. The
  emitter, beam, trail and `ImageLabel` textures were the one case that
  could still fail silently: a render pass only ever sees "no image", never
  why, and the blocking loader was dropping the reason instead of handing
  it back. It hands it back now.

- **The Properties filter box searching attributes and tags is now
  covered.** That gap was closed a day earlier without tests or a roadmap
  line to show for it; both sections narrow through a helper of their own
  now, with the cases that matter asserted.

- **`PhysicalProperties` is editable.** A part's density, friction,
  elasticity and the two weights were read-only text, the last of the three
  types the roadmap listed that way. They edit as five labelled fields now,
  under a **Custom** checkbox: unticked, the physics come from the material
  the way `Default` means them to; ticked, the five numbers are yours. The
  box switches between the enum's two forms rather than editing numbers, so
  unticking hands the physics back to the material instead of zeroing them,
  and the fields under an unticked box read Roblox's own `Plastic` defaults
  so ticking never commits a row of zeroes.

- **Dropdowns, colour swatches and the snap increments can be reached with
  Tab.** Every enum property, every `Color3` and both snap-increment fields
  were mouse-only, a WCAG 2.1.1 (Keyboard, Level A) failure, and the one
  the guidelines named as the most serious thing still open. They are Tab
  stops now, in the same reading order as everything around them. The fix
  turned out not to need the focusable wrapper it had been scoped as: each
  widget's state already exposes the focus handle its own keyboard path
  uses, so the window's Tab order just records it. The menu bar is still
  out, and wants F10/Alt rather than a Tab stop.

- **The Output log is searchable.** A box in the Output tab's title bar,
  next to the level filter, hides every row that does not mention what you
  typed, matched against both the command and the result beside it, and
  case-insensitively, because nobody searching a log for an error types it
  the way the error did. It narrows *within* the level filter rather than
  replacing it: Errors plus a query still means errors.

- **An absent `OptionalCFrame` can be given a value, and a present one
  cleared.** `Model.WorldPivotData` is the only property the DOM can hold
  that is legitimately *nothing* rather than wrong, and the Properties
  panel had no way to say so in either direction: absent, the row was
  read-only text reading `none`; present, there was nowhere to clear it.
  Both are one checkbox now, above the same `CFrame` editor the value
  already used, which draws only while there is a value to edit. Clearing
  and restoring keeps the frame rather than quietly moving it to the
  origin, the box only says whether there is one.

- **A Windows install of Roblox is now a texture fallback.** When
  `setup.rbxcdn.com` can't serve an `rbxasset://` file, offline, or a file
  its packages lack, the asset resolver reads it from the Roblox or Studio
  install already on the machine, under
  `%LOCALAPPDATA%\Roblox\Versions\`. The CDN is still asked first and
  nothing is ever written to that folder. A real install keeps the default
  skybox panels under `PlatformContent\pc\textures\` rather than `content\`,
  so both are searched; without that, a place with no `Sky` rendered a
  black background offline. What it reads is not kept in the asset cache,
  so a stale copy from an older version folder can't become the permanent
  answer once the CDN is back. The path in an `rbxasset://` reference comes
  from a place file, so one that could step outside the install folder
  (`..`, a drive letter, a backslash) or name a Windows device (`NUL`,
  `CON`) is refused rather than read. (@jleeclient)

- **`cargo clippy` is clean on Windows again.** Three pieces of X11-only
  code in `rbx_studio` were being compiled on every target: the RandR
  refresh-rate arithmetic and the check that decides whether the pointer
  lock may talk to X, both used only by code that exists on Linux, and the
  `u32::try_from` on an Xlib window id. The first two now carry the same
  `target_os = "linux"` gate as their callers, tests included. The id is a
  C `unsigned long`, so the conversion is a real range check where that is
  64 bits and a same-type one clippy rejects where it is 32; it goes
  through a helper generic over `TryInto<u32>` instead, which is one code
  path on every target. Nothing changes on Linux. The Windows CI job runs
  clippy now as well: the Linux run could not see any of this, because
  what clippy reports here depends on the target, so a lint that only
  fails on Windows had nothing to catch it until someone ran the gate by
  hand there. (@jleeclient)

- **`publish-screenshot.ps1` parses on Windows PowerShell 5.1.** It had one
  em dash in an executable string. 5.1 reads a script with no byte-order
  mark as Windows-1252, where the last byte of that dash is a curly double
  quote, so the string ended early and the parser reported four errors
  instead of publishing anything, the script's own header called it
  untested on Windows, and it was. It is ASCII there now, with a comment
  saying why. The other three `.ps1` files have non-ASCII only in
  comments, which are harmless, and parse clean. Checked with PowerShell's
  own parser over all four rather than by eye. (@jleeclient)

- **The ribbon greys Copy, Paste and Duplicate when they would do nothing.**
  All three were drawn live whatever the editor held, so with an empty
  clipboard or an empty selection they hovered, took keyboard focus and
  then returned straight out of their handler's own guard, a control that
  looks clickable and silently isn't is worse than one that says why. Each
  now greys with the reason on hover and drops out of the ribbon's arrow
  order, the same treatment the not-implemented tiles already get. The test
  is the interesting part: availability asks `clipboard::has_copyable`,
  which *is* the guard `copy_selected` and `duplicate_selected` return on,
  so the button and the command cannot drift, and a selection holding
  nothing but services reads as empty, which a plain "is anything
  selected?" would have got wrong. Group/Ungroup have the same flaw and a
  same treatment: `group::has_groupable` is `common_parent` returning
  `Some`, and `has_ungroupable` is "one `Model` with something in it among
  the selection", which is exactly what `ungroup_selected` acts on and
  ignores the rest of.

- **The Windows row in `README.md` was two claims out of date.** It said
  the project "has never been built or run on a real Windows machine" long
  after CI started running clippy, a build and the full test suite on
  `windows-latest` for every change, and it pointed at a roadmap section
  ("Compatibilité Windows native") that does not exist. It now separates
  what CI covers, it compiles and the tests pass, from what nothing
  covers: the editor has still never been *launched* there, because CI is
  headless. `publish-screenshot.ps1`'s header claimed it was untested on
  Windows after being run end to end on Windows 11; that line is what let
  its parse bug sit, so it now says what was actually run.

- **The roadmap says Windows is built and tested, because it is.** "A
  first real build on Windows, and CI coverage for it" had been sitting
  unchecked since the `windows-latest` job landed, and the Tooling/CI
  bullet still claimed Windows had no job at all. The first is checked off
  and says what the job does and does not cover; the second is now about
  macOS, which is the only platform the claim was still true of. Neither
  is marked in-progress, a bullet that is half true is two bullets.
  @chteau

- **No more in-progress bullets in the roadmap.** Nine were marked
  `[x] 🚧`: each one both a claim that something shipped and a note that
  it hadn't, so the planned list was never the whole of what was left and
  every checked box had to be read to the end to learn which half it was.
  Each is now two: an `[x]` for what actually landed and a `[ ] 📋` for
  what is still open, named so it reads as a real item rather than a
  footnote on a finished one. Nothing changed about what is done; the
  shape of the claim did. Along the way the Explorer-drag bullet stopped saying
  Escape-to-cancel "has not been exercised in the running window", which
  #68's own screenshots had already disproved.

## 2026-09-19

- **A collapsed property category reads as a tile.** The category headers
  in the Properties panel carry their own fill now, one step above the
  dock and rounded like everything else that has a surface, and the gap
  between two of them shrank from the panel's largest to its smallest.
  That is not a loosening of the proximity ladder: the ladder's big gap
  now sits under a category's *last row*, where there is a group to close,
  and a run of collapsed headers is spaced like the stack of tiles it
  looks like.

- **Numeric property fields are draggable.** Pull a field's *label*
  sideways to scrub its value, the gesture Studio, Blender, Unity and
  Figma all bind the same way, and on the label rather than the field so a
  plain click still means "put the caret here and type". Shift coarsens by
  ten, Alt refines by ten.
  How far a pixel moves the value is a property of the **field**, not of the
  row, which is the part worth knowing: a `UDim` is a decimal scale beside
  an *integer* offset, so dragging the offset steps through whole units
  while the scale moves in hundredths. Every composite type now carries a
  per-field kind rather than just a label.
  That audit found a real bug: `Vector3int16` was cast with `as i16`, which
  truncates toward zero, so a dragged `3.7` would have landed on `3`, and
  wraps silently outside the range, turning `40000` into `-25536`. It now
  rounds and saturates, with a test for both.
  The drag writes through the field's own input rather than straight to the
  DOM, so it takes exactly the path typing does, including that rounding.
  A `Font`'s family name is a field like any other to look at and cannot be
  dragged at all.
- **A `CFrame` is editable as a Position and an Orientation**, the way
  Roblox's own panel splits it, instead of showing its position and hiding
  its rotation matrix behind nothing at all. The matrix is converted to and
  from three degrees in Roblox's `Y`-`X`-`Z` order.
  The lossy direction needed a rule, because nine numbers do not fit in
  three: the panel's fields always submit all six, so an edit compares the
  angles against what the row was *showing* and leaves the stored matrix
  **byte-identical** unless they actually changed. Without that, nudging a
  part's X position would quietly rewrite its rotation through degrees and
  back, a trip that at gimbal lock can land on a different orientation
  entirely.
  Six other types stopped being read-only text along the way: `Ray` and
  `Vector3int16` as numeric fields, `Faces` and `Axes` as named checkboxes
  (a bit set is six yes/no answers, not one value with sixty-four
  spellings), `NumberRange` and `UDim` as labelled pairs instead of one
  comma-separated string. A composite value now drops to its own line under
  the property's name, because six numbers never fitted in a 140px column.
  `docs/design/property-editors.md` lists the ten types still without an editor
  and says why each was left.
- **Darkened the palette and gave dropdowns a surface of their own.** Every
  surface came down a step, and the whole ramp is now **neutral** grey
  rather than the cool grey it started as: a blue cast on a tool whose
  entire job is showing somebody else's colours puts a thumb on the scale
  for every material and texture judged against it,
  and a select now sits one level above the text fields around it, because
  the two do different things and were previously told apart only by
  noticing the chevron. The step between surfaces is asserted as a
  *luminance difference* rather than a contrast ratio: this near black a
  ratio is dominated by WCAG's own `+0.05` term and scores two surfaces 20
  grey levels apart about the same as two 4 apart.
  A select also sat 2.5-4.5px high in its field box, depending on its
  padding, the toolkit top-aligns a select's row inside whatever height it
  is given. Measured against a plain text field in the same panel and
  compensated, so the two now differ by the same half pixel.
- Property category headers are bold and the brightest step in the ramp, so
  a heading no longer reads as one more property. Buttons are this project's
  own now rather than the toolkit's: a filled surface and the one radius,
  because an outlined pill beside a row of borderless filled fields looked
  imported from somewhere else. The Command Bar sits on the docks' surface
  instead of the window's black ground, which is what makes the field inside
  it read as the same input every property row uses.
- **Rebuilt the Tab order on this window's own registry, after GPUI's
  turned out to be unusable here.** Two limitations, both found by driving
  the real window rather than by reading the code: focus cannot escape a
  group of stops that share a `tab_index`, and every toolkit control that
  never asked for one sits at 0, so focus that wandered into that bucket
  stayed there, 49 presses in both directions. `tab_group` is no better: it
  silently drops its children's stops entirely. And the obvious workaround,
  call `focus_next` in a loop and check where it landed, cannot work
  either, because GPUI defers a focus change to the end of the frame, so
  the check reads the previous value every time.
  Tab and Shift+Tab are now a key binding in this window's own context
  (the toolkit binds them as an *action*, which resolves before any key
  listener, so a capture-phase handler never saw them at all), and they walk
  an ordered list this shell builds each render. The cycle is closed,
  reversible and has no traps. The Explorer's tree finally has a keyboard
  door: it had a complete, carefully-reasoned APG contract that no Tab press
  could reach, and focusing it now also places the cursor on its first node.
  The Properties panel became one stop with Up/Down inside it, instead of
  the 32 presses it used to take to get from there back to the ribbon.
- **Gave the editor some colour and made the docks visible.** Every dock had
  been painted the frame's black on a black ground, so three docks and the
  window behind them read as one undifferentiated field. There is now a
  surface per layer, ground, dock, panel, button, each a measured step
  above the one below, with a cool cast, and the step is asserted in tests.
  The open document's tab gained an accent rule: the frame conveys "this one
  is open" with a wash measuring 1.036:1, which is five grey levels out of
  255 and invisible.
- **Replaced the viewport's orientation indicator** with the design's own:
  a translucent sphere with the three world axes' orbital rings passing
  through it and a pale cube at the centre. Each ring is split at the
  horizon and its far half dimmed, which is what makes it read as passing
  *through* the sphere rather than lying on it. Still a flat projection, not
  a 3D pass.
- Checkboxes came down from the frame's 26px to 15 across two rounds of
  review, while their *click target* stayed at 26, WCAG 2.5.8 is explicit
  that the icon may be smaller than the target. Property labels went back to
  left-aligned; right alignment binds a label to its field more tightly but
  leaves a ragged edge that makes a long list harder to scan. The command
  bar, the viewport's quality dropdown and the Output buttons now use the
  editor's own field and control sizes instead of the toolkit's steps. The
  black slots between docks are gone, and so are the discs behind the
  Explorer's chevrons.
- **Fixed what the accessibility review found.** Composite property values
  (a `CFrame`'s numbers) rendered as empty 16px cells and now wrap. A
  read-only property's value was drawn at 1.7:1 and is now a readable step.
  Target sizes are asserted at every UI scale rather than only at 1.0x,
  where none of them could fail. The ribbon scrolls instead of losing
  buttons at 2x, and a dock can no longer take more than 28% of the window.
  The focus ring is inset on controls that sit flush against a container
  edge, where an outset one was clipped to two sides of four, about half
  the area WCAG 2.4.13 asks for. Double-clicking the title bar works from
  the first try: the window move now starts on a drag, not on the first
  press of the double click.

- **Made the editor keyboard-operable, and grounded the design in WCAG
  2.1/2.2 rather than in taste.** Tab now moves between regions and arrows
  move within one, the ribbon, each tab strip and the Explorer are one Tab
  stop each, per WAI-ARIA's Toolbar, Tabs and Tree View patterns. The
  Explorer implements the tree contract in full: Right expands then
  descends, Left collapses then climbs to the parent, Home/End, type-ahead,
  and no wrapping at the ends. Escape closes any open menu.
  Three real keyboard traps were found by driving the window rather than
  reading the code, and all three are fixed: Tab was swallowed by the
  Command Bar's input, so focus could never leave it; Tab was swallowed
  again by the title-bar buttons, because GPUI does not advance between two
  stops sharing a `tab_index`; and a roving group's indices were silently
  ignored, because `InteractiveElement::tab_index` does nothing once
  `track_focus` is in play. Every tab stop now takes a unique index from one
  counter, handed out in paint order.
  Focus rings only appear for keyboard focus (GPUI's `focus_visible`), which
  removes the hard blue rectangle a mouse click used to leave on every
  button it touched, and they are now a 2px outset ring clearing 3:1 against
  every surface, WCAG 2.4.13's measurable floor. Selected and focused are
  no longer drawn the same way: selection is a wash, focus is an outline.
- **Added a UI scale** (Ctrl+= / Ctrl+− / Ctrl+0, 0.5×–2.0×, persisted),
  modelled on Blender's Resolution Scale: one multiplier over every font
  size *and* the boxes they sit in, since text that grows while its row
  doesn't is not a larger UI but a clipped one. This is how a native app
  meets WCAG 1.4.4's 200% resize, and every size token is now a function
  rather than a constant so nothing can escape it.
  Body text went from the design frame's 9px to 14px. That is the one place
  the frame is deliberately overruled, its hierarchy is kept, only the base
  size moved.
- **Sized the controls to the `InputsStyle` Figma frame**, which supersedes
  guesswork: 31px fields, 3px radius, no border, 8px padding, and a 26px
  checkbox. The checkbox was 10px, which is under a fifth of WCAG 2.5.8's
  24×24 target area; panel icon buttons were 20px. Both now clear the floor,
  and the floor is asserted in tests rather than eyeballed. The frame draws
  an unticked checkbox with no border at all, 1.11:1 against a black dock,
  so that one gets an outline this project chose.
- **Gave each transform tool its own pastel** while it is the active one,
  with a 1.5px border in the same colour so the state survives grayscale and
  every kind of colour blindness (WCAG 1.4.1: colour is never the only cue).
  Ribbon icons lift on hover, and the OS "reduce motion" preference is read
  at startup and honoured, GPUI owns the flag but never learns the
  platform's setting on its own.
- **Loosened the Properties panel**, whose rows were touching. The four gaps
  are now a ratio rather than four numbers, label-to-input < row-to-row <
  header-to-first-row < between-categories, so the panel reads as groups
  (Gestalt proximity) instead of one block. Labels are right-aligned, which
  is the tightest label-to-field binding for a dense numeric inspector.
- **Double-clicking the title bar maximizes or restores**, through the
  platform's own call rather than by recomputing bounds. Both gestures hang
  off the same press, which is the debounce: the second press of a double
  click never starts a compositor window-move. Noted: that call toggles on
  X11, Wayland and macOS but only maximizes on Windows.
- Drag-to-rearrange docks is **not** implemented: it needs a layout tree in
  place of three hardcoded slots, and the architecture note is in
  `docs/design/dock-rearrangement.md` rather than a half-built version in the
  shell.

- **Fixed the Part insert menu always inserting a block.** Block, Sphere
  and Cylinder all inserted a bare `Part` and never wrote its `shape`
  property, so the renderer resolved all three to `ShapeKind::Box`; Wedge
  and Corner Wedge passed their own classes but got none of a new part's
  size, colour or material defaults, since those were gated on the
  literal class `"Part"`. `shape` (`Enum.PartType`) now travels alongside
  the class for the three that share it, and the defaults gate widened to
  any `BasePart` subclass. One test per menu item asserts both the
  inserted instance's class and its resolved `ShapeKind`.
- **`rbxview`'s title bar now shows fps/frame time**, alongside the flight
  speed it already showed, closing the one leftover on the FPS/frame-time
  readout item. Shares the same one-line format `rbxstudio`'s corner label
  uses (`rbx_viewer::fps_readout`) rather than a second copy of it.
  @chteau
- **Copy, Paste and Duplicate work now** (`Ctrl+C`/`V`/`D`, and the Edit
  menu's items, Cut stays a placeholder). The clipboard is this window's
  own, not the system one, and a copy is a genuine deep clone: descendants
  come along, an internal reference is remapped to the copy exactly as
  `Instance:Clone()` documents, and mutating the copy can't reach the
  original. Paste always targets `Workspace`, matching creator-docs;
  Duplicate stays in the original's own parent. Services refuse to be
  copied, pasted or duplicated, the same way Group/Ungroup already refuse
  them. A non-`Archivable` descendant (and its own subtree) is excluded
  from what gets copied, and the copy is always `Archivable` regardless of
  the original, matching `Instance.Archivable`'s own documented rule.
  @chteau
- **The selection box can be hidden behind the parts in front of it.** A
  selected object's outline has always been drawn with the depth test off,
  so it shows through whatever stands between it and the camera, Studio's
  own behaviour, and the reason a `Model` selected behind a wall is visible
  at all. That stays the default; a new item in the Viewport panel's
  overflow menu, next to Orthographic and Stats, asks for the other
  behaviour instead, and the choice survives a relaunch. Two pipelines that
  differ in one depth-compare, picked between at draw time, rather than one
  rebuilt whenever the menu item is clicked, there is no device in hand at
  that point. The choice rides in `rbx_viewer`'s `View` alongside the
  projection mode and the selection itself, so a scene rebuild cannot
  quietly drop it.
  The `Model` aggregate bounding box this branch set out to add turned out
  to already exist, it shipped with the Model/Folder/Tool outline work,
  so what landed for it here is the coverage it was missing: a `Model`
  nested inside a `Model` is one box and one drag over every part at every
  depth, `Alt`-click still reaches a single part inside a model with its
  own oriented box rather than the model's aggregate, and the Align tool's
  **Selection Bounds** agrees with that box on the world axes. Three doc
  comments left describing the older behaviour, one still calling a
  `Model`'s aggregate bounds a TODO, now describe the code as it stands,
  and the box records its one documented divergence from Studio, whose own
  `Model:GetBoundingBox` orients the box by the model's pivot.
- **Attributes and Tags editor.** The Properties panel grows a section
  below the reflected categories for custom `Instance` attributes and
  `CollectionService` tags, neither had any editor before. Attributes
  are listed, added (name plus a type picker), renamed, removed, and
  their values edited through the exact same per-type widgets an ordinary
  property gets, never a parallel set; tags are chips you add and remove,
  matching `AddTag`'s own idempotent-add behaviour. Name validation
  follows `Instance:SetAttribute`'s documented rules. Both sections search
  through the panel's own filter box, the same way an ordinary property
  row does. `CFrame` is not offered as a creatable attribute type (no
  verified wire format for it in `rbx_dom::attributes`), and
  `NumberSequence`/`ColorSequence` aren't either, matching this project's
  separate policy of giving each of those eight `Variant` types its own
  PR.
- **The graphics-quality dropdown is reachable from the keyboard.** It was
  one of the controls behind this project's most serious open
  accessibility gap: `SelectState`'s own `focus_handle`: the exact one
  `Select::focus` already uses, is now recorded directly in the window's
  own Tab order (`shell::roving::TabOrder`), no wrapper element and no
  forwarding subscription needed, since focus lands on the real thing
  already. `Color3`/enum property rows, the snap increments, `ColorPicker`
  and the menu bar remain mouse-only; each needs its own follow-up, laid
  out in the roadmap bullet this partly closes.
- **Holding `Alt` while dragging a Ball's Scale handle keeps it round.**
  Dragging any Scale handle used to grow only the one axis grabbed, same as
  any other part, fine for a block, but it turns a sphere oval. `Alt` now
  locks the drag to grow all three axes together (`Size + (d,d,d)`),
  modeled on Building Tools by F3X's own `Resize.lua` rather than native
  Studio, which gives Scale no shape-specific behavior at all. `Alt` was
  picked over F3X's own `Shift` because `Shift` already means "invert the
  current snap state" here on every tool; `Alt` is provably free at the
  moment a handle is grabbed. `Cylinder`'s and Wedge/CornerWedge's own
  cases are still open.
- **`Alt`-dragging a Cylinder's round handle keeps its end circular.** The
  same lock the Ball got now covers `Cylinder`: grab either of the two axes
  forming its round end and both grow together; grab its length axis
  instead and nothing extra happens, since nothing else is meant to grow
  alongside a cylinder's length. Which axis is which wasn't guessed at,
  `rbx_viewer::scene::shape::part_type` already fixes `Enum.PartType.
  Cylinder` to draw with its length on local X, round in Y/Z, matching
  Roblox's real engine geometry, and the lock reuses that existing fact
  rather than determining it a second time. Wedge/CornerWedge's own case
  is still open.

- **`rbxstudio` has a real command line.** Driving the editor from a script
  or a CI job used to mean exporting `RBX_STUDIO_SELECT`/`RBX_STUDIO_RUN`
  and hoping: variables no `--help` mentions, that a wrapper has to set on
  a child process, and that say nothing back when a name in them matches
  nothing. Those two capabilities are now arguments, `--select`, `--run`,
  alongside `--verbose` and a `--help` that prints the lot.
  Three things are genuinely new rather than renamed. `--select` takes an
  Explorer path (`Workspace.Model.Part`) as well as a bare name, so a
  scripted launch can name the part it means instead of the first one that
  happens to share a name; the path is tried first and falls back to the
  name search, which is what keeps an instance whose own name contains a
  dot reachable. `--run` takes a `.luau` *file* rather than inline source,
  read before the window and the GPU exist so a path typo is an exit code
  instead of a line in the Output dock on the first frame. And a `--select`
  target that matches nothing is now reported on stderr, verbose or not,
  since a script driving the editor cannot see a silent no-op for itself.
  Both variables keep working unchanged, they are still how the rest of
  the screenshot aids are spelled, and a flag simply wins over its
  variable when both are set.

## 2026-09-18

- **Rebuilt the editor's chrome against the project's own Figma design.**
  Every surface, radius, dimension and type size in `tokens.rs` is now
  measured off the `RbxNative - Studio App` frame rather than interpreted
  from a reference screenshot: a near-black palette with soft white-alpha
  state washes instead of borders, one 3px radius, and exactly one
  saturated colour in the whole UI, the checkbox blue, which keyboard
  focus and row selection borrow and nothing else may. The toolkit's theme
  file mirrors that palette, and a test now fails the moment the two
  disagree.
  The editor draws its own title bar (client-side window decorations: logo,
  centred title, minimize/maximize/close, drag-to-move and double-click to
  maximize), over a 24px menu strip, fixed-width document tabs, seven
  ribbon category pages, and a three-column workspace whose docks are a tab
  strip over an inset body. Ribbon commands are 42px tiles and 78px stacks;
  the snap increments became a live readout that opens its own editor,
  since an increment is checked far more often than it is changed.
  Chrome icons are Lucide, the set the design itself is drawn with, so
  this project's hand-made outline kit went away; the multi-colour
  class-icon kit stays in the Explorer, where the colour is the identity.
  Contrast stays asserted rather than eyeballed: every meaningful text
  token clears WCAG AA on every surface it can land on, and the disabled
  step is asserted from both sides so it can't drift into invisibility.
  The frame's 9px body text ships as drawn and is flagged in
  `UX_GUIDELINES.md` §10 as the one open question rather than silently
  corrected.
- **Rebuilt the editor's UI on a real design-token system.** Every colour,
  radius, spacing step, elevation, easing curve and text style now comes
  from one module (`tokens.rs`), with the palette mirrored into the
  toolkit's own theme file so stock widgets follow it too. The discipline
  (fixed radius scale, base-4 spacing, "shadow-as-border" layered
  elevation) is borrowed from Vercel's Geist; the dark, rounder, softer
  look deliberately isn't. Contrast is now a test rather than a judgement
  call, primary text clears 11.5:1 on every surface, secondary 5.0:1, and
  the accent-on-accent active-tab case 4.6:1.
  The shell was rebuilt around it: document tabs directly under the menu
  bar, the ribbon's category tabs under those, the ribbon under those, and
  a three-column workspace (Properties, document over Output, Explorer)
  with real resize handles, a collapsible Output dock, per-panel corner
  radii and directional elevation. Explorer rows grew hierarchy guides.
  Every piece of chrome is drawn from this project's own 24px outline icon
  kit, which is what lets an icon tint itself per state; the multi-colour
  class-icon kit stays in the Explorer, where the colour is the identity.
  Replacing the toolkit's `DockArea` with that fixed shell is what made the
  layout expressible, it also means panels can no longer be dragged to
  rearrange, and the saved dock layout is gone; `UX_GUIDELINES.md` §10
  records that along with every other deviation.
- **Throttle the viewport's render loop while the editor window is
  unfocused.** The render thread paced itself to the display's full refresh
  rate no matter whether anyone was looking, burning GPU/CPU (and battery,
  and fan noise) the moment the editor sat behind another window. Losing OS
  focus now caps it to a user-chosen preset, 25 or 30 fps, a toggle next to
  the viewport's quality dropdown, persisted like the rest of Settings, and
  the first focus or input event restores the full rate immediately, ahead
  of whatever window-activation event may still be in flight, so coming back
  never feels sluggish.
- **Dock panel chrome lost on a restored layout.** `register_panels`'s
  builder, the path every panel is rebuilt through once a saved dock
  layout exists, i.e. every launch after the first, wrapped the rebuilt
  panel in a bare `Arc::new(panel)` instead of `panel_handle(panel)`. Both
  compile (`Entity<P>` already satisfies the trait object the registry
  asks for), but only the latter is downcastable back to `PanelHandle`,
  which is what the tab bar needs to recover a panel's dropdown menu and
  zoom control. That silently dropped the Viewport panel's "Orthographic"
  toggle and disabled every panel's "Zoom In" the moment a saved layout was
  restored. Fixed to use the same `panel_handle` helper `build()`'s
  first-launch path already used correctly, with a regression test that
  drives a saved-layout round trip and asserts on the `PanelHandle::of`
  recovery directly.
- **A frame rate readout in the viewport corner label.** Real Studio's own
  performance surface is a toggle (`Window > Performance > Stats`), not an
  always-on display, so `rbxstudio`'s Viewport panel overflow menu gets a
  "Stats" checkbox next to the existing Orthographic one; switching it on
  adds the render thread's last-measured fps and frame time to the corner
  label already showing quality level and flight speed. No new timing
  mechanism, it reads the same per-second numbers `workspace_view::stats`
  already computed to drive automatic quality scaling, just exposed to the
  UI thread instead of only ever printed to stderr.
- **Output dock: a Show Timestamp toggle and per-kind row color/icon**
  (`feat/output-timestamp-kind-styling`). Ships the not-sandbox-dependent
  half of the Output window roadmap bullet: a **Show Timestamp** toggle in
  the Output panel's overflow menu (next to Explorer's and Viewport's own
  toggles) prints each row's `HH:MM:SS.SSS` timestamp, captured at push
  time regardless of whether it's shown (`OutputEntry::timestamp`). Rows
  no longer share one plain `✕`/`✓` marker, `print`/a successful run now
  reads in the default text color with a check icon, `warn` in orange with
  an alert icon, `error` in red with an X icon (`OutputEntry::kind`,
  `RowKind`, `shell/output.rs`). Left open: the duplicate-display gap
  between `command_bar::Feedback`'s own label and the Output dock row,
  `TestService.Message`'s blue/info kind (needs the sandbox), and the rest
  of that roadmap bullet's sandbox-dependent half.
- **The Properties panel's `Rect` rows are editable.** `SliceCenter` and
  other `Rect`-typed properties used to fall back to read-only text; they
  now edit as four labeled fields (`Min X`/`Min Y`/`Max X`/`Max Y`), the
  same pattern `Vector2`/`UDim2` already used.
- **Colour-coded Explorer folders.** A `Folder` can now carry a colour tag,
  set through a synthetic "Explorer Colour" row the Properties panel shows
  only for a `Folder` (the same `Name`-row trick and colour-picker widget
  the panel already had, no new UI). The tag recolors the folder's own
  Explorer icon, and its row's hover/selected background and selection
  outline read as the tag colour (faded) instead of the theme's default
  blue. The tag lives in its own local, per-place store
  (`folder_colors.json`) rather than the saved place file, there's no real
  Roblox `Folder` property for it, so a real Studio session opening the
  same place never sees an invented one. Keyed by the folder's Explorer
  path rather than a `Ref` (which regenerates on load), so a rename or move
  currently orphans the tag; a load-time prune at least keeps those
  orphaned entries from piling up forever.
- **Group/ungroup operations.** `Ctrl+G` (or Model ⟩ Group) wraps the
  current selection in one new `Model`, parented where the selection itself
  was, refused cleanly, rather than guessing, when the selection spans more
  than one parent. `Ctrl+Shift+G` (or Model ⟩ Ungroup) unwraps a selected
  `Model` back into its own parent and removes it; a non-`Model` or an empty
  one is a no-op. Both are one undo step regardless of how many instances
  move.
- **New-script templates, and a way to insert a script at all.** The Model
  menu had no way to insert a `Script`/`LocalScript`/`ModuleScript`:
  `Insert Object…` was a disabled placeholder, so `Insert Script`,
  `Insert LocalScript`, `Insert ModuleScript` and
  `Insert ModuleScript (Class)` are now real menu items. Each seeds the new
  instance's `Source` with a starter template instead of an empty string: a
  plain `print("Hello, world!")` for `Script`/`LocalScript`, a `ModuleScript`
  returning a table, and the `(Class)` variant a `.new()` constructor over a
  metatable. The template set is hardcoded for now, not the user-extensible
  set `ROADMAP.md`'s own wording asked for
- **Dark/light Explorer icons, a persisted setting.** The class icon kit's
  `light` variant was shipped but nothing read it; both `dark` and `light`
  are now embedded, and a "Light Icons" checkbox in the Explorer panel's
  overflow menu (next to "Show all services") swaps between them at
  runtime, no rebuild needed, dark by default. Persisted in
  `settings.json` alongside quality and service visibility, so a relaunch
  keeps whichever you picked.
- **A top-right orientation indicator for the viewport.** Reads as an actual
  cube: up to three visible faces render as flat coloured parallelograms
  tiling around their shared corner (or one square face-on), each labeled
  `Right`/`Left`/`Top`/`Bottom`/`Front`/`Back` and coloured per axis like the
  transform gizmo already uses. Projected from `Pose::basis` as a flat 2D
  isometric-cube trick, the same one Blender's own gizmo uses, rather than
  a literal 3D render, so it tracks the free camera's current orientation
  live with no extra render pass. Toggleable from the Viewport panel's
  overflow menu, on by default and persisted like `Orthographic`. An
  original rbx-native addition (Blender/SketchUp/3ds Max convention), not a
  Studio-parity claim, nothing in Roblox's own viewport documentation
  describes Studio having one.
- **A live stud-count readout during a Move or Scale drag.** A small label
  now follows the cursor while a transform-gizmo drag is held, reading the
  straight-line distance moved so far for a Move, or the dragged axis's
  growth (or shrink) in studs for a Scale, an rbx-native addition, not a
  Studio-parity claim. Reuses `gizmo.rs`'s own already-known drag delta
  rather than recomputing it.
- **Align tool.** Studio's real Model-tab Align tool (checked against
  `studio/align-tool.md`, not the Move/Scale/Rotate gizmos): moves the
  selected objects' own Min/Center/Max bound on each toggled X/Y/Z axis to
  match a reference value, in World or Local space, relative to either the
  whole selection's collective bounding box or a fixed Active Object (the
  last-selected instance, outlined by staying put while everything else
  moves to meet it). A selected `Model` moves as one rigid body, matching
  the docs' "keeping the model intact." Lives in a small popover on the
  transform toolbar (Move/Scale/Rotate's own strip) rather than a new
  dialog. Not shipped: the docs' own "dynamically previewing the point of
  alignment before confirming", this Align commits immediately, with no
  live preview.
- **Properties panel hides properties Studio itself never shows.**
  `rbx_reflection`'s `PropertyDescriptor` now carries the API dump's
  per-property `Tags` and `Serialization` (`CanLoad`/`CanSave`); the
  Properties panel filters out anything tagged `Hidden` entirely (e.g.
  `BasePart.Position`/`Orientation`, exposed only through the not-yet-built
  Position/Orientation UI, `CFrame`'s own row is still the editable
  stand-in) and renders a non-`Hidden` property Studio can't save back or
  tags `ReadOnly` (e.g. `BasePart.Size`) with no edit widget instead of
  hiding it.

## 2026-09-17

- **A batch of viewport editor fixes (`fix/overall-bug-fixes`).** Undo/redo
  and other shortcuts now work with the 3D view focused rather than steering
  the camera (`z` is the forward key, so Ctrl+Z used to fly forward on
  AZERTY), and a Move drag reaches the undo stack again, it opened its
  history entry on the gesture's first *sample*, which a 1-stud grid rounds
  to nothing, so the whole drag landed outside undo. AZERTY's unshifted
  digit row reaches the tool shortcuts too. A Move-tool click on a part in
  front of the selection now selects it instead of dragging the selection
  behind it. The Move/Scale stud increment snaps Scale as well as Move, and
  the Rotate increment is live (Alt+R jumps to it). Scale and Rotate act on
  a whole multi-selection, centred on its bounds, not just the anchor part.
  The hover outline previews what a click would select, the whole model
  plain, one part with Alt held, and both the selection and hover outlines
  are now thick screen-space lines instead of a one-pixel hairline. Dragging
  a Model with many children no longer freezes the viewport: consecutive
  change batches fold to one per frame, an attachment move re-plans only the
  effect kinds the scene actually has, and a Model drag no longer re-walks
  the whole workspace for the free-drag neighbour boxes each frame. The
  sun's specular highlight on plastic is a touch stronger.
- **Follow-up viewport fixes on the same branch.** A `MeshPart` or
  `UnionOperation` now shows its selection outline and transform gizmo, both
  read the renderer's placement map, which dropped a mesh part's box the
  moment its mesh became resident (a patch removed it, and a full rebuild
  reseeded from the filtered `placements`); both keep the mesh part's own
  bounding box now. Plain-hovering a model outlines the model as one box
  rather than every child, and the selection box is no longer occluded by
  geometry (it reads as a control, drawn on top). Beams no longer twist into
  a bend on a low-segment curve, the ribbon takes its width from the
  polyline, not the analytic tangent, and are affected by `LightInfluence`,
  dimming with the scene at night. Alt-hover now previews the part Alt-click
  cycling would select next rather than always the nearest hit, so a child
  reached by cycling, the case when the camera sits inside a parent part,
  is previewed before it is picked. A part the camera sits inside no longer
  swallows every click and hover, it is ordered by where the ray leaves it,
  so an Alt-hover or Alt-click reaches a child in front of it directly,
  without selecting the enclosing part first. The sun's specular highlight is
  now scaled by EnvironmentSpecularScale, the dial the environment reflection
  already used: a place that sets it to 0 renders matte with full, vivid
  colours as Studio does, instead of a broad white highlight washing the
  greens toward grey, while a place at 1 keeps the full highlight.
- **GUI: full `GuiObject` compatibility (`feat/gui-full-guiobject-compatibility`).**
  The viewer's `ScreenGui`/`BillboardGui`/`SurfaceGui` trees now render the
  rest of what a real place puts in them. `TextLabel`/`TextButton`/`TextBox`
  draw their text, shaped with `cosmic-text` (already in the tree under
  GPUI) in Roblox's own font families, fetched from the Studio content
  package at runtime like textures are and falling back to a system font
  until they land; `TextScaled`, wrapping, both alignments, rich text,
  strokes, truncation and a `TextBox`'s placeholder included. `ImageButton`
  and every image `ScaleType`, sub-rects and pixelated resampling.
  `UICorner`, `UIStroke` and `UIGradient` through an SDF rounded box and a
  gradient ramp in the GUI shader, so corners clip and gradients tint the
  background, image and text alike. `UIPadding`, `UIScale`, the aspect,
  size and text-size constraints, `AutomaticSize`, `SizeConstraint`, the
  `BorderMode`s, `ScreenInsets` and `ZIndexBehavior.Global`; nested
  `Rotation` composes the way `AbsoluteRotation` says. The layout family:
  `UIListLayout` flex and wrapping, `UIFlexItem`, `UIGridLayout`,
  `UITableLayout`. A `StyleSheet`/`StyleRule`/`StyleLink` engine, a real
  selector parser and cascade, derives and tokens, the rule properties
  decoded from the `PropertiesSerialize` attribute blob, and a Style
  Editor panel in `rbxstudio` that edits sheets, rules and their properties
  with the viewport following live. Every behaviour was checked against
  `Roblox/creator-docs`; where a page is silent the code says so.
- **GUI parity fixes on the same branch.** Text now measures like Studio's:
  `TextSize` is the line box, the glyph em a fixed 1/1.2 of it (measured
  against Studio captures of three families), and a family lacking the
  requested weight shapes in its closest face instead of a system font,
  which is why FindTheCode lost Fredoka One. Translucent frames read as
  dark as Studio's: the overlay composites in encoded space through a
  non-sRGB view of the target. A `Folder` inside a `ScreenGui` no longer
  swallows its subtree, and is the layout scope the docs describe.
  `ScrollingFrame`, `CanvasGroup`, `ViewportFrame` and `UIPageLayout` draw
  as themselves, and every property of `StarterGui`'s 45 GUI classes is
  either implemented or documented as having no still-frame effect. Against a
  Studio capture of a third place: a `ScrollingFrame`'s scale-sized children
  resolve against a canvas no smaller than the window (so rows inside an
  automatic canvas no longer collapse), a wrapping list's gap between lines is
  `Padding`'s share of the cross axis, and every enabled `UIStroke` on an
  object draws, lowest `ZIndex` first. `StarterGui.ShowDevelopmentGui` is
  honoured (with a `rbxview --show-development-gui` override), text weights
  and styles a family lacks are synthesised (a fake-bold dilation and a
  slant) rather than silently drawn Regular, editing `Font` writes the
  matching `FontFace` and back, `FontFace` is editable in the Properties
  panel, an `ImageLabel` whose image never lands draws Studio's own
  placeholder, `SpawnLocation`'s decal loads from the catalogue, and an
  asset fetch refused with 429 or a gateway error is retried with backoff
  (the keyed asset route allows 1000 requests a minute per key owner) and
  re-queued by the editor's loader instead of leaving the label blank. The
  mouse wheel over a `ScrollingFrame` in the viewport scrolls it, as Studio's
  edit view does, without entering the undo stack; the wheel anywhere else
  still moves the camera.

## 2026-09-16

- **Undo/redo of a Scale drag no longer reloads the scene.** The fast path
  below classified an undo step as "exactly one property write on one
  instance", and a Scale drag never is one: Studio's Scale tool holds the
  face opposite the grabbed one still, so every step writes `size` *and*
  `CFrame` on the part together (see `shell::drag`). Every Scale-then-undo,
  of a single part, too, therefore fell back to a full `reload_viewport`,
  which on a large place made undo look broken. `shell::command`'s
  classifier now answers "one instance, and every property written on it"
  instead of "one write", and the new `Shell::reflect_changes` patches each
  of those properties in place, the same per-property loop the live drag
  already ran each frame, for undo/redo and a Command Bar script alike. A
  multi-part drag, an instance create/delete, or a script touching a second
  instance still reloads, deliberately. `RBX_STUDIO_RESIZE=<dx>,<dy>,<dz>`
  joins `RBX_STUDIO_DRAG` as the debug aid that stands in for a Scale drag,
  so a `RBX_STUDIO_UNDO=1` run can prove it.

- **A union drawn as its recovered pieces is patched piece by piece, not
  rebuilt for.** A legacy `UnionOperation`/`NegateOperation` whose boolean
  cannot be computed draws as the additive parts recovered from its
  operation tree, and every one of those pieces used to answer to the
  union's own referent, so the renderer's per-instance maps could hold
  only one of them, `Scene::resync_part` refused the lot, and moving,
  recolouring, hiding or deleting one union rebuilt the whole scene
  (`Rebuild::Union`). Each piece now carries an identity of its own,
  `scene::PartId`: the union's referent plus the piece's position in the
  tree's additive order. That order is a function of the asset's bytes
  alone, never of where the union stands or what colour it is, so no
  edit can renumber a piece, and the record an edit rewrites is always the
  record that leaf already had. The renderer's instance rosters, batch
  index, blended list and shadow casters are keyed by that id instead of
  by a referent; everything else keeps naming instances by referent, so a
  decal, a mesh instance and a light are untouched. `Scene::resync_part`
  re-derives a union's pieces from the boolean `load::Resident` already
  carved, the boolean is a function of the asset's bytes, so a move costs
  the tree walk that re-places half a dozen pieces, never a BSP build,
  and writes each into the slot it already had, dropping only the ones an
  asset change left over. `Rebuild::Union` is gone with it, and the colour
  a union with `UsePartColor` off takes from its own tree, which was the
  variant's second reason, is now read off that same carving; a union
  whose asset was never carved draws as its own box exactly as a rebuild
  leaves it, and so does one pointed at an asset nobody has fetched yet,
  the background loader is asked for it instead (see
  `Headless::apply_changes`'s asset-streaming path), the same as a
  `MeshPart` named for the first time. `Rebuild::Asset` is narrower for it
  too, then: a material sample past what the renderer uploaded, never a
  missing download. The union itself stays one thing to the
  editor: `Scene::placements` keeps its own box, the very shape
  `pick::parts_along` hit-tests it as, and lists none of its pieces, so
  the selection outline, a `Decal` on it, an emitter's spawn volume and a
  `SurfaceGui`'s adornee all go on drawing against the union rather than
  against whichever piece happened to be last (which is what they did
  before, arbitrarily). Measured on `FindTheCode.rbxl` (7 167 instances,
  4 946 parts, 40 unions drawn as 208 recovered pieces; `marked.rbxl` has
  none, its five `394314025` "Rock" unions all carve successfully and
  draw as computed meshes), assets on, 1280x720, RTX 4070, first frame
  readable / call returned: moving one union 2.12 ms / 0.42 ms against
  24.62 / 22.25 before, recolouring it 2.06 / 0.41 against 25.23 / 23.33,
  and the undo of each the same, against that place's own single-instance
  patch at 2.20 / 0.41 and its full reload at 33.98 / 30.51. The harness
  has all four as phases, skipped with a note on a place that draws no
  union that way. For a union moved, recoloured, turned invisible and
  deleted, each forwards, undone and redone, the patched frame is
  pixel-identical (AE 0, uploads drained) to a cold rebuild of the same
  DOM (`tests/patch_parity.rs`, `--ignored`, needs a GPU and a fixture
  with such a union).

- **An edit is a patch of the instances it touched, never a rebuild.**
  Roblox's engine never reloads its scene: the DataModel is the live
  picture, and a property write is an event applied to that one instance.
  The editor now works the same way. `Headless::apply_changes` takes the
  `Change` log a mutation produced, every `Added`, `Removed`, `Property`
  and `Parent` the DOM recorded, folds it by instance, looks each one up
  in the DOM as it stands *now*, and patches only those: a part's box or
  mesh is re-derived and its opaque/blended record, shadow caster and
  outline rewritten, moved between batches, added or dropped (the box-part
  removal that never existed now does); the decals, lights, emitters and
  attachments hung off it follow; a `Model` reparented reaches its whole
  subtree, in or out of `Workspace`; a light, an effect list or a GUI
  canvas set is re-planned once per batch however many members changed.
  Because the log is read as *which* instances to look at rather than
  *what* happened to them, undo hands over the very log its mutation
  produced against the restored DOM, the `Added` of an insert, applied
  after the undo, finds the part gone and takes it out, so undo and redo
  of anything take the same path as the edit. On the editor side that
  closes every reload that was left: the Explorer's insert, delete and
  multi-instance drag-drop, a Command Bar script touching any number of
  instances, a Properties edit on a class the old classifier did not know
  (every `Sky` edit aside), a `Script`'s `Source` on save, and undo/redo of
  each; `shell::edit`'s `classify_edit`, `shell::command`'s one-instance
  classifier and `reload_viewport` itself are gone, and the render thread
  takes one `Command::Changes`, one DOM clone, one pass, where it took a
  command per instance. The GPU side batches too: an instance buffer marks
  the slots an edit touched and uploads the span once before the next
  frame (`renderer::slots::Slots::flush`), where each patched instance used
  to cost its own staging buffer. What still rebuilds the whole scene is
  the closed list in `rbx_viewer::Rebuild`, one variant per reason: a `Sky`
  edit (its six panels prefilter the environment probe, a few
  milliseconds, kept on purpose), a `MaterialVariant`/`MaterialService`
  edit (the material catalog is defined from the service), an asset this
  renderer never uploaded (a mesh, texture, material pack or
  `SurfaceAppearance` set, fetching one is a load-time path today), and a
  failed-CSG union drawn as its fallback pieces (they share the union's
  referent). Measured with `scripts/bench.sh` on `marked.rbxl` (16 742
  instances, assets on, 1280×720, RTX 4070, medians of 50, first frame
  readable / call returned): one part's `CFrame` 1.04 ms / 0.04 ms, insert
  1.07 / 0.03, undo insert 1.07 / 0.03, delete 1.02 / 0.03, undo delete
  1.05 / 0.03, 100 parts moved in one script 3.56 / 2.28 (7.53 ms before
  the coalesced upload; the rest is the one canvas re-plan a
  `SurfaceGui` among them costs), undo of that 3.63 / 2.34, against a
  full reload of 30.1 ms on the same run, all of them phases of the
  harness now, not a one-off. For every kind of change, insert, delete, move, a 100-part
  move, a reparent inside `Workspace`, a reparent out of it, a script
  touching several instances, and the undo and redo of each, the patched
  frame is pixel-identical (AE 0, uploads drained) to a cold rebuild of the
  same DOM, on both `TestPlace.rbxl` and `marked.rbxl`
  (`crates/rbx_viewer/tests/patch_parity.rs`, `--ignored`, needs a GPU).
  `read_place` now hands back a DOM with an empty change log: a parser
  builds the tree through the same calls an edit uses, and the log of its
  own construction is not an edit.

- **Incremental edits: review fixes.** Four things the patch path above
  got wrong, caught in review, one of them by a pixel comparison. A `Frame`
  dragged from a `ScreenGui` onto a part's `BillboardGui` showed up in both:
  a GUI tree is planned from its container down, and only the container the
  element *landed in* was re-planned, so the overlay kept drawing it where
  it used to be, 21 340 pixels off a rebuild of the same DOM at 640×360.
  `Patcher::left` now re-plans the container an element left, the way it
  already re-derived the part a `SpecialMesh` left, and `patch_parity` has
  the case. A `MeshPart` whose mesh never downloaded (a 404, a file the
  content package lacks) drew as its box, correctly, but every later edit of
  it, a colour, a move, anything, was a full reload for the rest of the
  session: `resync_part` classified by class, saw a `MeshId`, found no mesh
  and asked for a rebuild. The scene now remembers what it asked for and
  never got (`Scene::unresolved`, file meshes and union assets alike) and
  edits such a part as the box a full build leaves it; a `MeshId` nobody
  asked for yet is still a reload's to fetch, and a mesh that lands after
  all still takes over. `Shell::reflect_changes` cloned the entire DOM to
  hand the render thread every edit, once per mouse move of a drag, which
  on `marked.rbxl` (16 742 instances) measured 60 ms an edit, sixty times
  what patching one part costs. The render thread now keeps a mirror of the
  editor's DOM, and an edit crosses as a snapshot of the instances its log
  names (`WeakDom::snapshot`/`WeakDom::mirror`; a move or delete also
  carries the parents whose child lists changed, so an undo puts a child
  back among its siblings rather than after them). With that hand-off timed
  as part of the edit, one part's move on `marked.rbxl` went from 61.4 ms to
  0.02 ms (`call`) and 63.7 ms to 1.0 ms first frame readable; a hundred
  parts from 66.5 ms to 2.9 ms and 70.8 ms to 4.0 ms, see `BENCHMARKS.md`.
  And the per-edit path still scanned the place in four spots: the scene
  found a part's slot, and a mesh part's resolved instance, by walking every
  part; the extent was recounted over every part whenever any moved; and
  `fold` scanned its own output per change. Each is indexed by referent now
  (`Scene::standing`, `Resolved::slot_of`), the log folds through a map, and
  the extent grows in place, recounted only when a part that may have been
  holding an edge moved or went, which is what keeps it exactly what a
  rebuild frames. Still whole-list, left for a later pass: a moved part's
  `BillboardGui`/`SurfaceGui` canvases are re-planned as a list, the ~1.8 ms
  the batch move above attributes to it.

- **Async assets: review fixes.** Four things the streaming work below got
  wrong, caught in review. A place with two legacy `Union`/`Negate` parts
  whose asset bytes landed on separate ticks drew the first one's geometry
  twice, for good: every tick runs the file mesh pass and then the union
  pass, both of which put the accumulated unions back into the resolved set,
  and the second call appended the whole set on top of what the first had
  just put there. Both halves of that path are idempotent now:
  `Scene::apply_resolved_unions` drops what an earlier call left, by the
  union referent each instance draws in place of, before laying the set back
  down, and `union::Merged::absorb` ignores a union it has already merged,
  which is also what lets the loader stop tracking that itself and hand
  `Scene::resolve_unions` whatever landed, carved or not. An edit that both
  named a brand-new `MeshId` and set `Transparency` to 1 took the
  "instance removed" branch of `Headless::patch_instance`, which asked for
  nothing: the fetch did not start until some later edit made the instance
  visible again. It asks now, like every other branch. The swap-in throttle
  was reset before the landed batch was checked against the place, so a
  result arriving for a reference nothing names any more delayed the next
  real swap-in by up to 100 ms; the timer moves only when something is
  actually folded in. And `renderer::particles` did not filter
  `AssetRef::Empty` out of its texture list the way `beam`/`trail` do, so an
  emitter with no texture was re-evaluated on every renderer rebuild for the
  life of the session.

- **Assets stream in instead of stopping the frame.** Resolving one
  `MeshId`, `TextureID`, material pack or `Decal` image is a download, a
  disk read and a decode, two thirds of a `marked.rbxl` reload, by the
  profile behind the reload entry below, and every bit of it used to run on
  the thread that draws, before anything was drawn. Two things followed.
  Opening a place showed nothing at all until its last asset had arrived.
  And an edit naming an asset the session had never decoded, typing a new
  `MeshId` or `TextureID`, picking a material whose pack was not resident,
  made `Headless::patch_instance`/`patch_effect` answer `Ok(false)`, so the
  render thread fell back to a full scene reload *with the download in front
  of it*, between two frames.

  Nothing waits for an asset now. `load::fetcher` resolves and decodes on a
  small pool of worker threads and hands each result back over a channel the
  render loop drains once a tick (`Headless::tick`); `load::Resident` gained
  the in-flight half of its state machine, which is also what coalesces two
  edits naming the same new asset into one fetch and what lets a result for
  a reference nothing names any more be filed and ignored rather than
  uploaded. `Loaded` now keeps the plans it was joined from, the file mesh
  plan, the union plan, the material catalog, the decor plan, and not just
  the result, so the place can be re-joined to whatever has decoded since
  without the DOM, which costs 60 ms to clone on `marked.rbxl` and is long
  gone by the time an asset lands. Until one does, what draws is the
  fallback this viewer already had for an asset that never resolved at all:
  the box a `MeshPart` falls back to, the untextured mesh, plain plastic, a
  solid line for a `Beam`. Each landing is folded in by the same in-place
  `Renderer::rebuild` the reload entry below added, whose invalidation keys mean it
  uploads the one asset that landed and leaves every other upload where it
  is; landings inside 100 ms of each other are folded in together, so a cold
  load's several hundred assets cost ten rebuilds a second rather than one
  per tick. The four renderer passes that fetched their own textures inside
  `Renderer::rebuild` (`particles`, `beam`, `trail`, `gui::atlas`) read an
  answer from the loader instead, so no call site on the render thread
  resolves an asset any more.

  What is left of `Ok(false)` on those two paths is three cases with no
  single-instance answer at all, none of them about an asset being absent: a
  union repainted from its operation tree (its recovered pieces share the
  union's referent), a referent the scene never built (a `MeshPart` staged
  outside `Workspace`), and an edit whose new material needs a texture-array
  layer past the ones uploaded, which only a rebuild resizes.
  `Headless::patch_effect` keeps only the first of those, for a referent
  that is not a `ParticleEmitter`/`Beam`/`Trail`. A fetch that fails is
  still remembered and never retried; its warning now reaches the Output
  dock once per reference for the life of the viewer rather than again on
  every reload.

  `scripts/bench.sh`, 1280x720, same machine as `BENCHMARKS.md`, assets on.
  `marked.rbxl` (16 742 instances): an edit naming a `MeshId` this session
  had never decoded returns in 0.04 ms and is on screen in 0.90 ms (p95 1.00
  ms), against a ~29 ms full reload plus a fetch and decode before this; the
  mesh itself is fetched, decoded, uploaded and swapped in 3.10 ms from the
  edit. A `TextureID` edit: 0.04 ms, 0.93 ms to the frame, 3.31 ms to the
  swapped one. The first drawable frame of a cold load went from 1004 ms to
  462 ms, with the finished picture at 978 ms, the whole place still takes
  about as long to arrive, it just stops being a blank wait. A full reload
  went from 29.0 ms to 16.8 ms first frame readable, since it no longer
  walks the asset tables through a thread pool. `TestPlace.rbxl`: cold load
  573 ms to 255 ms first frame (388 ms complete), reload 1.6 ms. Verified
  pixel-for-pixel: the frame after a landed mesh is byte-identical to the
  frame the place draws with that mesh resident from the start, and the
  fallback drawn before it is byte-identical to a place built with the asset
  withheld (`crates/rbx_viewer/tests/streamed_pixels.rs`, `#[ignore]`d,
  needs a GPU and `RBX_STREAMING_FIXTURE`); all seven `scripts/shots.sh`
  reference captures are unchanged.

- **A full reload no longer starts over.** `Headless::reload`: what a
  Command Bar script, an undo the fast paths cannot classify, or any edit
  they refuse falls back to, used to be a cold load in all but name: it
  threw the whole `Offscreen` away and opened a brand-new wgpu instance,
  adapter, device and queue, compiled every pipeline again, and, before any
  of that, decoded every decal image, material pack, file mesh and union
  asset from the disk cache again and carved every union's boolean again,
  even though the edit had changed none of them. Two things now outlive a
  reload. `Headless` keeps a `load::Resident` of everything its assets
  decoded to, keyed by asset reference, so a reload decodes only what the
  place never showed before, failures included, whose warnings are answered
  again each time so the Output dock reads as it did; the union booleans are
  kept the same way, and the decoded images ride along behind `Arc`s rather
  than being copied into each scene. And the renderer is rebuilt in place
  (`renderer/rebuild.rs`): only what the scene decides, instance buffers,
  shadow casters, effect lists, GUI canvases, the selection's placements,
  is redone, while every asset-keyed upload stays under a key that says it
  would be uploaded identically (the material arrays by the catalog's
  resolved maps, the environment probe and skybox by the six panel assets,
  the sun and moon by image and angular size, decals, mesh textures,
  `SurfaceAppearance` sets and file-mesh geometry by asset and skin). A
  `Sky` edit still rebuilds the probe; a material on one part still does not
  touch the pack. Measured with `scripts/bench.sh` (1280×720, first frame
  readable, median of 25 reloads, same machine as `BENCHMARKS.md`):
  `marked.rbxl`'s full reload went from 1092 ms to 30.6 ms (p95 46.6 ms)
  with assets on and from 404 ms to 13.8 ms without; `TestPlace.rbxl` from
  568 ms to 1.7 ms and 280 ms to 1.4 ms. With a part moved between every
  reload (a throwaway harness, 1500×900, 12 iterations) `marked.rbxl` went
  from 1009 ms to 34 ms median, 1125 ms to 56 ms p95. Frames after a reload
  that moves parts, changes materials, edits the `Sky` or edits `Lighting`
  are pixel-identical to a cold load of the same DOM on both fixtures. What
  is left of a reload is `Scene::from_dom` itself, ~15 ms on 16k instances.
 

- **Reload reuse: review fixes.** Four things the reload work above got
  wrong, caught in review. A failed asset fetch was remembered as failed for
  the life of the `Headless`, so a network blip during one load left that
  decal bare through every later reload; `load::Resident` now forgets a
  failure of the machine's (a request that did not complete, a cache that
  would not write, a key not yet configured, see `assets::Failure`) at the
  start of each load, one load still asks it once however many passes name
  it, the next `Headless::reload` tries it again, while a failure of the
  asset's (a 404, a file the content package does not hold, bytes that will
  not decode) stays remembered, because asking again cannot change the
  answer and the ask is the expensive part: `TestPlace.rbxl` names a
  `SpawnLocation.png` its package lacks, and retrying that on every reload
  measured 220 ms a time. When no asset resolver could be built at all (an
  unwritable cache directory, say) the warning was filed under a reference no caller ever
  looked up and reached only stderr; `assets::load_with` now fails every
  requested reference with that message, so it reaches the Output dock, once,
  and is retried like any other failure. The `Trail`, `Beam`,
  `ParticleEmitter` and GUI passes read their quality on/off toggle once when
  first built and never again, so a level changed between two reloads was
  ignored until the place was reopened; every `rebuild` re-reads it. And the
  GUI atlas decoded its `ImageLabel` images on its own, so an image used both
  as a `Decal` and in a GUI was decoded twice, they come out of the same
  `Resident` now, which also puts their warnings in the dock. In passing: the
  reload's dedup helpers (`distinct`, `untried`, `reuse_plan`) scanned a
  `Vec` inside a loop, O(n²) on a place naming hundreds of assets, they hash
  now, and a reload no longer copies the bytes of a union it already carved
  out of the resident table.

- **Scale handles sit on the part again.** The Scale tool drew small blocks
  on the end of the same screen-relative arms the Move tool uses, so a
  baseplate's handles hung in a little cluster around its pivot instead of
  anywhere near the plate. They are now balls on the middle of each of the
  six faces of the part's own box, `gizmo::Faces`, built from the
  placement matrix the selection outline already draws its corners from,
  which is the shape `creator-docs` gives the engine's own equivalent
  (`Enum.HandlesStyle.Resize`: spheres "for resizing an adornee along its
  face axes"). Each ball is still sized for the camera, now at its own
  distance rather than the part's centre's, so the far corner of something
  enormous stays grabbable. Move and Rotate are untouched.

- **Four fixes to the selection outline.** A `BasePart` with parts parented
  under it, a welded assembly, a `Tool`'s `Handle` with a sight on it, was
  read as a container and outlined with a loose world-axis-aligned box around
  itself and its children instead of its own tight one; `pick::Selected` now
  answers that from the instance's class, and a part stands for itself alone,
  since nothing in Roblox moves a child part because its parent part moved. A
  reload refreshed the draggers but not the box, so a Command Bar script
  parenting another `Part` under the selected model left the outline and the
  gizmo describing the membership the selection had before, until the user
  reselected, both halves are read together now. Dragging a model rebuilt
  the whole aggregate box once per part moved rather than once per frame,
  which made one step of a group drag quadratic in the number of parts.
  And selecting a model together with one of its own parts drew two boxes
  over each other: the dedup `transform::Targets::read` already did is now
  `pick::selection`, which the outline and the targets both come from.
  @chteau

- **A selected `Model` finally has an outline and a gizmo.** Selecting a
  `Model`, a `Folder`, a `Tool` or any other container drew nothing at all and
  showed no Move/Scale/Rotate handles, and since a viewport click selects the
  outermost `Model` around whatever it hit, that was most selections a user
  makes by clicking. `rbx_viewer::pick::parts_of` now resolves a selected
  instance to the drawable parts beneath it, and both sides go through it: the
  renderer outlines a container with one world-axis-aligned box around
  everything under it, and `transform::Targets::read` gives the editor's own
  hit-testing the same parts, so a Move drag carries a whole model and Scale
  and Rotate anchor on a real part rather than on a `Model` that has no `Size`
  or `CFrame` to write. Meshes were missing the same two things for a second
  reason: `Scene::placements` deliberately leaves out a part whose box a
  resolved `MeshPart`/union mesh replaced, so that a decal is never projected
  onto geometry nothing draws, the outline now reads `Scene::all_placements`
  instead, which keeps them.

- **Hover outline: fixed flicker on Wayland orbit, and the per-move
  raycast.** Two review fixes on the new viewport hover outline. Hover
  suppression during a camera look gated on `PointerLock::holds`, which is
  always `false` on Wayland (no OS-level pointer capture there by design,
  see `pointer_lock`'s module doc), every mouse-move during a Wayland
  orbit was re-resolving and redrawing the hover box against the moving
  cursor. It now gates on whether a look gesture is actually in progress
  (`WorkspaceView::looking`, set by `begin_look`/`end_look`) instead.
  Separately, hover resolution called `pick::parts_along`: a full-scene
  raycast, per-triangle for `MeshPart`s, on every reported mouse-move
  event, not just once per rendered frame; it's now throttled to at most
  one resolve per frame interval (`workspace_view::hover::due`), with the
  latest cursor position always caught up to once due.

- **Undo/redo fast path.** `Ctrl+Z`/`Ctrl+Y` used to reload the whole scene
  on every step, however small the reverted edit, undoing a single
  `Transparency` change cost exactly as much as undoing an instance delete.
  `shell/history.rs` now pairs each pushed `WeakDom` snapshot with the
  `Change` log the mutation right after it produced, and reads it back
  through `shell::command`'s own `single_change` classifier, the same one
  a Command Bar script's viewport reflection already uses, so undoing or
  redoing a single property write or reparent patches the GPU state in
  place instead. An instance create/delete, a multi-instance drag, or
  anything else `single_change` can't classify still falls back to a full
  reload, correctly.

- **A real script editor.** Double-clicking a `Script`, `LocalScript` or
  `ModuleScript` in the Explorer now opens it in a new Script Editor dock
  panel, tabbed, one tab per script, each closable, instead of leaving its
  code in a one-line Properties field. Luau syntax highlighting comes from a
  hand-written lexer behind GPUI Kit's own `InputHighlighter` seam rather than
  a tree-sitter grammar: no new dependency, and Luau's type annotations,
  `continue`/`export`/`type`, compound assignment, `0b` literals, digit
  separators and backtick interpolation all lex correctly where a Lua 5.1
  grammar sees a parse error and stops colouring the rest of the file. Two
  things a flat token stream cannot decide get a pass of their own on top: a
  type annotation's names are told apart from an expression's (so
  `local n: Vector3` colours `Vector3`, while the colon in `obj:method()` is
  left alone), and the `{...}` holes inside a backtick string are lexed as the
  Luau expressions they are, by re-entering the lexer on them. Edits
  land on `Source` through the same `set_property` every other property edit
  uses, 400 ms after typing stops, so a typing burst is one undo step; Ctrl+S
  and undo/redo flush any pending write first. `Source` became read-only in
  the Properties panel for scripts, that panel's commit path trims what it
  writes, which was quietly eating a script's trailing newline. The saved dock
  layout is now `dock_layout_v2.json`, since a layout written before this
  panel existed would have hidden it rather than failed.
- **Dock layout persistence.** Dock panel position, size, and docking state
  (floating vs. docked) now persist across restarts. Uses `DockAreaState`
  from `gpui_component::dock` to capture the full layout on
  `DockEvent::LayoutChanged`, persisting to `~/.config/rbx-native/dock_layout.json`.
  Verified: rearrange panels, restart, layout is restored. Panels cannot
  currently be closed (they're marked non-closable), so panel visibility
  persistence is a follow-up feature blocked by making panels closable first.
- **Drag-and-drop reparenting in the Explorer.** Dragging a row onto another
  moves the instance under it, which is the whole of what Studio offers here,
  creator-docs' Explorer page says only "to change the parent of one or more
  children (reparent), simply drag and drop them onto the new parent", and
  there is nothing to drop *between* two rows because a place has no
  user-orderable sibling order to rearrange in the first place. A ghost follows
  the cursor, the row under it lights up only while the drop is actually legal,
  and the new parent is expanded and scrolled into view afterwards so a drop
  into a collapsed branch does not read as a delete.
  `WeakDom::set_parent` validates nothing, and parenting an instance under its
  own descendant would cut that whole subtree loose from every root while
  leaving the cycle intact, nothing would ever draw it again. So the rules are
  the feature: a drop is refused onto the dragged instance itself, into its own
  subtree, onto the parent it already has, and for a service (Roblox creates
  one of each under the DataModel and Studio will not move them). One rule
  answers both the highlight and the drop, so an illegal target never lights up
  and nothing slips past the one that does. One drag is one `Ctrl+Z` however
  many instances it carried, and a single instance takes the cheap viewport
  path a script's `part.Parent = model` already uses rather than a scene
  rebuild. `WeakDom` grew a `parent` accessor for it: the reverse edge was
  already maintained and simply unreadable, and walking a chain by depth is
  what makes the ancestor check cheap enough to run per row per frame.
  Dragging a row that is *not* in the current selection collapses the selection
  to that row before the drag begins, so a multi-instance drag carries the
  whole selection only when grabbed by its anchor, the tree widget tracks one
  selected row and already behaves that way for a plain click; untangling it
  belongs with the fuller Explorer editing work.
- **`GuiObject.Rotation` now renders.** A `Frame`/`ImageLabel`/text
  element's background, border and image all turn together about the
  element's own centre, never its `AnchorPoint`, which Roblox's own docs
  say can't be done, and `ClipsDescendants` is skipped wherever the element
  or an ancestor has a non-zero `Rotation`, matching the primary source's
  own description of the two properties as incompatible. Nested rotation
  (a rotated element's children swinging around with it, the way
  `GuiBase2d.AbsoluteRotation` implies real Studio composes it) is still
  open.
- **Fixed the CPU (and GPU upload) spike loading a real place.** Profiling a
  synthetic CSG-heavy place (this repository ships no real one) showed
  resolving 40 legacy `UnionOperation`/`NegateOperation` booleans took ~6s
  single-threaded, dwarfing the ~0.1s an equivalent number of texture mip
  chains took to generate, the from-scratch BSP boolean was the dominant
  cost, though that mip-chain number only measured CPU-side generation, not
  the GPU upload itself, which turned out to be its own real spike.
  `union::resolve` now evaluates each distinct asset's boolean across a
  bounded worker pool sized to CPU parallelism, the same synthetic place
  resolving in ~0.8-1.1s afterward. Separately, every `Decal`/`Texture`
  image used to upload its full mip chain to the GPU in one uninterrupted
  burst before the renderer was usable at all; `Renderer::draw` now spreads
  that upload across a bounded number of images per frame instead
  (`texture::PER_FRAME`), each slot starting from a cheap placeholder until
  its turn comes up. Measured directly on a real GPU: uploading 60 synthetic
  1024x1024 images in one burst took ~245-295ms, versus every single frame
  staying under ~33ms once spread across 8 of them. The one-shot `rbxview
  --screenshot` path drains any remaining upload immediately instead, since
  it has no next frame to spread the rest across.

- **Performance is a measured quantity now: `scripts/bench.sh` and
  `BENCHMARKS.md`.** Until today the only reload timing that existed anywhere
  was the hand profile written into this file, a number nobody could re-run,
  so nobody could tell whether a change had helped. `crates/rbx_viewer/examples/bench`
  times cold load, full reload, single-instance patch and steady-state frame
  cost at each quality level, through `Headless`'s public API only, and prints a
  table plus a JSON file carrying every sample, the adapter, the commit and the
  iteration counts. Two numbers per operation, never added together: when the
  call returned, and when the first frame it queued was actually readable,
  a reload returns with its GPU work still in flight, and a wall clock around
  the call alone would flatter it by 26-49ms. Median and p95, never a mean.
  The recorded baseline reproduces the old hand profile (1.09s to a readable
  frame on `marked.rbxl`, against ~0.9-1.15s profiled by hand) and decomposes
  it: ~245ms is `Offscreen::new` opening a fresh wgpu device and rebuilding
  every pipeline, ~132ms is the 16 742-instance scene itself, and ~665ms is
  re-resolving textures, materials and meshes the previous scene already had
  resident. That last part is also the only unstable one, bimodal, 15%
  run-to-run, so the baseline is recorded both ways and `--no-textures`
  (6.6% run-to-run) is what a before/after comparison should use. Deliberately
  not wired into `check.sh`: a GPU benchmark is not a CI gate.

- **The benchmark harness can no longer report a number that isn't the
  number.** Three ways it could. A failed `cargo build` was swallowed by the
  `|| true` on the pipeline that filtered its output, so `scripts/bench.sh`
  ran on whatever binary the last successful build had left in `target/` and
  printed its timings under the *current* commit, the build's status is now
  taken on its own, and the filtering happens afterwards over its log.
  A fixture that failed part-way through a run took the run with it: with
  `TestPlace.rbxl` already measured and `marked.rbxl` unreadable, neither the
  table nor `bench.json` was written at all, and minutes of GPU work went with
  it. Each fixture now carries its own result, so the run reports everything
  that did measure alongside which fixture failed and why, and still exits
  non-zero. `--frame-warmup 0` left `render_frame`'s pipeline empty, which
  makes the first measured frame come back as `None`, the phase collected
  nothing and printed a tidy `0.00 ms` for it, indistinguishable from a real
  sub-millisecond result; the warmup now parses like every other iteration
  count (at least 1), and any column with no samples behind it says so
  instead of printing a zero. The patch phase also tells an exhausted
  candidate search apart from a place with nothing patchable in it, rather
  than reporting both as the latter.

## 2026-09-15

- **Viewport selection and a Move gizmo.** Clicking in the 3D view now
  selects, and a transform toolbar sits under the menu bar where Studio's
  does. A plain click picks the nearest drawn part under the cursor and
  selects the outermost model it belongs to (so clicking one wall of a house
  selects the house); `Alt`/`⌥`-click performs creator-docs' own *selection
  cycling* instead, stepping one raw part at a time to whatever stands
  behind the current one, the mechanism real Studio uses to reach a child
  of a model without leaving the viewport. With the Move tool active
  (shortcut `2`), a part is dragged either by a coloured axis arrow or by
  its own body, and `Ctrl`/`Cmd`+`L` re-orients the draggers between world
  and the part's own frame, with an `L` indicator while local is on. The
  whole gesture is one undo step: a history snapshot clones the entire DOM,
  so pushing one per mouse move would empty a fifty-deep stack in under a
  second.
  The geometry behind it lives in `rbx_viewer` (`pick`, `gizmo`) so both
  halves read the same definition, the renderer builds the arrows the user
  sees from exactly the functions the editor hit-tests the cursor against,
  which is what stops "what you can grab" and "what you can see" from
  drifting apart across the thread boundary between them. Scale, Rotate and
  the whole snapping story (increment fields, `Shift`-to-invert, soft-snap
  onto nearby surfaces, `T`/`R`'s 90° tilts) are still open; Scale and
  Rotate are shown as disabled toolbar buttons rather than live ones that do
  nothing, the same convention the menu bar already uses. Studio's fifth
  "Transform" button stays out until what it actually does can be confirmed
  against a real Studio rather than guessed.
- **The viewport no longer goes blank after a Command Bar script.** Whether
  the 3D view is still on screen was inferred from whether GPUI had repainted
  it since the last tick, which is only sound while something keeps causing
  repaints, and the only thing that ordinarily does is a finished frame
  landing. A scene rebuild takes seconds, during which no frames land, so the
  panel looked exactly like a dock tab switched away: it was declared hidden,
  the render thread was told to stop drawing, and that stopped the very frames
  whose absence was the sole evidence for it. The state sustained itself, and
  the view stayed blank until some unrelated notification happened to repaint
  the window. The tick that would have given up now asks for one repaint
  instead of concluding anything: a mounted panel answers and stays visible, a
  genuinely hidden one cannot and is dropped on the next tick exactly as
  before.
- **Renderer state survives a rebuild.** `Headless::reload` builds a whole new
  renderer from the new DOM, and everything the editor had asked for rather
  than the file, the projection mode, the selection outline, the transform
  gizmo, went with the old one, leaving the viewport visibly wrong with
  nothing to say why. They are gathered into one value the renderer's
  constructor now *requires*, so a rebuild cannot start blank: there is no way
  to build one without saying what view it is for.
- **Snapping for the Move tool.** The transform toolbar now carries the snap
  increments Studio's does: a move/scale field in studs and a rotate field in
  degrees, each with its own enable/disable checkbox beside it rather than one
  shared flag, two pairs and not three, because creator-docs gives Move and
  Scale a single studs increment between them (`Shift`+`2` jumps to "the
  move/scale increment input", `Alt`+`R` to "the rotate increment input"), and
  the rotate pair is drawn disabled until there is a Rotate tool for it to act
  on. Holding `Shift` mid-drag *inverts* whichever state the checkbox is in,
  for that drag only, so it frees a snapped drag as readily as it snaps a free
  one. What rounds is the travel since the handle was grabbed, not the part's
  world position: the docs never say where a grid is anchored, and rounding
  the travel is what stops a part that already stood off-grid from jumping the
  moment it is picked up. With no grid in force, a drag by the part's own body
  instead "soft snaps" its grab point onto the surfaces, edges and corners of
  parts it passes near, the docs give the two as alternatives, not as things
  that stack ("if snapping is **disabled**, the part will soft snap to
  surfaces and edges of nearby parts"), and publish no threshold, so how near
  "near" is scales with the draggers' own screen-relative size here. `T` and
  `R` during such a drag turn the part 90° about the point it is held by: `T`
  tilts it towards the camera, `R` turns it about the normal of the surface
  under it.

- **Orthographic camera mode.** The viewport's free-flight camera can now
  switch between perspective and parallel projection, toggled from the
  Viewport panel's overflow menu in `rbxstudio`, or `rbxview --orthographic`
  on the standalone viewer. Two real bugs surfaced testing this against an
  actual place file before it shipped, both fixed along the way rather than
  left for later:
  - The sky/star/sun background is drawn as near-unit-magnitude geometry
    that relies on the perspective divide to spread across the screen, which
    orthographic's constant `w` collapsed to a single point at screen
    centre, leaving pure black. Fixed by keeping the sky/star/sun background
    always perspective, decoupled from the main camera's own projection
    mode.
  - The view volume's zoom was first derived from the free camera's distance
    to the scene, recomputed every frame, better than a one-time snapshot,
    but still broke down on a level with several spread-out clusters of
    geometry (a real report: floating islands scattered across a big map),
    where "distance to the scene" has no relation to how close the camera
    actually is to whatever it's looking at. Replaced with an explicit
    `Pose::ortho_scale` the mouse wheel controls directly while orthographic
    is on (dollying the eye instead, perspective's own role for that wheel
    gesture, does nothing visible under a parallel projection), zoom is now
    independent of camera position entirely, so it neither depends on the
    rest of the level's layout nor risks flying the eye through geometry
    with no size cue.
  Also threads the projection choice through shadow-map fitting
  (`Camera::frustum_corners`) and the depth-of-field pass's depth
  reconstruction (`post.wgsl`'s `view_distance`), both of which hardcoded the
  perspective-specific formula before this, and scales the orthographic
  depth range with the current zoom level rather than a fixed constant, a
  fixed one large enough to never clip destroyed float32 depth precision for
  close-up work, caught by a test rather than a screenshot. That range runs
  as far *behind* the eye plane as in front, the way other orthographic
  -capable tools clip around the view's focus rather than at the camera:
  the eye's position has no optical meaning under a parallel projection, and
  clipping just in front of it sliced clean through anything the free camera
  had flown into or alongside (a third real report against the same place:
  a hillside cut flat where the camera stood inside its bounds).
- **A `Decal`/`Texture` now follows its part through the live-edit
  instance-patch path**, not just a full reload. The last of the three
  gaps the batch-move work surfaced: `Renderer::sync_instance` never
  touched the decal pass at all, and the decal pass itself had nowhere to
  touch, `FaceInstance` carried no referent, and `Textured` stored its
  batches as plain static buffers with no per-instance index. Gave it a
  `Keyed` index the same shape `filemesh` already uses, so a `CFrame`/
  `Size`/`Shape` edit re-derives and rewrites the part's Decal/Texture
  children in place instead of leaving them drawn at the old placement
  until the next reload.
- **A cursor-dragged part now rests on whatever the cursor passes over.**
  Dragging a selected part by its body slid it along one flat plane, fixed
  through the grab point for the whole gesture, so dragging it over a
  platform kept it at its original height. Each move now casts the cursor
  ray against the rest of the scene and rests the part on the face it
  meets, on top of a platform, against the side of a wall, falling back
  to the flat plane only when the cursor is over nothing, which is the
  surface half of the soft-snapping `creator-docs` describes for cursor
  dragging (the edge half is still open). The part being dragged is left
  out of its own raycast, or it would climb onto itself a stud per frame;
  and every answer is a function of the cursor alone, with the part's last
  position never fed back in, so a cursor held still on the edge between
  two surfaces gives one answer rather than flickering between two. The
  geometry lives in a new `settle` module in `rbx_studio`, tested without a
  window: settling onto a raised part, falling back over open space, the
  self-exclusion, and a crossing between surfaces jumping by exactly the
  height difference.
- **Clicking in the viewport now picks against the shape that is actually
  drawn, not the box around it.** `pick::parts_along` tested every part as
  its oriented bounding box, so the empty corner beside a ball, the air
  above a wedge's slope and the whole hollow of a rock-shaped `MeshPart`
  all selected the part, and a thin slab standing just inside a ball's
  box but outside its sphere lost the nearest-first ordering to the ball.
  Each part now resolves through the same `scene::shape::resolve` the
  renderer draws it with (so a `SpecialMesh` sphere is the same ellipsoid
  on both sides): a `Ball` is a sphere, `Part.Cylinder` a capped cylinder
  along X and `CylinderMesh` one along Y, `WedgePart`/`CornerWedgePart`
  their slope half-spaces derived from `shapes::wedge`/`corner_wedge`'s own
  vertices, and every convex solid shares one entry/exit-span test in the
  part's local space. A `MeshPart`/`SpecialMesh` FileMesh is tested against
  the triangles of its downloaded mesh through the same `Fit` the renderer
  places it with: `Headless::pick_meshes` hands out a handle onto the
  render thread's parsed meshes (behind `Arc`s, no copy), the pump reports
  it once per scene build, and `Shell` picks with it. Whatever never
  downloaded still picks as the fallback box it is drawn as; a `TrussPart`
  deliberately stays its full box, and a `UnionOperation` too. The
  per-shape tests include a sweep of a few thousand rays per solid, under
  the identity and an arbitrary rotation+scale, checked against the actual
  `shapes` meshes with a triangle test, which is what pins the slope
  planes and cylinder axes to the geometry rather than to a reading of it.
 
- **Scale and Rotate gizmos.** The two toolbar buttons PR #8 left disabled are
  live, on their documented shortcuts `3` and `4`. **Scale** puts a block on
  the end of each axis arm; dragging one resizes the part along that axis with
  the opposite face held still, so the grabbed face tracks the cursor and the
  centre travels by half the growth, written as a `Size` and a `CFrame` edit
  together, clamped to the 0.001–2048 range `BasePart.Size` documents.
  **Rotate** draws a ring per axis that turns the part about its centre;
  because a ring angle only exists up to a full turn, the drag sums the step
  between successive samples rather than measuring back to the grab, which is
  what lets it be carried past 180° without snapping round the other way. Both
  obey `Ctrl`/`Cmd`+`L` the way Move already did, and both measure against the
  frame the gesture *started* in, in local orientation the handles turn with
  the part as it goes, and measuring against those live would cancel out the
  very rotation being applied. `rbx_viewer`'s `Handles` gained the ring
  geometry beside the arm geometry it already had, so all three tools are hit
  tested and drawn from one definition, and `Gizmo` now carries which tool it
  is rather than implying Move. Writing a rotation needed a `CFrame` the
  Properties panel's parser could express: it now reads nine numbers as a
  rotation and twelve as a whole placement, in the order Roblox's own
  `CFrame.new(x, y, z, R00 … R22)` takes them, alongside the three it already
  read as a position, so a viewport drag and a typed value still go through
  exactly one write path. Snapping is still open for all three tools.
 
- **Viewport multi-select.** `Shift`/`Ctrl`/`Cmd`-click in the 3D view now
  adds another top-level object to the selection instead of replacing it,
  `Alt`/`⌥`-click's own selection cycling is untouched. The selection went
  from at most one instance to an ordered set: the Explorer highlights
  every selected row, the outline draws around all of them, and the Move
  gizmo still appears exactly once, on the first ("anchor") selected part,
  the same part `rbx_viewer::renderer::selection::Selection::anchor`
  already picked for a lone selection, now just reused rather than
  reinvented for a group. Dragging any handle, or any selected part's own
  body, moves every selected part together by the gizmo's own measured
  offset, so the group's layout relative to itself never changes; the
  whole drag is still the one undo step it always was. Group/ungroup
  operations remain their own separate, unimplemented roadmap item.
  `RBX_STUDIO_SELECT` now takes a comma-separated name list (a single name
  behaves exactly as before) and a new `RBX_STUDIO_DRAG=<dx>,<dy>,<dz>`
  moves the current selection by that offset, debugging aids for
  screenshotting the outline/gizmo over a group and a group drag, since
  neither a modified click nor a mouse drag can be sent to the editor on
  its own behalf.

## 2026-09-14 (night): getting ready to go public

- **Triplanar material projection.** Legacy `UnionOperation`/`NegateOperation`
  CSG output (see previous entry) has facets at arbitrary angles, and the
  renderer's material system picked one of six world-axis box projections
  per fragment, fine for an axis-aligned `Part`, but a facet near the
  boundary between two axis choices flipped projections between
  neighbouring triangles, and its axis-aligned tangent frame decoded the
  material's normal map far from the real geometric normal. Fixed with a
  real triplanar blend (`w = pow(|n|, 6)`, normalized; falls back to the
  original single-sample path when one axis dominates, a no-op, verified
  pixel-identical, on every ordinary `Part`). A second, smaller bug found
  in the same area: the tangent/bitangent frame was Gram-Schmidt'd
  independently against the normal, which keeps each perpendicular to the
  normal but not to each other once off-axis, shearing the decoded bump,
  fixed by deriving the bitangent from the tangent and normal directly.
  `DEMO_LIGHTING_MATERIALS.rbxl` pixel-diffed at 18/921,600 pixels
  (dithering-level) before/after, no regression on ordinary parts.
- **Windows fallback for the Open Cloud API key.** Same gap as the cache
  and settings paths fixed earlier, found while writing the
  README's API-key documentation: `rbx_cloud::ApiKey::from_env_or_config`
  only checked `XDG_CONFIG_HOME`/`HOME`, no `%APPDATA%`. Added, same
  priority order as the other two (explicit override, then the OS
  convention, then `HOME` as a last resort).
- **Pre-public-release documentation and process, from scratch:**
  professional `README.md` (platform support table, build/test
  instructions, the 5 binaries, an Open Cloud API key how-to, a
  documentation map), `CONTRIBUTING.md` (branch-per-change convention,
  PR/issue workflow), GitHub issue and PR
  templates, an MIT `LICENSE`, and a CI workflow
  (`.github/workflows/ci.yml`) that gates on Linux (fmt/clippy/tests) and
  builds+tests on Windows, on every branch.
- **A `ROADMAP.md` rewrite** into a TODO-checklist shape by category
  (format/scripting/renderer/editor/platform/tooling), split into what's
  done, what's planned, including a genuinely missing item found by
  checking the code rather than assuming: there is still no real script
  editor, `Script.Source` is just a Properties-panel text field, plus two
  new sections distinguishing what's flatly impossible without Roblox's
  own engine from what's reachable only via a deliberate workaround
  (the sandbox-place Play/Test design, and a monetization-testing mocking
  layer for gamepasses/developer products researched and documented).

Verified: gate green, **1300 tests**. Nothing committed.

## 2026-09-14 (day, continuation 6): rendering: Workspace scoping, materials, beams, plus two false positives ruled out

Each change verified (gate + capture).

- **The viewport was rendering everything, not just `Workspace`**: confirmed and
  fixed. `ReplicatedStorage` alone, on `marked.rbxl`, contained 6663
  `Part` + 482 `UnionOperation` + 516 `WedgePart` + 381 `MeshPart`, all
  rendered incorrectly (vs ~292 elements actually in `Workspace`). New
  `scene::workspace_descendants` used by all entry points that
  construct visible geometry (parts, unions, meshes, trails,
  particles, textures, lights, local `Terrain`); global service lookup
  (`Lighting`, `MaterialService`, `Sky`) deliberately remains
  on entire DOM. Proof by positive control: a magenta Part injected
  into `ReplicatedStorage` via `rbxlua` correctly disappears from rendering after the fix.
- **Lighting too flat on materials, genuine constant drift bug.** `PLASTIC_SPEC_STRENGTH` (0.033) and `MATERIAL_SPEC_STRENGTH`
  (0.08) had diverged even though a comment claimed they were
  supposed to be equal. Since ~95% of parts in `marked.rbxl` (fountain,
  trees, bushes) are `Plastic`, it was this sole constant that
  flattened almost the entire scene. Unified to `0.2`, duplicate removed.
  Reflections now visible on the fountain rim, canopy, walls,
  confirmed by before/after capture. Saturation verified separately
  already correct (already fixed by corrections earlier tonight),
  no spurious second bug invented.
- **Beam texture orientation**: genuine bug confirmed against
  official documentation and actual texture used by 8 Beams on `marked.rbxl`:
  the axis that should carry repetition along the beam (u vs v) was
  inverted. Fixed (UV + sampler addresses swapped); dotted lines now
  trace correctly around the full perimeter instead of appearing
  compressed at one end.
- **Free camera smoothing**: translation and scroll wheel smoothed by
  exponential decay independent of framerate (unit tested);
  mouse look remains instantaneous, as requested.
  Time constant = comfort choice (~180 ms), not a
  Roblox value, to be judged in practice. Tunable sensitivity added to ROADMAP for
  later.
- **Two false positives ruled out after investigation, no forced fix**:
  - Audit of Roblox Enums in Properties found no bug, the
    logic is already generic (tested on ~16,700 real instances,
    dropdowns confirmed for `Camera.CameraType`, `Humanoid.CollisionType`,
    `Model.LevelOfDetail`, etc. beyond just the known `Material` case).
  - SurfaceGui positioning was already correct (fixed earlier in the
    evening, before the task even launched), verified algebraically
    on 6 faces + actual capture. What the user's capture showed (the `<MAPNAME>` / `Votes: 0` panel) is actually the gap
    **text** already documented and deliberately deferred (`TextLabel`/
    `TextButton`, no rendering dependency on chosen font), not a
    positioning bug, confirmed by dumping the real instance.
- **"Rock" Unions still boxes, documented limitation, not a
  regression.** The 13 instances of asset `394314025` on `marked.rbxl`
  resolve correctly (no API key issue, anonymous client already works)
  but the asset itself decodes to 1 additive `Part` + 28
  `NegateOperation`; resolver retrieves additive primitives only by design (no true CSG subtraction), so a
  "carved" block gets a solid box, as expected, not new.
- **Edit lag (~10 s), partially improved.** Profiled: complete reload of `marked.rbxl` takes ~0.9-1.15 s cold (35% CPU
  scene reconstruction, 55-60% GPU re-upload), not the ~10 s reported,
  which likely comes from elsewhere (network, quality, another unprobed path).
  Workspace scoping fix already mechanically reduces
  each reload by 28× fewer parts and 91× fewer duplicated union plane entries
  on this fixture. True incremental patch per
  instance (instead of complete rebuild) remains to be done, not attempted tonight to avoid
  file collision with materials agent.

Verified at the end: green gate,
**1247 tests**, no forgotten scratch files, fresh capture confirming
material reflections and overall correct functioning.

## 2026-09-14 (day, continuation 5): GUI pass: menu, dock chrome, live camera, typed Properties, Output

Split by file area, then sequenced where they overlapped
(`shell.rs`/`shell/dock.rs`), each verified (gate + capture) before
being marked done.

- **File/Edit/Model/View menu bar**: built on `AppMenuBar` from gpui-component (no custom component). Save/Undo/Redo/Insert/Delete wired to
  real existing handlers (no duplicated logic); everything else (New/Open/Save As/Publish, Cut/Copy/Paste, View) honestly disabled placeholder
  (`MenuItem::disabled(true)`), no false functionality that looks working.
- **Viewport camera → `Workspace.CurrentCamera`**: free flight pose
  is now directly reflected in CFrame/FieldOfView of the DOM,
  throttled at 200 ms and deduplicated (not every frame). Written outside
  undo system (`History::push` never called on this path),
  hovering the scene must never pollute the undo stack. Ctrl+S
  thus persists the camera as we left it, like in Roblox Studio.
- **Dock chrome**: Viewport tab now displays the filename (`DEMO_LIGHTING_MATERIALS.rbxl`) instead of a false duplicated internal tab; Explorer and Properties no longer have double headers; "Show all
  services" moved to Explorer burger menu (checkbox); Properties frozen
  height fixed (list now truly fills the resized dock); tab bar recolored gray/smaller
  to contrast with dock interior. Confirmed: this version of
  `gpui-component` exposes no mechanism to detach a dock to
  separate window, nothing to fix, already enforced by design.
- **Properties: widgets by type + categories**: `rbx_reflection` now
  exposes `Category` for each property (missing until now, present
  in raw dump). Panel groups properties into collapsible sections
  (Appearance, Transform, etc.), with one widget per real type:
  checkbox (Bool), color picker (Color3/Color3uint8), dropdown (Enum), numeric
  X/Y/Z fields for Vector3 and CFrame position.
  `NumberSequence`/`ColorSequence`/`Rect`/`PhysicalProperties`/
  `Font` remain read-only (deferred, as planned). `BrickColor`
  edited by raw palette index, no table of ~140 Roblox
  colors exists in the repo, risky to fabricate one was not worth it.
- **"Output" dock**: new tab stacked with Properties: history of
  Luau executions from the Command Bar (max 200 entries), Clear button, All/Output/Errors filter (two honest levels,
  `rbx_lua::Runtime::run` only distinguishes success/error, no false "warnings" category),
  recall a past command by clicking its entry (up/down arrows in the Luau field are
  already taken by component text editing, so no concurrent keyboard shortcut).
- **Portability bug found and fixed along the way** (dock Output):
  a `use gpui_kit::*;` at file head brought `gpui::test` into
  wildcard in the test module, shadowing `std::test`: applied to a test without GPUI arguments, it triggered a macro expansion that
  crashed `rustc` (SIGSEGV) once the recursion limit was lifted while digging into the problem. Fixed with explicit imports rather than a
  global `recursion_limit` hack.

Verified: green gate, **1234 tests** (up from 1198 before tonight).

## 2026-09-14 (day, continuation 4): sunlit wall: two more leads ruled out, one new opened

Follow-up to previous entry. A second dedicated agent, fed a new
reference capture showing contrast between faces differently
oriented to the sun, measured that contrast at ours (~2.4-2.7×) vs
reference (~1.9-2.4×), same order of magnitude, not a directional contrast deficit. It instead isolated a precise numerical gap
(ambient read on GPU/screen ≈0.407 vs ≈0.258 calculated by hand) without
having time to locate it, and honestly reported it without guessing a fix.

I verified that point myself directly (temporary instrumentation of
`Lighting::assemble`, removed immediately after): **the real CPU value
is 0.258, identical to hand calculation.** The 0.407 gap found by
the agent was thus an artifact of its measurement method (recalculate a
linear value from a capture pixel already tone-mapped/encoded), not
a code bug, this lead is closed.

I then verified a tonemap hypothesis (a non-linear Reinhard curve
could distort channel ratios): `post.misc.x` (which
selects Reinhard) is enabled only by a `ColorGradingEffect` with
`TonemapperPreset = Retro`, absent from `marked.rbxl`: MARKED uses simple clamp, which does not distort ratios below 1.0. Lead ruled out too.

**New lead opened, not verified**: the wall in question bears its own
`MeshPart.TextureID` (not the shared 43-material pack, the `Plastic` branch of the shader uses `base_albedo`, not pack texture),
described as "a small atlas of solid tints". Mip generator
(`texture::mip_chain`, naive box filter over entire image, no knowledge of regions) would mathematically blend neighboring tints
from such an atlas once a low enough mip level is selected for that
face, standard mipmapping behavior, not a bug per se, but could
explain a per-channel offset if the sampled swatch is small in
pixels. Unverified: actual texture file dimensions, mip level
effectively chosen at this render distance, colors of neighboring swatches. Left as-is for now.

## 2026-09-14 (day, continuation 3): sunlit wall too dark: honest investigation, no fix

Lead opened by user: the canyon wall directly exposed to
the sun remains too dark (measured ~121 at ours vs ~168 at Roblox
Studio, same camera). A dedicated agent dug in and **did not apply a fix**, by deliberate choice rather than lack of effort, what it found
makes the initial hypothesis (`SUN_BASE` under-calibrated, cf. previous entry) false,
proven algebraically, not just empirically:

- Measure by channel on 4 clean wall samples: target R/G/B ≈
  168/122/77, ours ≈ 117/93/78. **Blue already matches almost exactly**
only red and green fall short.
- Any *colorless* boost (including raising `SUN_BASE`) would push
  blue beyond its correct target to barely fill the red gap,
  verified empirically (forcing `EnvironmentDiffuseScale = 1` adds
  ~+20/+23/+22 uniformly to all three channels, which cannot satisfy
  two different target ratios at once).
- Ruled out by real bisection: `Terrain` (never drawn, not voxel here),
  missing asset (`29242300`, unrelated sign decal),
  vertex color of mesh (real bug found in passing, `rbx_mesh` parses it but `filemesh/vertex.rs` never uploads it to GPU, but the wall in
  question has white vertices, so not the cause here),
  `ColorCorrectionEffect.TintColor` (neutral).

Remaining lead for next time, unverified: a hue/texture offset of the wall's
material (likely `Rock` or similar) rather than the lighting model itself, an offset that depends on channel like this one resembles
more a mishandled albedo texture or material tint in color space
(linear vs sRGB) than a scalar light formula. Not handled tonight. Gate unchanged (1198, nothing modified).

## 2026-09-14 (day, continuation 2): the real fidelity fix on MARKED

The reported gap ("way too much fog, colors darker and less vivid")
remained substantial after the first Atmosphere fix (see below),
rightly so: part of the perceived gap was a release binary not
rebuilt since shader edit (`.wgsl` files are compiled inline via
`include_str!`), but once rebuilt, two genuine additional bugs emerged
from property-by-property bisection, camera locked to the exact
Studio CFrame provided by the user:

- **`ColorCorrectionEffect` was graded in linear space instead of
  display space.** A `+0.1` Brightness added before `*Srgb` encoding raised black to sRGB 89, all walls/shadows turned gray.
  Roblox grades the already tone-mapped frame. Fix: tone map first, gamma 2.2 conversion, grade, back to linear (`renderer/post.wgsl`). This was the dominant source of gray veil.
- **`OutdoorAmbient` not clamped to `Ambient`**, contrary to
  official docs ("*the effective OutdoorAmbient value is clamped to be greater
  than or equal to Ambient in all channels*", verified verbatim via `gh api`
  on `Roblox/creator-docs`). On MARKED, `Ambient` (139) exceeds
  `OutdoorAmbient` (70), shadowed zones were ~2.5× too dark.
  Fix in `lighting.rs`, with dedicated test.
- `ATMOSPHERE_DENSITY_SCALE` tweaked a second time (0.00265 → 0.0013) once the two bugs above were fixed, residual haze on distant walls remained too pronounced. Honest empirical compromise documented:
  DEMO_LIGHTING_MATERIALS ends up very slightly under-hazed in return
  (Studio 114/131/153 vs ours 104/116/138 on its distant plane, vs
  99/110/129 after this adjustment), a non-linear response to `Density` would
  probably be needed to tune both fixtures perfectly, left as-is for lack
  of a third real calibration point.

Verified: green gate, **1198 tests**, camera-locked capture compared to
reference Studio screen, grass/water/paving/walls now close at
first glance; remains a brightness offset on wall directly
exposed to sun (168 at Roblox vs 121 at ours), which is a distinct
topic (direct lighting/sun orientation) rather than
atmosphere, not handled here.

## 2026-09-14 (day, continuation): post-FX fidelity on a real place, and cleanup before open-source

- **Fix**: rendering of `marked.rbxl` (a real rich place, not a
  test fixture) was noticeably more blurry/washed-out than real Roblox Studio.
  Diagnosed by bisection (scripted copies via `rbxlua`, property by
  property) rather than by eye: dominant cause was neither `Haze` nor
  `DepthOfFieldEffect` (both initial suspects, which proved to have almost no
  measurable effect here), but `Atmosphere.Offset = 0`
  on this place (0.25 on the only already-calibrated fixture), never tested
  against real screenshot before. `ATMOSPHERE_DENSITY_SCALE` halved in
  consequence (`renderer/atmosphere.wgsl`), documented as an
  empirical compromise between the two now-known calibration points,
  not a verified formula (Roblox publishes none).
- **Bug found alongside**: `EnvironmentSpecularScale` did gate the
  roughness-dependent environment specular term, but not the fade of
  `Reflectance` sampling the same environment probe, a
  `BasePart.Reflectance > 0` thus reflected like a mirror even when the place
  had `EnvironmentSpecularScale = 0`. Fixed (`renderer/lighting.wgsl`).
- Verified: green gate, fresh captures of both fixtures compared to
  Studio screenshots (canyon wall recovers its warm tint instead of washed-out gray; already-faithful fixture remains unchanged).
- **Cleanup before making repo public**: overly long comments
  compressed to essentials (WHY, not full history) on a dozen
  files; any mention in comments of maintainer's private fixtures (`DEMO_LIGHTING_MATERIALS`, `marked.rbxl`, `testrust_*`) removed
  or generalized, a future contributor has no way to obtain these
  files. A whole module bore their name (`textures/sky/seams/marked.rs`)
  → renamed `real_capture.rs`.
- **Portability bug found during this pass** (not just cosmetic):
  `crates/rbx_binary/tests/shared_string_round_trip.rs` embedded
  `marked.rbxl` via `include_bytes!` on an absolute path specific to this
  machine, the crate could not compile its tests anywhere else, including CI. Replaced with runtime read behind
  `#[ignore]` + environment variable `RBX_ROUND_TRIP_FIXTURE`, on the
  same pattern already in place for `RBX_MESH_FIXTURES`/`RBX_UNION_FIXTURE`/
  `RBX_SKY_FIXTURE`. Similar test in `scene/union/tests.rs` (hard path,
  but already `#[ignore]` so no compile breakage) aligned to same variable; its name, which also contained
  `marked_rbxl`, renamed.
- Test count reference: **1197** (not 1198) from now on, the one-unit
  drop comes solely from the above test moved to `#[ignore]` opt-in, not a regression.

## 2026-09-14 (day): the viewport no longer freezes at rest

- **Fix**: the 3D view in `rbxstudio` only redrew on camera
  movement (« camera at rest = no render »), which also froze all animated content unrelated to camera, particles,
  `Trail`, `Clouds`: as soon as the user stopped interacting.
- The render thread (`workspace_view/pump.rs`) now draws continuously,
  paced to screen refresh, as long as the panel is actually
  visible, camera at rest or not, and goes completely idle (no
  render, no GPU read) only when it is not.
- Visibility detected via a new signal (`WorkspaceView::advance`/
  `painted`): the dock (`gpui_component::dock`) only mounts the active tab
  of a group, so a hidden Viewport tab never calls `render`
that is what triggers idle, with a delay of about one
  frame budget to absorb normal jitter between a frame ready and
  its actual paint by GPUI.
- Verified in real conditions: `RBX_STUDIO_STATS=1` (enabled by default in
  debug) shows 75/75 fps continuous on `DEMO_LIGHTING_MATERIALS.rbxl` with
  no input since launch, whereas before the fix no stats line
  appeared at rest (0 frames drawn). Gate unchanged,
  1198 tests.
- **Known limitation, not resolved**: nothing yet detects a
  *minimized* window specifically (no occlusion API exposed by the GPUI version used), only switch to another dock tab is
  covered. Behavior on minimize/collapse depends on compositor.

## Night of 2026-09-13 to 2026-09-14: from « viewer » to functional editor

Thirty changes, each checked (clean gate plus captures and tests) before it was marked done. Result: **1198 tests,
clean gate** (`fmt` / `clippy -D warnings` / tests).

### Format foundation
- **Binary write round-trip** (`rbx_binary::serialize`), symmetric to
  existing reader, with `SSTR` table of shared strings (MD5 deduplication). Exact round-trip verified on 4 real fixtures, including
  `marked.rbxl` (16k+ instances).
- **XML `.rbxlx`/`.rbxmx` format** (`rbx_xml`), read AND write,
  exact round-trip.
- **`rbxdump --roundtrip`**: new continuous verification tool that
  found and got two real regressions fixed tonight (see
  « Fixes » below).

### Scripting
- **`rbx_lua`** (new crate): Luau VM sandboxed (`mlua`), in-house
  DataModel (`Instance`/`game`/`workspace`), datatypes Vector3/CFrame/Color3/
  UDim2/NumberSequence/ColorSequence/Rect/PhysicalProperties/Font/Content,
  runnable in CLI (`rbxlua`) and from the editor (**Command Bar**).

### Rendering (`rbx_viewer`)
- DDS decoder (BC1/2/3) + default Roblox sky.
- `TrussPart` rendered as truss (rails + braces per `Style`).
- `UnionOperation`/`NegateOperation` legacy rendered with their **real
  original parts** (fallback via `AssetId`, ~13 rocks retrieved on
  `marked.rbxl`) rather than an empty box.
- Cast shadows for `SpotLight`/`SurfaceLight`.
- **Particles** (`ParticleEmitter`, CPU simulation + billboards,
  `NumberSequence`/`ColorSequence`).
- **`Beam`** (textured ribbons between attachments).
- **`Trail`** (implemented and tested, correctly inert as long as no
  animation moves an attachment).
- **GUI**: `ScreenGui`/`Frame`/`ImageLabel` (2D overlay), `BillboardGui`,
  `SurfaceGui` (text not handled, font render dependency
  deliberately left out).
- Procedural `Clouds` on skybox.

### Editor (`rbx_studio`)
- Explorer with **real Roblox icons** (downloaded at runtime,
  never committed) and filter of non-« browsable » services by default.
- **Selection** with highlight box in viewport.
- **Editable** Properties panel (scalar types + Vector3/Color3/UDim2/
  Enum/CFrame position).
- Instance insert/delete (Ctrl+Shift+P/F, Del).
- Rearrangeable panels (`gpui_component::dock`).
- **Save** (Ctrl+S, rewrites in original format, binary or
  XML, atomic write).
- **Undo/Redo** (Ctrl+Z/Y, `WeakDom` snapshot stack, reversal
  verified bit-for-bit).

### Texture fallback
- `rbx_assets` can fall back to Android Sober APK (if installed)
  when `content-textures2/3.zip` lacks a requested file,
  never default source, never auto-install without
  explicit caller request.

### Fixes
- **DepthOfFieldEffect**: `InFocusRadius` was treated as a diameter
  (`/ 2.0`) while official Roblox docs specify it is a radius
  on each side of `FocusDistance`. Fixed in shader and its Rust mirror,
  3 tests recalculated.
- **BlurEffect**: "first activated wins" selection replaced with "largest
  `Size` wins", conforming to official docs (only effect documented to
  detail this behavior).
- **Bloom**: `Size = 0` did not fully disable blur (1px residue); fixed to return null intensity.
- **XML `Unknown`-type**: an unknown-type blob was silently corrupted on re-read (hardcoded type_id). Replaced with honest rejection (`XmlError::Unsupported`) for any unproven case with loss,
  verified against `xml.md` spec from `rojo-rbx/rbx-dom`.
- **Missing binary `SSTR`**: `rbx_binary::serialize` wrote no
  shared string table, breaking round-trip on real files
  mixing `SharedString` and regular strings on same property.

### Compliance / Legal
- Added **non-affiliation disclaimer** at top of `README.md`.
- `class_icons.json` (Roblox icons) **removed from repo**: icons
  now fetched at runtime from already-credited `Roblox-Client-Tracker`
  mirror, cached locally, no proprietary assets committed.

### Roadmap
- Added **« Native Windows compatibility »** lead.
- Added **« Clean render capture with ray tracing »**
  lead (viewport screenshot without UI, offline path tracer), documented,
  deliberately deferred to very end.
- `ROADMAP.md` fully updated to reflect real post-night state.

### Not done / Deferred
- Interactive gizmos for translate/rotate/scale in viewport.
- GUI text (`TextLabel`/`TextButton`/`TextBox`).
- `Light.Shadows` for `PointLight`.
- Live publish via Open Cloud (Save locally is done; publish is not,
  action deemed risky for unsupervised run).
- Real CSG (decode `MeshData`/CSGMDL format, proprietary).
- Terrain, rig/animation, shimmer ForceField, refraction Glass.
