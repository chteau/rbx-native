# The rbxnative API

Scripts get a global called `rbxnative` when the game runs on our own runtime: in an exported app, and in Local Run once you pick our interface for it (Settings › Files & recovery › Play › Local Run interface). It isn't there on Roblox, so check for it first and the same place keeps working on both:

```lua
if rbxnative then
	rbxnative.CoreGui:SetTitle("Tower of Doom")
end
```

`rbxnative.CoreGui` is for LocalScripts. `rbxnative.App` can be read from anywhere. `rbxnative.Multiplayer` and `rbxnative.Chat` are in [multiplayer](multiplayer.md).

## The app

| | |
|---|---|
| `rbxnative.version` | The version of RbxNative the game runs on |
| `App.Platform` | `"Windows"`, `"macOS"`, `"Linux"`, `"Android"` or `"iOS"` |
| `App.Exported` | `true` in an app, `false` in the editor |
| `App.Title` | The game's name |
| `App:Quit()` | Closes the game. DataStores and `BindToClose` get their time first |
| `App:SetFullscreen(on)` | Does nothing on a phone, it's always full screen there |
| `App:IsFullscreen()` | |

The last three are for LocalScripts.

## Two styles

The interface comes in two styles. `RbxNative` is our own look. `Classic` is laid out the way Roblox players know it. You pick one when you export, and a script can switch it while the game runs:

```lua
rbxnative.CoreGui:SetStyle("Classic")
print(rbxnative.CoreGui:GetStyle())
```

## Your colors

`SetTheme` takes the values you want to change and leaves the rest alone. Everything on screen repaints at once. `false` puts one back to its default.

```lua
rbxnative.CoreGui:SetTheme({
	Accent = Color3.fromRGB(255, 170, 60),
	CornerRadius = 4,
	Font = Enum.Font.FredokaOne,
})
```

| Value | What it colors |
|---|---|
| `Accent`, `AccentText` | Buttons, switches, what's selected, and the text on it |
| `Background` | Behind the menu |
| `Surface`, `Raised` | Panels, and what sits on them |
| `Line` | Thin borders |
| `Text`, `Muted` | Normal text, and quieter text |
| `Danger`, `Good` | Low health and leaving, healing and success |
| `CornerRadius` | In pixels, for a whole panel. Smaller things take a share of it |
| `SurfaceTransparency` | 0 to 1 |
| `Font`, `MonoFont` | A `Font`, an `Enum.Font` or a font file |

`GetTheme()` gives you all of them. In an app, a font you didn't pack falls back to Manrope.

## Turning parts off

```lua
rbxnative.CoreGui:SetEnabled("Health", false)
```

The parts are `Menu`, `TopBar`, `Hotbar`, `Health`, `PlayerList` and `Notices`. `IsEnabled(name)` tells you if one is on. `StarterGui:SetCoreGuiEnabled` works too, like on Roblox.

The names and health bars over characters aren't one of the parts. They follow each `Humanoid`, like on Roblox: `DisplayDistanceType`, `NameDisplayDistance`, `HealthDisplayType` and the rest.

`GetInstance(name)` hands you the part's own instance, so you can move it, restyle it or put things in it. Changing the style builds new ones, so ask again after `SetStyle`.

## The menu

```lua
local CoreGui = rbxnative.CoreGui

CoreGui:SetTitle("Tower of Doom")
CoreGui:SetLogo("rbxassetid://123456")

CoreGui:AddMenuItem({
	Text = "Back to the lobby",
	Icon = "back",
	Callback = function()
		CoreGui:CloseMenu()
	end,
})
```

- `AddMenuItem({ Text, Icon, Order, KeepOpen, Callback })` adds a line. The menu closes after a click unless you set `KeepOpen`.
- `AddPage({ Name, Icon, Order, Build })` adds a whole page. `Build(frame)` fills it with your own UI. Return a function if you need to clean up when the page goes away.
- `SetPageEnabled(name, on)` hides one of the built-in pages: `Players`, `Account`, `Settings`, `Emotes` or `Controls`. `Reset` hides the reset entry.
- `OpenMenu(page)`, `CloseMenu()`, `IsMenuOpen()`, and the `MenuOpened` and `MenuClosed` events.
- `SetLogo(nil)` brings the title back.

