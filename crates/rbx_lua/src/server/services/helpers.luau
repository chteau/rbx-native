--!nonstrict
-- The smaller helpers of Debris, Players, Player and RunService that a
-- Local Run answers by itself: one machine, friends and groups as the web
-- tells the editor's signed-in user, no network delay. Members not listed here fall through
-- to the engine's own.
local host = ...

local M = {}

local function fail(message)
	error(message, 0)
end

local function userId(value)
	-- Like any number argument, a numeric string converts ("123").
	if type(value) == "string" and tonumber(value) then
		value = tonumber(value)
	end
	if type(value) ~= "number" then
		fail("Unable to cast " .. (value == nil and "nil" or typeof(value)) .. " to int64")
	end
	return value
end

-- The friends of `user` as the web tells the editor's signed-in user
-- ({ id, name, displayName } each, kept for the run). Test players (ids
-- below 1) and a run without a sign-in have none, as Studio's test
-- players.
local friendsKept = {}
local function friendsOf(user)
	if user < 1 or not host.signed_in() then
		return {}
	end
	if friendsKept[user] then
		return friendsKept[user]
	end
	local ok, found = pcall(host.web_signed, "https://friends.roblox.com/v1/users/" .. user .. "/friends", "Players:GetFriendsAsync()")
	local list = {}
	local missing = {}
	for _, entry in (ok and type(found) == "table" and found.data) or {} do
		local friend = { id = entry.id, name = entry.name, displayName = entry.displayName }
		if friend.name == nil or friend.name == "" then
			table.insert(missing, friend)
		end
		table.insert(list, friend)
	end
	-- The friends API may leave the names out: the users API has them.
	for from = 1, #missing, 100 do
		local ids = {}
		for i = from, math.min(from + 99, #missing) do
			table.insert(ids, missing[i].id)
		end
		local okNames, names = pcall(host.web, "https://users.roblox.com/v1/users", "POST", host.encode({ userIds = ids, excludeBannedUsers = false }), "Players:GetFriendsAsync()")
		local byId = {}
		for _, user in (okNames and type(names) == "table" and names.data) or {} do
			byId[user.id] = user
		end
		for i = from, math.min(from + 99, #missing) do
			local user = byId[missing[i].id]
			missing[i].name = user and user.name or ""
			missing[i].displayName = user and user.displayName or missing[i].name
		end
	end
	friendsKept[user] = list
	return list
end

-- Who of `user`'s friends is online, as the presence API tells the
-- signed-in user about their own friends.
local function onlineFriends(user)
	if user < 1 or not host.signed_in() then
		return {}
	end
	local ok, found = pcall(host.web_signed, "https://friends.roblox.com/v1/users/" .. user .. "/friends/online", "Player:GetFriendsOnlineAsync()")
	return (ok and type(found) == "table" and found.data) or {}
end

local DEBRIS = {}

function DEBRIS.AddItem(_, item, lifetime)
	if item == nil then
		return
	end
	if typeof(item) ~= "Instance" then
		fail("Argument 1 missing or nil")
	end
	lifetime = tonumber(lifetime) or 10
	-- Debris sweeps on its own clock: an item given 0 is still there after
	-- one task.wait() and gone within a tenth of a second, as in Roblox.
	task.delay(math.max(lifetime, 1 / 30), function()
		pcall(item.Destroy, item)
	end)
end

local PLAYERS = {}

local function playerById(players, id)
	for _, p in players:GetPlayers() do
		if p.UserId == id then
			return p
		end
	end
end

function PLAYERS.GetNameFromUserIdAsync(self, id)
	id = userId(id)
	local p = playerById(self, id)
	if p then
		return p.Name
	end
	if id < 0 then
		return "Player" .. -id
	end
	return host.user_name(id)
end

function PLAYERS.GetUserIdFromNameAsync(self, name)
	if type(name) ~= "string" then
		fail("Unable to cast " .. typeof(name) .. " to string")
	end
	for _, p in self:GetPlayers() do
		if string.lower(p.Name) == string.lower(name) then
			return p.UserId
		end
	end
	return host.user_id(name)
end

-- The user's real groups, as the web reports them (cached for offline
-- runs). Test players (ids below 1), a failed request and a run without
-- web lookups have none.
local function web(url, context)
	local ok, found = pcall(host.web, url, "GET", nil, context)
	return if ok and type(found) == "table" then found else {}
end

local function roleIn(user, group)
	if user < 1 or not host.web_lookups() then
		return nil
	end
	local found = web("https://groups.roblox.com/v2/users/" .. user .. "/groups/roles", "Player:IsInGroupAsync()")
	for _, entry in found.data or {} do
		if entry.group and entry.group.id == group then
			return entry.role
		end
	end
	return nil
end

function PLAYERS.GetFriendsAsync(self, id)
	id = userId(id)
	local list = {}
	for _, friend in friendsOf(id) do
		local here = playerById(self, friend.id) ~= nil
		table.insert(list, { Id = friend.id, Username = friend.name, DisplayName = friend.displayName, IsOnline = here })
	end
	task.wait()
	return host.pages("FriendPages", list, 50)
end

-- A web call on Roblox: it yields, so a script that fetches one inside a
-- RemoteEvent handler sees what arrived alongside the event first. The app
-- looks avatars up on the side; `method` answers nil until it has.
local function awaited(self, method, ...)
	local found
	repeat
		task.wait()
		found = self[method](self, ...)
	until found
	return found
end

function PLAYERS.GetHumanoidDescriptionFromUserId(self, id)
	return awaited(self, "GetHumanoidDescriptionFromUserId#fetch", userId(id))
end

function PLAYERS.GetHumanoidDescriptionFromUserIdAsync(self, id)
	return self:GetHumanoidDescriptionFromUserId(id)
end

-- Yields, as Roblox's does: the build is a web call there.
function PLAYERS.CreateHumanoidModelFromDescription(self, description, rigType)
	return awaited(self, "CreateHumanoidModelFromDescription#build", description, rigType == Enum.HumanoidRigType.R6)
end

function PLAYERS.CreateHumanoidModelFromDescriptionAsync(self, description, rigType, assetTypeVerification)
	return self:CreateHumanoidModelFromDescription(description, rigType, assetTypeVerification)
end

function PLAYERS.CreateHumanoidModelFromUserIdAsync(self, id)
	return self:CreateHumanoidModelFromDescription(self:GetHumanoidDescriptionFromUserId(userId(id)))
end

function PLAYERS.CreateHumanoidModelFromUserId(self, id)
	return self:CreateHumanoidModelFromUserIdAsync(id)
end

function PLAYERS.GetCharacterAppearanceInfoAsync(_, id)
	userId(id)
	return { assets = {}, bodyColors = {}, scales = {}, playerAvatarType = "R15", emotes = {} }
end

function PLAYERS.GetUserThumbnailAsync(_, id)
	return "rbxthumb://type=AvatarHeadShot&id=" .. userId(id) .. "&w=150&h=150", true
end

local PLAYER = {}

local function rootOf(player)
	local character = player.Character
	return character and (character:FindFirstChild("Head") or character.PrimaryPart)
end

function PLAYER.DistanceFromCharacter(self, point)
	if typeof(point) ~= "Vector3" then
		fail("Unable to cast " .. typeof(point) .. " to Vector3")
	end
	local root = rootOf(self)
	return root and (root.Position - point).Magnitude or 0
end

-- What the player joined with: a teleport's data and source place, when
-- the run started from one (see teleport.luau).
function PLAYER.GetJoinData(self)
	local data = { GameJoinContext = {}, LaunchData = "" }
	local arrival = host.arrival(self.UserId)
	if arrival then
		data.SourcePlaceId = arrival.source
		data.SourceGameId = ""
		if arrival.data ~= nil then
			data.TeleportData = host.decode(arrival.data)
		end
	end
	return data
end

function PLAYER.GetNetworkPing(self)
	return host.network_ping(self)
end

function PLAYER.HasAppearanceLoaded(self)
	return self.Character ~= nil
end

function PLAYER.IsVerified(_)
	return false
end

function PLAYER.Move(self, direction, relativeToCamera)
	local character = self.Character
	local humanoid = character and character:FindFirstChildOfClass("Humanoid")
	if humanoid then
		humanoid:Move(direction, relativeToCamera)
	end
end

-- Extra streaming foci, which the session streams around too.
local foci = {}
local function setFoci(player, change)
	local id = host.id(player)
	local list = foci[id] or {}
	foci[id] = list
	change(list)
	local ids = {}
	for _, part in list do
		table.insert(ids, host.id(part))
	end
	host.set_replication_foci(player, ids)
end
function PLAYER.AddReplicationFocus(self, part)
	if typeof(part) ~= "Instance" or not part:IsA("BasePart") then
		fail("Unable to cast value to Object")
	end
	setFoci(self, function(list)
		if not table.find(list, part) then
			table.insert(list, part)
		end
	end)
end
function PLAYER.RemoveReplicationFocus(self, part)
	setFoci(self, function(list)
		local i = table.find(list, part)
		if i then
			table.remove(list, i)
		end
	end)
end

-- The session streams the area in for the player's client (at once when
-- streaming is off) and says when it's there; a timeout gives up waiting.
function PLAYER.RequestStreamAroundAsync(self, position, timeout)
	if typeof(position) ~= "Vector3" then
		fail("Unable to cast " .. typeof(position) .. " to Vector3")
	end
	local id = host.stream_request(self, position.X, position.Y, position.Z)
	local started = host.clock()
	while not host.stream_done(id) do
		if timeout and host.clock() - started >= timeout then
			return
		end
		task.wait()
	end
