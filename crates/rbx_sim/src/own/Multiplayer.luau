-- `rbxnative.Multiplayer`: where this player's game stands with others, and
-- the ways to change it. The engine does the work; this asks and hears.

local Signal = import("Signal")

local setup = host.setup

local Together = {
	-- { state, seats, ping, invite, name, userId, host, nearby, servers,
	--   blocked, notice }: what the engine last said.
	now = { state = "Alone" },
	on = setup.mode ~= "Solo",
	muted = {},
}

local Multiplayer = {}
Together.api = Multiplayer
local sayChanged
-- Hears the new state: "Alone", "Opening", "Hosting", "Joining", "Playing",
-- or "Lobby" where no server has the player yet.
Multiplayer.Changed, sayChanged = Signal.new()

local function possible(name, mode)
	if setup.mode == mode or (mode == nil and Together.on) then
		return true
	end
	warn(`Multiplayer:{name} does nothing here: export the game with {if mode == "Friends" then "friends" else "multiplayer"} to use it`)
	return false
end

-- "Solo", "Friends" or "Server", as chosen when the game was exported.
function Multiplayer:GetMode()
	return setup.mode
end

function Multiplayer:GetState()
	return Together.now.state
end

-- Opens this game to friends.
function Multiplayer:Host()
	if possible("Host", "Friends") then
		host.request("Host")
	end
end

-- Goes to another game: an invite, an address, or a Code of `GetServers`.
function Multiplayer:Join(code)
	if type(code) ~= "string" then
		error(`Join takes an invite, not a {typeof(code)}`, 2)
	end
	if possible("Join") then
		host.request("Join", code)
	end
end

-- Closes the game to friends, or leaves someone else's.
function Multiplayer:Leave()
	if possible("Leave") then
		host.request("Together")
	end
end

-- What a friend needs to join, while there is something to join.
function Multiplayer:GetInvite()
	return Together.now.invite
end

-- The games there are: { { Name, Players, MaxPlayers, Ping, Nearby, Code } }.
-- Asking also looks for them, so ask again for what turned up.
function Multiplayer:GetServers()
	local list = {}
	if Together.on then
		host.request("Look")
	end
	for kind, games in { nearby = Together.now.nearby or {}, servers = Together.now.servers or {} } do
		for _, one in games do
			if one.players then
				table.insert(list, {
					Name = one.name,
					Players = one.players,
					MaxPlayers = one.seats,
					Ping = one.ping,
					Nearby = kind == "nearby",
					Code = one.code,
				})
			end
		end
	end
	return list
end

table.freeze(Multiplayer)

-- The interface's side -------------------------------------------------------

function Together.mute(userId, on)
	Together.muted[userId] = if on then true else nil
	host.mute(userId, on)
end

local heard = 0
local blocked = {}

-- Takes in `state.together`; gives what to tell the player, once.
function Together.update(now)
	if not now then
		return nil
	end
	local before = Together.now
	-- On a server a login decides who they are, not this device alone.
	local player = game:GetService("Players").LocalPlayer
	if now.state == "Playing" and player then
		now.userId = player.UserId
	end
	Together.now = now
	-- Blocking mutes, and no longer blocking unmutes; muting alone is left.
	local listed = {}
	for _, one in now.blocked or {} do
		listed[one.userId] = true
		if not blocked[one.userId] then
			Together.mute(one.userId, true)
		end
	end
	for userId in blocked do
		if not listed[userId] then
			Together.mute(userId, false)
		end
	end
	blocked = listed
	if before.state ~= now.state or before.invite ~= now.invite then
		sayChanged(now.state)
	end
	if now.notice and now.notice.id > heard then
		heard = now.notice.id
		return now.notice.text
	end
	return nil
end

return Together