Everything you add comes back with a `:Remove()`.

An `Icon` is an image, or the name of one of ours: `menu`, `play`, `gear`, `people`, `person`, `reset`, `leave`, `emote`, `keys`, `heart`, `close`, `back`, `check`, `bell`, `sound`, `screen`, `camera`, `star`, `shard`.

## Your own settings

They show up on the Settings page next to ours. Give one an `Id` and the player's choice is remembered between runs. Your callback hears the saved value right away.

```lua
CoreGui:AddSetting({
	Kind = "Slider",
	Id = "shake",
	Text = "Camera shake",
	Hint = "Turn it down if it makes you dizzy",
	Min = 0, Max = 1, Step = 0.1, Default = 1,
	Callback = function(value)
		workspace:SetAttribute("Shake", value)
	end,
})
```

`Kind` is `Toggle` (the default), `Slider`, `Choice` (with `Options = { "Low", "High" }`) or `Button`. What you get back has `:Get()`, `:Set(value)` and `:Remove()`.

## Ads

`rbxnative.Ads` shows ads in a phone game that was exported with them. It's always there, for LocalScripts, and where there are no ads it just says none is available. How to set them up is in [shop-and-ads.md](shop-and-ads.md#ads).

```lua
local Ads = rbxnative.Ads

button.Visible = Ads:IsAvailable("Rewarded")
Ads.AvailableChanged:Connect(function(kind, available)
	if kind == "Rewarded" then
		button.Visible = available
	end
end)

button.Activated:Connect(function()
	if Ads:ShowRewarded() then
		giveCoins(50)
	end
end)
```

| | |
|---|---|
| `Ads:IsAvailable(kind)` | Whether one can be shown right now. `kind` is `"Rewarded"` (the default) or `"Interstitial"` |
| `Ads:ShowRewarded()` | Shows an ad and waits until it's closed. `true` only if the player watched it to the end |
| `Ads:ShowInterstitial()` | Shows one between two rounds and waits. `true` if there was one. Does nothing in the first three minutes, within three minutes of another ad, or if you didn't turn these on |
| `Ads.AvailableChanged(kind, available)` | One is ready, or not anymore |
| `Ads.Closed(kind, shown, earned)` | The ad is gone and the game goes on |

In a server game the reward is given on the word of the player's app, so keep it small.

## Notices

```lua
CoreGui:Notify({
	Title = "Boss incoming",
	Text = "Get to the bridge",
	Icon = "bell",
	Duration = 6,
	Buttons = {
		{ Text = "Take me there", Callback = goToBridge },
	},
})
```

`StarterGui:SetCore("SendNotification", ...)` shows up the same way.

## Logins and AI

For games on a server of yours. [Logins and AI text](accounts-and-ai.md) has the whole story and how to set them up.

In a LocalScript:

| | |
|---|---|
| `Account:IsAvailable()` | Whether players can log in here |
| `Account:IsLoggedIn()` | `false` for a guest |
| `Account:GetProvider()` | `"Google"`, `"Apple"`, `"Discord"` or `nil` |
| `Account:GetProviders()` | A list, if they linked more than one |
| `Account:Prompt()` | Shows the Account page |
| `Account.Changed` | A login was linked, or they logged out |
| `AI:IsAvailable()` | Whether `TextGenerator` can write for this player |
| `AI:Report(text)` | Reports an answer. `false` if it isn't one of the last ten |

In a Script:

| | |
|---|---|
| `Account:IsAvailable()` | |
| `Account:IsLoggedIn(player)`, `Account:GetProviders(player)`, `Account:Prompt(player)` | |
| `Account.Changed` | Gives you the player |
| `Account.Deleting:Connect(function(userId) end)` | Somebody deleted their account: delete what you saved for them |
| `AI:IsAvailable()`, `AI:IsAvailable(player)` | Set up at all, and for this player |
| `AI.Reported` | Gives you the player and the answer's text |

Both are there in every game, so you don't have to check for them. Without a server `IsAvailable` just says `false`.