end

function PLAYER.LoadCharacterAsync(self)
	self:LoadCharacter()
end

function PLAYER.IsFriendsWithAsync(self, id)
	id = userId(id)
	task.wait()
	for _, friend in friendsOf(self.UserId) do
		if friend.id == id then
			return true
		end
	end
	return false
end

function PLAYER.IsInGroupAsync(self, id)
	return roleIn(self.UserId, userId(id)) ~= nil
end
PLAYER.IsInGroup = PLAYER.IsInGroupAsync

-- Outside a group a player is a guest, rank 0.
function PLAYER.GetRankInGroupAsync(self, id)
	local role = roleIn(self.UserId, userId(id))
	return if role then role.rank else 0
end
PLAYER.GetRankInGroup = PLAYER.GetRankInGroupAsync

function PLAYER.GetRoleInGroupAsync(self, id)
	local role = roleIn(self.UserId, userId(id))
	return if role then role.name else "Guest"
end
PLAYER.GetRoleInGroup = PLAYER.GetRoleInGroupAsync

function PLAYER.GetFriendsOnlineAsync(self, maxFriends)
	maxFriends = math.clamp(tonumber(maxFriends) or 200, 1, 200)
	task.wait()
	local out = {}
	for _, entry in onlineFriends(self.UserId) do
		if #out >= maxFriends then
			break
		end
		local presence = entry.userPresence or {}
		table.insert(out, {
			VisitorId = entry.id,
			UserName = entry.name,
			DisplayName = entry.displayName,
			LastOnline = presence.lastOnline or "",
			IsOnline = true,
			LastLocation = presence.lastLocation or "",
			PlaceId = presence.placeId,
			GameId = presence.gameInstanceId,
			LocationType = if presence.UserPresenceType == "InGame" then 4 else 2,
		})
	end
	return out
