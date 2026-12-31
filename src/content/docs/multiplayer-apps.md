---
title: "Multiplayer apps"
heading: "Play an exported game together"
description: "Friends in one player's game, or your own server. No Roblox, and no server of ours."
order: 58
---

A game you export can be played with others, outside Roblox. It runs on our own engine and our own network code. Nothing goes to Roblox, and nothing goes through a server of ours either: there isn't one. {.lead}

It's early. Try it with a few friends before you promise anything to your players.

## Pick a way to play

You pick when you export, in the **Players** part of File › Export › Export as App…, or with `--play` in a terminal:

| | What it is | Good for |
| --- | --- | --- |
| `--play solo` | One player, no network at all. This is the default | Story games, tests |
| `--play friends` | One player hosts in their own game, friends join them | Small games with friends |
| `--play server` | You run a server program, everybody joins it | Open games, saves that matter |

Your scripts are the same in all three. RemoteEvents, `Players`, DataStores and so on work like you know them. There's always one server that has the last word. In Friends mode that server is inside the host's game.

`--seats 12` is how many players fit. It's 8 if you don't say.

## Friends

```
rbxnative export MyPlace.rbxl --out games --title "My Game" --play friends
```

Give the game to your friends. Everybody needs the same export of it.

1. Start the game, open the menu (Esc), go to **Play together**.
2. Press **Let friends in**.
3. Press **Copy the invite** and send it to them.
4. They copy it, open the same page and press **Join with an invite**.

On the same Wi-Fi they don't need the invite. Your game shows up in their list.

When the host closes the game, it ends for everybody. Each friend goes back to their own game. DataStores are saved on the host's computer, so progress belongs to the host.

### A friend can't join

Two home routers often don't let two computers reach each other. We ask the router to open a port (UPnP), and many say yes. If yours says no:

- turn UPnP on in the router, or
- run a [relay](#relays), or
- use Server mode on a machine people can reach.

## Your own server

```
rbxnative export MyPlace.rbxl --out games --title "My Game" --play server \
    --server "Europe=play.example.com:7777" --server-program path/to/rbxserver
```

You get two things:

- **the game**, for your players. It has no server scripts, no ServerStorage and no ServerScriptService in it.
- **`My Game server`**, a folder for you. **Never give it away.** It has all your code.

`--server` puts a server in the players' menu. Say it again for more servers. The game goes to the first one by itself.

Exporting in the editor puts `rbxserver` in there for you: for the system you export for, or for your computer's when it's a phone game. In a terminal, build it for the system the server runs on:

```
cargo build --release -p rbx_server
```

It needs no screen, no graphics card and no sound. It goes in the server folder. Start it there:

```
./rbxserver            # runs the game
./rbxserver --check    # only says if everything is ready
```

Stop it with Ctrl+C. Scripts get their `BindToClose` first, then everything is saved.

### Three things to keep safe

- `server.key` is who your server is. Players' games look for exactly that key. Lose it and you have to export the game again. The export says where the first copy of it is.
- `saves/` has your DataStores, and who logged in with what. Back it up.
- `server.toml` may have secrets in it.

### server.toml

The server writes this file the first time, with a note on each line. Change something, then start the server again.

| Setting | What it does |
| --- | --- |
| `name` | The name in the players' list |
| `port` | The port players come in by, 7777. It's **UDP**. Open it in your firewall |
| `players` | How many fit in one room |
| `rooms` | How many rooms may run at once |
| `saves`, `logs` | The folders for DataStores and logs |
| `addresses` | Where people know the server by, for the invite it prints |
| `local_network` | Show up for players on the same network |
| `per_address` | Players from one internet address at once |
| `relay`, `relays` | See [relays](#relays) |
| `banned` | Player ids that can't come in. The log shows everybody's |
| `[chat] words` | Words to cover, see [chat](#chat) |
| `[accounts]` | [Logins](/docs/accounts-and-ai/#setting-up-logins) with Google, Apple and Discord |
| `[ai]` | [Text written by an AI](/docs/accounts-and-ai/#ai-text), and its limits |
| `[shop]` | For games that sell something, see [Shop and ads](/docs/shop-and-ads/#on-your-own-server) |
| `[secrets]` | What `HttpService:GetSecret("name")` gives your server scripts |

A room is what a server is on Roblox. When all rooms are full a new one opens, up to `rooms`. DataStores, MemoryStores and MessagingService are shared between rooms. `TeleportService` moves players between rooms, with their teleport data. Reserved servers work too. An export has one place in it, so a teleport to another place fails and says so.

Your server scripts may use `HttpService`. The players' game never can, whatever mode it is.

### Docker

Put this `Dockerfile` in the server folder, next to `rbxserver` and `game.rbxgame`:

```dockerfile
FROM debian:trixie-slim
# So HttpService can check who it talks to.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
RUN useradd --create-home game
USER game
EXPOSE 7777/udp
STOPSIGNAL SIGTERM
ENTRYPOINT ["/game/rbxserver", "/game"]
```

```
docker build -t my-game .
docker run -d --name my-game -p 7777:7777/udp -v "$PWD:/game" --stop-timeout 40 my-game
```

The folder stays outside of the image, so your key, your saves and your secrets do too. The `game` user has to be allowed to write in it (its id is 1000). Build `rbxserver` on the same Debian or an older one, or it won't start in there. `--stop-timeout` gives the game time to save.

## Relays

A relay is a small server both players can reach. It helps them find each other, and passes their data on when nothing else works. It can't read any of it: everything is encrypted between the players.

You don't need one if:

- everybody is on the same network, or
- your server's port is open to the internet.

There's no relay built in and we don't run one. You can run your own. It's the one from [iroh](https://github.com/n0-computer/iroh), the network library we use:

```
cargo install iroh-relay --version "~1.3" --features server
iroh-relay --config-path relay.toml
```

```toml
# relay.toml
enable_quic_addr_discovery = true

[tls]
cert_mode = "LetsEncrypt"
hostname = ["relay.example.com"]
contact = "you@example.com"
cert_dir = "certs"
prod_tls = true
```

It needs a domain name and ports 80 and 443 (TCP) and 7842 (UDP). Then export the game with `--relay https://relay.example.com`. For `rbxserver`, also set `relay = true` in `server.toml`.

By default a relay helps anybody who knows its address. Look at `access` in iroh's own documentation if yours gets used by strangers.

## Who players are

Everybody starts as a guest. The first time somebody plays, their game makes a key and keeps it beside their saves. The key proves it's them, so nobody can take another player's place.

`Player.UserId` comes from that key. It's a big number, far above any Roblox id, so the two never mix. Each game has its own key, so two games can't tell it's the same person.

If somebody loses the key (a new computer, a deleted folder), they're a new player, unless they logged in before. On your own server players can [log in with Google, Apple or Discord](/docs/accounts-and-ai/) and be the same player on every device. Nobody has to, and it's off until you set it up.

Players choose their own name, and two can have the same one. Use `UserId` in your scripts, never the name.

## Chat

Players can always say a few ready-made things: hi, follow me, thank you and so on.

Writing text is **off** until something looks at it. Two ways to turn it on:

**A filter in your game.** It runs on the server and gives back what the others may read, or nil for nothing:

```lua
-- in a Script
rbxnative.Chat:SetFilter(function(text, player)
    return myFilter(text)
end)
```

If your filter fails, the message isn't sent.

**A word list** in `server.toml`:

```toml
[chat]
words = ["badword", "worse word"]
```

Those get covered with `###`. Be honest with yourself here: a word list misses a lot. It's fine among friends of friends. It isn't enough for a game with children you don't know.

Everybody can mute, block and report from the player list. Muting lasts for this session. Blocking stays, and somebody you blocked can't join a game you host. A report is written in the server's log, and your scripts hear about it:

```lua
rbxnative.Multiplayer.Reported:Connect(function(player, reported, reason)
    -- tell somebody
end)
```

If you put a chat in an app store, they ask for all of this: filtering, blocking, reporting, and somebody who answers.

## From your scripts

In a LocalScript:

```lua
local multiplayer = rbxnative.Multiplayer

multiplayer:GetMode()     -- "Solo", "Friends" or "Server"
multiplayer:GetState()    -- "Alone", "Opening", "Hosting", "Joining", "Playing" or "Lobby"
multiplayer:Host()        -- let friends in (Friends only)
multiplayer:GetInvite()   -- the invite, or nil
multiplayer:Join(code)    -- an invite, or a Code from GetServers
multiplayer:Leave()       -- stop hosting, or leave
multiplayer:GetServers()  -- { { Name, Players, MaxPlayers, Ping, Nearby, Code } }
multiplayer.Changed:Connect(function(state) end)
```

`GetServers` gives what's known so far and looks for more. Call it again a second later.

In a Script there's `GetMode()`, `Reported` and `rbxnative.Chat:SetFilter(filter)`.

`Player:GetNetworkPing()` is the real thing. To hide our chat, use `rbxnative.CoreGui:SetEnabled("Chat", false)`, or turn the Chat CoreGui off as usual.

`rbxnative` isn't there on Roblox. Check `if rbxnative then` in a place you also publish.

## Trying it by yourself

Start the game twice on one computer. The second window is a second player, always the same one. Both find each other in the list.

You can also start a game straight into it:

```
"My Game" --host
"My Game" --join play1abc...
```

To see how your place does with a crowd, there's a test that brings bots over real connections, slow and lossy on purpose:

```
cargo run --release -p rbx_multiplayer --example crowd -- \
    --players 16 --seconds 60 --ping 80 --loss 2 MyPlace.rbxl
```

## What's safe and what isn't

What we take care of:

- Everything between players is encrypted.
- The server decides. A player's game can only move what it owns, like on Roblox.
- A message that makes no sense, or too many of them, gets that player thrown out. The server and the others go on.
- A player's game only ever runs the scripts it came with. A host can't send code to a friend.
- A solo game still has no network at all.

What we can't:

- **Friends mode trusts the host.** They have the whole game on their computer and can change their DataStores. Use Server mode if a leaderboard has to mean something.
- **Direct connections show internet addresses.** The host sees those of their friends, and friends see the host's. Only give invites to people you're fine with.
- **Check your RemoteEvents.** Somebody can send anything through them, exactly like on Roblox.
- Nothing here stops a real attack on your server's connection. Your hosting has to.
- We don't look for cheats.

## What's not done

- Everybody gets all moving parts, near or far. A big place with a lot going on uses a lot of data.
- Changing terrain while people play sends all of the terrain again. Do it rarely.
- Somebody who joins in the middle of a looping animation doesn't see it until it starts again.
- Clips registered by a server script while the game runs (`RegisterAnimationClip`) don't reach the players.
- A LocalScript can't start a teleport. Do it on the server.
- Purchases only work on phones, in a game on your own servers. With friends and on computers they're always answered "not bought". See [Shop and ads](/docs/shop-and-ads/).
- If the host leaves, nobody takes over.
- If a server crashes, the last seconds of DataStore changes can be lost. A normal stop loses nothing.
- Everybody needs the same export. A new version of the game means a new download for all, and the server too.
- **On phones:** there's no keyboard for our text boxes, so you join by pasting an invite or from the list, and you talk with the phrases. iPhones can't paste an invite yet, and Apple has to give you a permission (multicast) before the Wi-Fi list works there. Some Android phones don't show up in the list when they host. An invite works.
