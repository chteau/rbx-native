# Logins and AI text in your game

This is for games you export with `--play server`: the ones played on a server you run (see [multiplayer](multiplayer.md)). Two things get possible there:

- players can **log in** with Google, Apple or Discord, so they're the same player on every device
- your scripts can have **text written by an AI** with Roblox's `TextGenerator`, with your key staying on your server

Solo games and games among friends have neither. There's no server of yours in them, so there's nobody to keep a secret.

Everything here was written from the companies' own documentation and tried against a made-up company, never against the real ones. Try each login yourself before you give the game to anybody.

- [How a login works](#how-a-login-works)
- [Setting up logins](#setting-up-logins): [Google](#google), [Apple](#apple), [Discord](#discord)
- [Deleting an account](#deleting-an-account)
- [AI text](#ai-text)
- [Keys left in your place](#keys-left-in-your-place)
- [Voices](#voices)
- [A privacy policy to start from](#a-privacy-policy-to-start-from)

## How a login works

Everybody starts as a guest. Nobody ever has to log in, and your game should never ask before it's useful.

1. The player opens **Account** in the menu and picks a login.
2. Their own browser opens on the company's page. Never a window inside of the game.
3. The browser comes back to your server's page and shows six digits.
4. They type those in the game. Done.

The digits look like an extra step, but they're what stops somebody from sending your player a link and getting into their account with it.

What your server keeps is the player's id at that company, a string like `110169484474386276334`, and which player that is in your game. No name, no email, no token. It never asks for them either.

**Same player everywhere.** Somebody who logs in on a second device gets the `UserId` and the saves of the first one. The game puts them in again for that, which takes a second.

**Two sets of progress.** If they already played as a guest on the second device, the game asks which one to keep:

- *Keep the account's*: what this device has is put aside, and comes back when they log out.
- *Keep this device's*: the account goes on with it. What the account had before stays on your server until they delete the account, but there's no button to get it back.

Somebody who has only been there for two minutes and isn't in any DataStore isn't asked.

## Setting up logins

You need a name for your server that browsers can open, with https. An IP address won't do: Google and Apple refuse them. These steps use `play.example.com`.

### 1. Pick the logins when you export

In **Players** of File › Export › Export as App…, or:

```
rbxplayer export MyPlace.rbxl --out games --title "My Game" --play server \
    --server "Europe=play.example.com:7777" --login google,apple,discord
```

**On iOS, Apple's login has to be there** beside Google's or Discord's. That's the App Store's rule (guideline 4.8). The export adds it by itself, and an iPhone offers no login at all as long as your server doesn't have Apple's set up. `rbxserver --check` says so too.

### 2. Give the server an address

In `server.toml`, either with a web server in front that does the https:

```toml
[accounts]
address = "https://play.example.com"
listen = "127.0.0.1:8480"
proxy = true
contact = "you@example.com"
privacy = "https://example.com/privacy"
```

With [Caddy](https://caddyserver.com) that's two lines, and it gets the certificate for you:

```
play.example.com {
	reverse_proxy 127.0.0.1:8480
}
```

or without one, with a certificate of your own:

```toml
[accounts]
address = "https://play.example.com"
listen = "0.0.0.0:443"
certificate = "certificate.pem"   # the whole chain
key = "key.pem"
```

The server looks at both files again by itself, so a renewed certificate needs no restart. This port is **TCP**, unlike the game's.

`proxy = true` makes the server believe what the web server says about who's asking. Only set it when nobody else can reach that port.

| Setting | What it does |
| --- | --- |
| `address` | Where browsers find it. `http://localhost:8480` works for trying Google and Discord on your own computer |
| `listen` | The address and port the page listens on |
| `certificate`, `key` | PEM files, from the server's folder |
| `proxy` | A web server in front does the https |
| `contact` | Shown on the page to delete an account. Google Play wants to see who runs the game |
| `privacy` | Your privacy policy. The game links to it on the Account page |

In Docker, also publish the page's port, and listen on `0.0.0.0` inside of the container.

### 3. Set up each company

`rbxserver --check` prints the exact return address for each. They have to match to the letter.

#### Google

1. Open the [Google Cloud console](https://console.cloud.google.com/) and make a project.
2. Fill in the consent screen (Google Auth Platform › Branding): the game's name, your email, your privacy policy. The audience is **External**.
3. Under **Clients**, create a client. The type is **Web application**, even if your game is for phones: it's your server that talks to Google.
4. Add `https://play.example.com/back/google` under **Authorized redirect URIs**.
5. Copy the id and the secret:

```toml
[accounts.google]
client_id = "1234-abc.apps.googleusercontent.com"
client_secret = "..."
```

6. Publish the app under **Audience**. As long as it's in testing, only the people you list there can log in.

The game only asks for `openid`, the smallest thing there is. I couldn't find Google saying in writing that this is fine without `email` or `profile`, so look at that first if Google shows an error.

#### Apple

You need a paid Apple developer account. It's the longest of the three.

1. In [Certificates, Identifiers & Profiles](https://developer.apple.com/account/resources/identifiers/list), make an **App ID** for your game, or open the one it has, and turn on **Sign in with Apple**.
2. Make a **Services ID**, like `com.you.game.login`. Turn on Sign in with Apple, press Configure, pick that App ID, and fill in:
   - domain: `play.example.com`
   - return URL: `https://play.example.com/back/apple`
3. Under **Keys**, make a key with Sign in with Apple, for the same App ID. Download it. You only can once. It's named `AuthKey_ABCDE12345.p8`, and those ten characters are the key's id.
4. Put the file in the server's folder. Your team's id is at the top right of the page.

```toml
[accounts.apple]
services_id = "com.you.game.login"
team_id = "ABCDE12345"
key_id = "ABCDE12345"
key_file = "AuthKey_ABCDE12345.p8"
```

Apple's login doesn't work on localhost.

#### Discord

1. Make an application in the [developer portal](https://discord.com/developers/applications).
2. Under **OAuth2**, add the redirect `https://play.example.com/back/discord`.
3. Copy the client id and the client secret:

```toml
[accounts.discord]
client_id = "123456789012345678"
client_secret = "..."
```

The game asks for `identify`. That lets it see the player's id, and Discord also sends their name and picture along with it. Those are thrown away.

### 4. Check, then try

```
./rbxserver --check
```

It names what's missing, which login the game shows but the server doesn't have, and the other way around.

Then log in once with each, on a computer and on a phone. Take the wrong digits once, and cancel once.

### Keep safe

`server.toml` and the `.p8` file are now worth stealing. So is `saves/accounts.json`: it says which player belongs to which login. It's in `saves/` so your backup has it. Lose it and everybody who logged in is a stranger.

If a secret got out, make a new one at the company, put it in `server.toml` and start the server again. Players stay who they are.

## Logins from your scripts

In a LocalScript:

```lua
local Account = rbxnative.Account

Account:IsAvailable()   -- whether this game has logins on this device
Account:IsLoggedIn()
Account:GetProvider()   -- "Google", "Apple", "Discord", or nil for a guest
Account:GetProviders()  -- all of them, if they linked more than one
Account:Prompt()        -- shows the Account page
Account.Changed:Connect(function() end)
```

In a Script it's the same with a player:

```lua
rbxnative.Account:IsLoggedIn(player)
rbxnative.Account:GetProviders(player)
rbxnative.Account:Prompt(player)
rbxnative.Account.Changed:Connect(function(player) end)
```

That's all scripts ever learn. There's no way to get a name, an email or a token, not even on the server.

Don't lock the game behind a login. Apple refuses games that do so without a good reason.

## Deleting an account

The App Store and Google Play both want this, so it's there:

- **in the game**: Account › Delete my account. It asks once more.
- **on the web**, for somebody who doesn't have the game any more: `https://play.example.com/delete`. That's the address Google Play asks for in the Data safety form.

Deleting unlinks the login right away. **What your game saved is yours to delete**, because only your scripts know which keys belong to a player:

```lua
-- in a Script
local DataStoreService = game:GetService("DataStoreService")
local saves = DataStoreService:GetDataStore("Saves")
local scores = DataStoreService:GetOrderedDataStore("Scores")

if rbxnative then
	rbxnative.Account.Deleting:Connect(function(userId)
		saves:RemoveAsync(`player_{userId}`)
		scores:RemoveAsync(tostring(userId))
	end)
end
```

- The player may be long gone, so you get their `UserId` and not the player.
- Connect it when the script starts, not after something else happened.
- It's called about twenty seconds after they left, so what your game saves on the way out is gone too.
- If your function fails, it's called again five minutes later, and after a restart, until it doesn't.
- If nothing is connected, the log says so and the server asks again the next time it starts. The page promises the player that their saves are deleted, so please connect it.
- Copies you made outside of the game (backups, webhooks) are yours to think of.

With Apple, the account in the player's settings (Sign in with Apple) stays listed until they remove it there. The server ends the access it just got, and keeps no token it could end later.

## AI text

Roblox's `TextGenerator` works in a game on your server. The script is the same as on Roblox:

```lua
-- in a Script
local writer = Instance.new("TextGenerator")
writer.SystemPrompt = "You are a grumpy blacksmith. Answer in two sentences."

local function answer(player, words)
	writer:SetAttribute("Player", player.UserId)
	local fine, result = pcall(writer.GenerateTextAsync, writer, {
		UserPrompt = words,
		MaxTokens = 200,
	})
	if fine then
		return result.GeneratedText, result.ContextToken
	end
	return "Hm. Busy. Come back later."
end
```

Always have a written line for when it doesn't work. A company is down now and then, limits get reached, and players say no.

### Turning it on

Get a key from the company, then in `server.toml`:

```toml
[ai]
provider = "anthropic"
company = "Anthropic"
model = "claude-opus-5-6"
secret = "ai_key"

[secrets]
ai_key = { value = "...", domain = "api.anthropic.com" }
```

or for OpenAI, and for everybody whose API is like theirs:

```toml
[ai]
provider = "openai"
company = "Example"
model = "the-model-you-picked"
secret = "ai_key"
url = "https://api.example.com/v1"
```

Leave `url` out for OpenAI itself. A model on the same machine works too: `url = "http://localhost:11434/v1"`, and no `secret`.

The key never leaves the server. Your server scripts can read it with `HttpService:GetSecret`, like every line in `[secrets]`, so keep an eye on scripts you didn't write.

| Setting | What it does | If you don't say |
| --- | --- | --- |
| `provider` | `"anthropic"` or `"openai"`: which kind of API it is | off |
| `company` | Who the words go to. Players read this name | |
| `model` | The model's name, as the company writes it | |
| `secret` | Which line of `[secrets]` has the key | |
| `url` | Another address, up to the part before `/messages` or `/chat/completions` | the company's own |
| `per_minute`, `per_day` | Requests for one player | 6, 100 |
| `day_total` | Requests for everybody in a day | 2000 |
| `longest_prompt` | Characters in a `UserPrompt` | 4000 |
| `longest_answer` | Tokens, also when a script asks for more | 500 |
| `seconds` | How long an answer may take | 45 |
| `effort` | How much the model thinks first, if it can | the model's own |
| `sampling` | Send `Temperature`, `TopP` and `Seed` on | `false`: many models refuse them |

**You pay for every answer.** `day_total` is your safety belt. Set a spending limit at the company too.

`Temperature`, `TopP` and `Seed` do nothing with Anthropic. When something goes wrong, `GenerateTextAsync` throws like it does on Roblox. The words of the errors are our own: Roblox doesn't document theirs.

### Players are asked first

Before the first time a player's words go to that company, the player gets a question that names it. Apple wants that (guideline 5.1.2), and it's fair anyway. Your script just waits for the answer, up to a minute. Without a yes, `GenerateTextAsync` throws.

They're only asked once, and can change it on the Account page. If you change `company`, everybody is asked again.

For that the server has to know whose words they are:

- `writer:SetAttribute("Player", player.UserId)`: this player's. Do this.
- `writer:SetAttribute("Player", 0)`: nobody's, you wrote all of it.
- without the attribute, everybody in the server has to have said yes.

Set it right before each request if one `TextGenerator` is used for several players. And be honest with `0`: a player's name counts as something about them.

### Asking if it's there

```lua
rbxnative.AI:IsAvailable()        -- LocalScript: for this player
rbxnative.AI:IsAvailable(player)  -- Script
```

It's `false` in solo games, among friends, when you didn't set it up, and when the player said no. Use your written lines then. One who wasn't asked yet counts as `true`.

### Reporting an answer

Google Play wants players to be able to report what an AI wrote, without leaving the game. The last ten answers are on the Account page, and pressing one reports it. Better: put a small button next to the answer in your own interface.

```lua
rbxnative.AI:Report(text)  -- LocalScript: the answer as it was shown
```

```lua
-- in a Script
rbxnative.AI.Reported:Connect(function(player, text)
	-- tell somebody
end)
```

Reports are in the server's log too. Read them.

A model says odd things sometimes, and players will try to make it. Say in `SystemPrompt` what it may talk about, never put secrets in there, and don't let an answer decide something that matters, like giving out items.

## Keys left in your place

Whoever has your game can read everything in it. So the export looks through all scripts, values and attributes for things like API keys, tokens, webhooks and private keys, and stops when it finds one:

```
there are keys in the place, and whoever has the game can read them:
  ServerScriptService.Shop, line 12: an OpenAI key [3fa94c1b07]
```

It never prints the key itself. Take it out, and **make a new one at the company**: the old one was in a file, and maybe in Roblox's version history.

On your own server it belongs in `[secrets]` of `server.toml`, and the script gets it with `HttpService:GetSecret("name")`. It looks in server scripts too, though players don't get those: a secret in your code ends up in backups and screenshots.

If it's no key, press **This is no key** in the export window, or in a terminal pass what's in the brackets:

```
rbxplayer export MyPlace.rbxl --not-a-key 3fa94c1b07 ...
```

That only counts for that exact text. It knows the usual shapes, not all of them. A password in plain words looks like any other word.

## Voices

`AudioTextToSpeech` works in every exported game, without a server and without the internet. English is spoken by our own two voices, the same on every system. For the voice ids of other languages (101 to 1002: Spanish, German, Italian, French, Chinese, Hindi, Japanese, Arabic, Korean, Portuguese) the game asks the player's system:

| System | What speaks | |
| --- | --- | --- |
| Linux | speech-dispatcher with eSpeak NG, if it's installed | |
| Windows | The voices in Settings › Time & language › Speech | not tested yet |
| macOS | The system's voices | not tested yet |
| Android | The phone's text-to-speech | tried on an emulated phone |
| iOS | The phone's voices | not tested yet |

If the system has no voice for the language, our English ones read it, which sounds wrong. A game that depends on speech should show the words too.

A system's voice speaks the first 300 characters, as many as Roblox does. It sounds different on every system.

## A privacy policy to start from

**This isn't legal advice, and I'm not a lawyer.** It's what an RbxNative game with logins and AI text does by itself, in words you can change. Your scripts may well do more: save a chat, count visits, call a website. That has to be in there too. The rules depend on where you and your players are, and get a lot stricter when children play. Have somebody look at it who knows.

Take out what your game doesn't have, and fill in what's in [ ].

> # Privacy policy of [game]
>
> [Game] is made and run by [your name or company], [address]. Questions, or anything you want to know or have deleted: [email].
> Last changed: [date]
>
> **What we keep**
>
> - *A key and a number for your device.* The game makes a key the first time you play, and your player number comes from it. We need it to know it's you.
> - *Your progress*: [what your game saves, like level, items and settings].
> - *The name you picked*, while you play and in the server's log.
> - *If you log in*: your account's id at Google, Apple or Discord, and nothing else from there. We don't ask for your name or email. Discord sends your public profile along with the id, and we throw that away.
> - *Your internet address*, while you're connected, to run the game and stop abuse. [If your server or web server writes it to a log: say so, and for how long.]
> - *Reports*: if you report a player or an AI answer, what you reported and who it was about.
>
> **What others see**
>
> Other players see your name and what you do and write in the game. [If chat is on: your messages go through a filter first.]
>
> **AI**
>
> [Character or feature] uses an AI from [company]. If you say yes to it, what you write to it is sent to [company] to get an answer, under their own rules: [link to their privacy policy]. Your login isn't sent along. We ask you before the first time, and you can change your mind in the menu under Account.
>
> **Where it is, and who else has it**
>
> The game's server is at [hosting company] in [country]. We don't sell anything about you and we show no ads. [If you do: say so here.]
>
> **How long**
>
> We keep your account and progress until you delete them [or haven't played for ...]. Logs are deleted after [time], backups after [time].
>
> **Deleting your account**
>
> In the game: menu, Account, Delete my account. Without the game: [https://play.example.com/delete]. That deletes the link to your login and everything the game saved for you. [What you have to keep, and why.] In backups it's gone after [time].
>
> If you logged in with Apple, you can also remove the game in your device's settings under Sign in with Apple. Google and Discord have a page like that in their settings too.
>
> **Your rights**
>
> [Depends on where your players are. In the EU: to see what we have, have it corrected or deleted, take it with you, object, and complain to an authority. Also say why you may keep each thing, like running the game they asked for, or their consent.]
>
> **Children**
>
> [Whom the game is for, and what you do about players under 13 (USA) or 16 (parts of the EU).]

Put it on a web page, set `privacy` in `server.toml` to its address, and give the same address to the app stores. They also ask what you collect in a form of their own (App Privacy, Data safety). The list above is what goes in there: user id, gameplay content, and other messages if you use AI.