end

function PLAYER.GetFriendsInServerAsync(self)
	local players = game:GetService("Players")
	local out = {}
	for _, friend in friendsOf(self.UserId) do
		local here = playerById(players, friend.id)
		if here then
			table.insert(out, here)
		end
	end
	return out
end

-- Friends playing this experience now: the ones in this run, and the
-- online ones whose presence says this universe.
function PLAYER.GetFriendsInUniverseAsync(self)
	if host.server() or self ~= game:GetService("Players").LocalPlayer then
		fail("GetFriendsInUniverse must be invoked on the Local Player")
	end
	task.wait()
	local players = game:GetService("Players")
	local out = {}
	for _, friend in friendsOf(self.UserId) do
		if playerById(players, friend.id) then
			table.insert(out, friend.id)
		end
	end
	for _, entry in onlineFriends(self.UserId) do
		local presence = entry.userPresence or {}
		if game.GameId ~= 0 and presence.universeId == game.GameId and not table.find(out, entry.id) then
			table.insert(out, entry.id)
		end
	end
	return out
end

-- Who played the experience is only on Roblox's servers: no friend has,
-- as for Studio's test players.
function PLAYER.GetFriendsWhoPlayedAsync(_)
	task.wait()
	return {}
end

-- A preload goes to the asset cache (an offline pack, an earlier run)
-- first, then the network; an instance stands for every asset it and its
-- descendants use. What can't be had fails with the client's warning.
local CONTENT = {}
local fetched = {}
local queued = 0

local function setQueue(self, delta)
	queued += delta
	host.raw_set(host.id(self), "RequestQueueSize", queued)
end

