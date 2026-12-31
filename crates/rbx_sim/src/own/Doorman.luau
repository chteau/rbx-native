-- Logins and AI text, where the game runs for everybody: what each player
-- said and is, as the server program knows it (`rbx_server`), and what goes
-- between it and the player's copy (`Account.luau`). Scripts learn whether a
-- player is logged in and with whom, never a name, an email or a token.

local Players = game:GetService("Players")

local Signal = import("Signal")

local setup = host.setup
local offered = setup.logins or {}
local company = setup.ai or ""

local Account, AI = {}, {}
local sayChanged, sayReported
-- Hears a player who linked a login.
Account.Changed, sayChanged = Signal.new()
-- Hears a player and the answer they report.
AI.Reported, sayReported = Signal.new()

-- UserId -> { logins, agreed, privacy, answers = { { id, text } } }
local known = {}
local remote = nil

local ANSWERS = 10
local ANSWER_LENGTH = 600
-- What a game's scripts have to connect to Deleting, from the room's start.
local PATIENCE = 30

local function of(userId)
	local one = known[userId]
	if not one then
		one = { logins = {}, answers = {} }
		known[userId] = one
	end
	return one
end

local function playerOf(value, method)
	if typeof(value) ~= "Instance" or not value:IsA("Player") then
		error(`{method} takes a Player, not a {typeof(value)}`, 3)
	end
	return value
end

-- Whether players can log in here at all.
function Account:IsAvailable()
	return #offered > 0
end

function Account:IsLoggedIn(player)
	return #of(playerOf(player, "IsLoggedIn").UserId).logins > 0
end

-- "Google", "Apple", "Discord": the logins the player linked.
function Account:GetProviders(player)
	return table.clone(of(playerOf(player, "GetProviders").UserId).logins)
end

-- Shows the player the page to log in on.
function Account:Prompt(player)
	playerOf(player, "Prompt")
	if remote and #offered > 0 then
		remote:FireClient(player, "Prompt")
	end
end

-- Runs when a player deleted their account, with their UserId: delete what
-- your DataStores have of them. The player may be long gone. It is asked
-- again later unless every function connected here ends without an error.
local deleting = {}
Account.Deleting = {}

function Account.Deleting:Connect(callback)
	if type(callback) ~= "function" then
		error("Connect takes a function", 2)
	end
	local connection = { Connected = true }
	table.insert(deleting, callback)
	function connection:Disconnect()
		if connection.Connected then
			connection.Connected = false
			table.remove(deleting, table.find(deleting, callback))
		end
	end
	return connection
end
table.freeze(Account.Deleting)

-- Whether TextGenerator can write here, and for this player: false once
-- they said no. One who wasn't asked yet is, by the first request.
function AI:IsAvailable(player)
	if player ~= nil then
		playerOf(player, "IsAvailable")
		return company ~= "" and of(player.UserId).agreed ~= false
	end
	return company ~= ""
end

local api = { Account = table.freeze(Account), AI = table.freeze(AI) }
if #offered == 0 and company == "" then
	return api
end

local function send(userId, ...)
	local player = Players:GetPlayerByUserId(userId)
	if player then
		remote:FireClient(player, ...)
	end
end

local function status(userId)
	local one = of(userId)
	send(userId, "Status", {
		offered = offered,
		logins = one.logins,
		privacy = one.privacy or "",
		company = company,
		agreed = one.agreed,
	})
end

local function short(text)
	if #text <= ANSWER_LENGTH then
		return text
	end
	local last = ANSWER_LENGTH
	-- Not in the middle of a letter.
	while last > 0 and bit32.band(string.byte(text, last + 1), 0xC0) == 0x80 do
		last -= 1
	end
	return string.sub(text, 1, last) .. "..."
end

local answers = 0

local function delete(userId)
	local waited = 0
	while #deleting == 0 and waited < PATIENCE do
		waited += task.wait(1)
	end
	if #deleting == 0 then
		host.request("Deleted", { user = userId, done = false })
		return
	end
	local done = true
	for _, callback in table.clone(deleting) do
		local fine, why = pcall(callback, userId)
		if not fine then
			done = false
			warn(`Account.Deleting: {why}. It is asked again later`)
		end
	end
	if done then
		host.request("Deleted", { user = userId, done = true })
	end
end

-- What the server program says, by its name.
local hears = {}

function hears.Status(said)
	local one = of(said.user)
	local before = #one.logins
	one.logins, one.privacy = said.logins, said.privacy
	status(said.user)
	local player = Players:GetPlayerByUserId(said.user)
	if player and #one.logins ~= before then
		sayChanged(player)
	end
end

function hears.Agreed(said)
	of(said.user).agreed = said.yes
	status(said.user)
end

function hears.Step(said)
	send(said.user, "Step", { step = said.step, why = said.why, login = said.login, url = said.url })
end

function hears.Ask(said)
	send(said.user, "Ask")
end

function hears.Answer(said)
	answers += 1
	local list = of(said.user).answers
	local answer = { id = answers, text = short(said.text) }
	table.insert(list, answer)
	if #list > ANSWERS then
		table.remove(list, 1)
	end
	send(said.user, "Answer", answer)
end

function hears.Delete(said)
	task.spawn(delete, said.user)
end

host.onState(function(state)
	for _, said in state.said do
		hears[said.what](said)
	end
end)

-- What the players' copies ask, none of it to be trusted.
local spent = {}

local function may(player)
	local now = os.clock()
	local one = spent[player]
	if not one or now - one.since > 10 then
		one = { since = now, count = 0 }
		spent[player] = one
	end
	one.count += 1
	return one.count <= 12
end

local WORDS = { Start = true, Code = true, Keep = true }
local PLAIN = { Cancel = true, LogOut = true, Delete = true }

local function report(player, id)
	local list = of(player.UserId).answers
	for at, answer in list do
		if answer.id == id then
			table.remove(list, at)
			print(`[report] {player.Name} ({player.UserId}) reported an AI answer: {answer.text}`)
			sayReported(player, answer.text)
			return
		end
	end
end

remote = Instance.new("RemoteEvent")
remote.Name = "Account"
remote.OnServerEvent:Connect(function(player, kind, value)
	if type(kind) ~= "string" or not may(player) then
		return
	end
	if kind == "Hello" then
		status(player.UserId)
	elseif kind == "Agree" and type(value) == "boolean" then
		host.request("Agree", { user = player.UserId, yes = value })
	elseif kind == "Report" and type(value) == "number" then
		report(player, value)
	elseif PLAIN[kind] then
		host.request("Account", { user = player.UserId, what = kind })
	elseif WORDS[kind] and type(value) == "string" and #value <= 40 and utf8.len(value) then
		host.request("Account", { user = player.UserId, what = kind, value = value })
	end
end)
remote.Parent = game:GetService("RobloxReplicatedStorage")

Players.PlayerRemoving:Connect(function(player)
	spent[player] = nil
	local userId = player.UserId
	-- They may be back already, from another device.
	task.delay(5, function()
		if not Players:GetPlayerByUserId(userId) then
			known[userId] = nil
		end
	end)
end)

return api
