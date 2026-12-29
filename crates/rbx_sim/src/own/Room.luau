-- Where the game runs for everybody, a server or a host's own device: what
-- players may say to one another, and their reports.

local Players = game:GetService("Players")

local Signal = import("Signal")
local Phrases = import("Phrases")

local setup = host.setup
local together = setup.mode ~= "Solo"

local Chat, Multiplayer = {}, {}
local sayReported
Multiplayer.Reported, sayReported = Signal.new()

-- "Solo", "Friends" or "Server", as chosen when the game was exported.
function Multiplayer:GetMode()
	return setup.mode
end

local remote = nil

-- The chat's filter ----------------------------------------------------------

local words = {}
for _, word in setup.words or {} do
	table.insert(words, string.lower(word))
end

local LETTER = "[%w\128-\255]"

-- `text` with every whole word of the server's list covered.
local function covered(text)
	local low = string.lower(text)
	for _, word in words do
		local from = 1
		while word ~= "" do
			local first, last = string.find(low, word, from, true)
			if not first then
				break
			end
			local before, after = string.sub(low, first - 1, first - 1), string.sub(low, last + 1, last + 1)
			if not string.find(before, LETTER) and not string.find(after, LETTER) then
				local cover = string.rep("#", utf8.len(word) or #word)
				text = string.sub(text, 1, first - 1) .. cover .. string.sub(text, last + 1)
				low = string.sub(low, 1, first - 1) .. cover .. string.sub(low, last + 1)
				last = first - 1 + #cover
			end
			from = last + 1
		end
	end
	return text
end

local custom = nil

local function rule()
	local filter = custom
	local on = filter ~= nil or #words > 0
	if filter then
		host.chatRule(function(text, player)
			return filter(covered(text), player)
		end)
	elseif on then
		host.chatRule(covered)
	else
		-- With others there, no filter means no text. Alone, or in the
		-- editor, the chat is what it is on Roblox.
		host.chatRule(if together then false else nil)
	end
	if remote then
		remote:SetAttribute("Text", on)
	end
end

-- Lets players write their own messages, once `filter(text, player)` has
-- looked at each: it gives the text the others see, or nil for nothing at
-- all. Until a game sets one, players only have the ready-made phrases.
function Chat:SetFilter(filter)
	if filter ~= nil and type(filter) ~= "function" then
		error(`SetFilter takes a function, not a {typeof(filter)}`, 2)
	end
	custom = filter
	rule()
end

-- Phrases and reports --------------------------------------------------------

local function every(seconds)
	local last = {}
	Players.PlayerRemoving:Connect(function(player)
		last[player] = nil
	end)
	return function(player)
		local now = os.clock()
		if last[player] and now - last[player] < seconds then
			return false
		end
		last[player] = now
		return true
	end
end

if together then
	remote = Instance.new("RemoteEvent")
	remote.Name = "Talk"
	local maySay, mayReport = every(0.8), every(4)
	remote.OnServerEvent:Connect(function(player, kind, what, why)
		if type(what) ~= "number" then
			return
		end
		if kind == "Say" and Phrases.say[what] and maySay(player) then
			remote:FireAllClients("Say", player.UserId, what)
		elseif kind == "Report" and type(why) == "number" and Phrases.reasons[why] and mayReport(player) then
			local reported = Players:GetPlayerByUserId(what)
			if reported and reported ~= player then
				local reason = Phrases.reasons[why]
				print(`[report] {player.Name} ({player.UserId}) reported {reported.Name} ({reported.UserId}): {reason}`)
				sayReported(player, reported, reason)
			end
		end
	end)
	remote.Parent = game:GetService("RobloxReplicatedStorage")
end
rule()

return { Chat = table.freeze(Chat), Multiplayer = table.freeze(Multiplayer) }