function CONTENT.PreloadAsync(self, list, callback)
	if type(list) ~= "table" then
		fail("Unable to cast to Array")
	end
	local contents = {}
	for _, entry in list do
		if typeof(entry) == "Instance" then
			for _, content in host.contents_of(entry) do
				table.insert(contents, content)
			end
		elseif type(entry) == "string" and entry ~= "" then
			table.insert(contents, entry)
		end
	end
	setQueue(self, #contents)
	for _, content in contents do
		-- A failed asset stays failed for the run: warned again, not asked again.
		local known = fetched[content]
		local ok = known == Enum.AssetFetchStatus.Success
			or (known ~= Enum.AssetFetchStatus.Failure and pcall(host.preload_asset, content))
		setQueue(self, -1)
		local status = if ok then Enum.AssetFetchStatus.Success else Enum.AssetFetchStatus.Failure
		fetched[content] = status
		if not ok then
			warn("ContentProvider:PreloadAsync() failed for " .. content)
		end
		if callback ~= nil then
			callback(content, status)
		end
	end
end

function CONTENT.Preload(_, _content) end

-- Assets load on demand here: one not preloaded is as good as in.
function CONTENT.GetAssetFetchStatus(_, content)
	return fetched[tostring(content)] or Enum.AssetFetchStatus.Success
end

function CONTENT.GetAssetFetchStatusChangedSignal(self)
	return self.Changed
end

function CONTENT.UnregisterDefaultEncryptionKey(_) end
function CONTENT.UnregisterEncryptionKey(_) end

-- ReplicatedFirst: a Local Run's join snapshot lands whole.
-- `RemoveDefaultLoadingScreen` is the simulation's (the editor draws the
-- loading screen).
local REPLICATED_FIRST = {}

function REPLICATED_FIRST.IsFinishedReplicating(_)
	return true
end

-- UserSettings(): the player's own settings, which a game's scripts read
-- (the PlayerModule's ControlModule and camera read UserGameSettings) and
-- may watch. One object per VM, with the defaults a fresh install has.
local USER = {}
local userSettings

function M.UserSettings()
	if not userSettings then
		userSettings = host.new("UserSettings", "UserSettings")
		local gameSettings, id = host.new("UserGameSettings", "UserGameSettings")
		host.user_settings(id)
		gameSettings.Parent = userSettings
	end
	return userSettings
end

function USER.GetService(self, name)
	local found = self:FindFirstChildOfClass(name)
	if not found then
		error("'" .. tostring(name) .. "' is not a valid Service name", 2)
	end
	return found
end
USER.FindService = function(self, name)
	return self:FindFirstChildOfClass(name)
end
function USER.IsUserFeatureEnabled(_, _name)
	return false
end

-- UserGameSettings' methods, over what the Escape menu's Settings set.
local GAME_SETTINGS = {
	GetCameraYInvertValue = function()
		return if host.camera_inverted() then -1 else 1
	end,
	GetOnboardingCompleted = function()
		return false
	end,
	GetTutorialState = function()
		return false
	end,
	InFullScreen = function()
		return host.fullscreen()
	end,
	InStudioMode = function()
		return false
	end,
	SetCameraYInvertVisible = function() end,
	SetGamepadCameraSensitivityVisible = function() end,
	SetOnboardingCompleted = function() end,
	SetTutorialState = function() end,
}
local GAME_SETTINGS_SIGNALS = { FullscreenChanged = true, PerformanceStatsVisibleChanged = true, StudioModeChanged = true }

-- PlayerScripts' movement and camera mode registry, which the default
-- PlayerModule and forks of it fill on start: per kind, the modes in order,
-- and a signal each registration fires.
local PLAYER_SCRIPTS = {}
local MODE_KINDS = { "ComputerCameraMovementMode", "ComputerMovementMode", "TouchCameraMovementMode", "TouchMovementMode" }
local registered = {} -- player scripts id -> kind -> modes

local function modes(self, kind)
	local id = host.id(self)
	registered[id] = registered[id] or {}
	registered[id][kind] = registered[id][kind] or {}
	return registered[id][kind]
end

for _, kind in MODE_KINDS do
	PLAYER_SCRIPTS["GetRegistered" .. kind .. "s"] = function(self)
		return table.clone(modes(self, kind))
	end
	PLAYER_SCRIPTS["Register" .. kind] = function(self, mode)
		local list = modes(self, kind)
		if not table.find(list, mode) then
			table.insert(list, mode)
		end
		host.fire(host.id(self), kind .. "Registered", mode)
	end
	PLAYER_SCRIPTS["Clear" .. kind .. "s"] = function(self)
		table.clear(modes(self, kind))
	end
end

local ENCODING = {}

local SYMBOLS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"

local function bytes(input)
	if type(input) ~= "buffer" then
		fail(if input == nil then "Argument 1 missing or nil" else "Unable to cast value to buffer")
	end
	return input
end

function ENCODING.Base64Encode(_, input)
	local size = buffer.len(bytes(input))
	local out = buffer.create(math.ceil(size / 3) * 4)
	for at = 0, size - 1, 3 do
		local group = 0
		for i = 0, 2 do
			group = group * 256 + (if at + i < size then buffer.readu8(input, at + i) else 0)
		end
		for i = 0, 3 do
			local symbol = 61 -- "=", past the end of the input
			if at + i <= size then
				symbol = string.byte(SYMBOLS, bit32.extract(group, (3 - i) * 6, 6) + 1)
			end
			buffer.writeu8(out, at // 3 * 4 + i, symbol)
		end
	end
	return out
end

local VALUES = {}
for i = 1, 64 do
	VALUES[string.byte(SYMBOLS, i)] = i - 1
end

function ENCODING.Base64Decode(_, input)
	local size = buffer.len(bytes(input))
	while size > 0 and buffer.readu8(input, size - 1) == 61 do
		size -= 1
	end
	local out = buffer.create(size * 3 // 4)
	local group, bits, at = 0, 0, 0
	for i = 0, size - 1 do
		local value = VALUES[buffer.readu8(input, i)]
		if not value then
			fail("Failed to decode base64")
		end
		group = group % 65536 * 64 + value
		bits += 6
		if bits >= 8 then
			bits -= 8
			buffer.writeu8(out, at, group // 2 ^ bits % 256)
			at += 1
		end
	end
	return out
end

local function algorithm(value, enum)
	if value == nil then
		fail("Argument 2 missing or nil")
	end
	if typeof(value) ~= "EnumItem" or value.EnumType ~= enum then
		fail(`Unable to cast {typeof(value)} to {tostring(enum)}`)
	end
	return value.Name
end

function ENCODING.ComputeStringHash(_, input, kind)
	if input == nil then
		fail("Argument 1 missing or nil")
	end
	return host.hash(algorithm(kind, Enum.HashAlgorithm), tostring(input))
end

function ENCODING.ComputeBufferHash(_, input, kind)
	if type(input) ~= "buffer" then
		fail("Argument 1 missing or nil")
	end
	return buffer.fromstring(host.hash(algorithm(kind, Enum.HashAlgorithm), buffer.tostring(input)))
end

local function packed(input, kind)
	if type(input) ~= "buffer" then
		fail("Argument 1 missing or nil")
	end
	algorithm(kind, Enum.CompressionAlgorithm)
	return buffer.tostring(input)
end

-- One level only: our encoder has no slower, tighter one.
function ENCODING.CompressBuffer(_, input, kind)
	return buffer.fromstring(host.pack(packed(input, kind)))
end

function ENCODING.DecompressBuffer(_, input, kind)
	local out = host.unpack(packed(input, kind))
	if not out then
		fail("DecompressBuffer: decompression failed - Unspecified error code")
	end
	return buffer.fromstring(out)
end

function ENCODING.GetDecompressedBufferSize(_, input, kind)
	return host.unpacked_size(packed(input, kind))
end

local TABLES = {
	EncodingService = ENCODING,
	Debris = DEBRIS,
	ScriptContext = {},
	UserGameSettings = GAME_SETTINGS,
	PlayerScripts = PLAYER_SCRIPTS,
	UserSettings = USER,
	Players = PLAYERS,
	Player = PLAYER,
	RunService = {},
	ContentProvider = CONTENT,
	ReplicatedFirst = REPLICATED_FIRST,
}

function M.member(class, id, key)
	if class == "Players" and (key == "UserSubscriptionStatusChanged" or key == "PlayerMembershipChanged") then
		return host.signal(id, key), true
	end
	if class == "PlayerScripts" and type(key) == "string" and key:match("Registered$") then
		for _, kind in MODE_KINDS do
			if key == kind .. "Registered" then
				return host.signal(id, key), true
			end
		end
	end
	-- ScriptContext.Error(message, stackTrace, script): fired by the
	-- scheduler for each error a script thread dies of.
	if class == "ScriptContext" and key == "Error" then
		return host.signal(id, key), true
	end
	if class == "UserGameSettings" and GAME_SETTINGS_SIGNALS[key] then
		return host.signal(id, key), true
	end
	if class == "UserSettings" and key == "GameSettings" then
		return M.UserSettings():FindFirstChildOfClass("UserGameSettings"), true
	end
	local found = TABLES[class][key]
	return found, found ~= nil
end

return M
