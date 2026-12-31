--!nonstrict
-- TextChatService in Local Run: our own, written from the creator docs and
-- what the TextChat golden measured. A client's TextChannel:SendAsync
-- builds a TextChatMessage (Status Sending), runs OnIncomingMessage
-- (TextChatService's, then the channel's), fires SendingMessage and only
-- then returns, while the text goes to the server. The server asks the
-- channel's ShouldDeliverCallback once per TextSource in it (never firing
-- MessageReceived itself) and hands the message to each player it lets
-- through; their client runs OnIncomingMessage again (Status Success) and
-- fires TextChatService.MessageReceived, then the channel's. Nothing
-- filters text: there is no filtering service offline. In a game played
-- with others text only goes through the game's own filter (`host.rule`).
local host = ...

local M = {}

local Players = game:GetService("Players")
local TextChatService = game:GetService("TextChatService")

local callbacks = {} -- instance id -> callback name -> function
local CALLBACKS = {
	TextChatService = { OnIncomingMessage = true, OnBubbleAdded = true, OnChatWindowAdded = true },
	TextChannel = { OnIncomingMessage = true, ShouldDeliverCallback = true },
}
-- What a system message shows as (TextChat `client_system_log`).
local SYSTEM_STYLE = "<font color='#d4d4d4' weight='600' size=\"12\">%s</font>"

local function callback(owner, name)
	local mine = callbacks[host.id(owner)]
	return mine and mine[name]
end

local function sourceOf(channel, userId)
	for _, child in channel:GetChildren() do
		if child:IsA("TextSource") and child.UserId == userId then
			return child
		end
	end
	return nil
end

local function message(channel, text, status, source, id)
	local m = host.new("TextChatMessage")
	host.write(m, "Text", text)
	host.write(m, "Status", Enum.TextChatMessageStatus[status])
	host.write(m, "TextChannel", channel)
	host.write(m, "TextSource", source)
	host.write(m, "MessageId", id)
	local player = source and Players:GetPlayerByUserId(source.UserId)
	host.write(m, "PrefixText", player and (player.DisplayName .. ":") or "")
	return m
end

-- OnIncomingMessage: TextChatService's, then the channel's. What a
-- callback returns (TextChatMessageProperties) restyles the message.
local function incoming(channel, m)
	for _, owner in { TextChatService, channel } do
		local f = callback(owner, "OnIncomingMessage")
		if f then
			local ok, props = pcall(f, m)
			if not ok then
				warn(props)
			elseif typeof(props) == "Instance" and props:IsA("TextChatMessageProperties") then
				if props.Text ~= "" then
					host.write(m, "Text", props.Text)
				end
				if props.PrefixText ~= "" then
					host.write(m, "PrefixText", props.PrefixText)
				end
			end
		end
	end
end

-- The alias of `command` that `text` matches under its MatchMode, the
-- primary tried before the secondary, any case. StartsWith: the alias then
-- the end or a space. Exact: the whole message. WholeWord: anywhere, with
-- the start or a space before it and the end, a space or punctuation after.
local function aliasOf(command, text)
	local lowered = string.lower(text)
	local mode = command.MatchMode.Name
	for _, alias in { command.PrimaryAlias, command.SecondaryAlias } do
		local wanted = string.lower(alias)
		if wanted ~= "" then
			local hit
			if mode == "Exact" then
				hit = lowered == wanted
			elseif mode == "WholeWord" then
				local from = 1
				while not hit do
					local first, last = string.find(lowered, wanted, from, true)
					if not first then
						break
					end
					local before = first == 1 or string.find(string.sub(lowered, first - 1, first - 1), "%s")
					local after = string.sub(lowered, last + 1, last + 1)
					hit = before and (after == "" or string.find(after, "[%s%p]") ~= nil)
					from = first + 1
				end
			else
				local trimmed = string.match(lowered, "^%s*(.*)$")
				local after = string.sub(trimmed, #wanted + 1, #wanted + 1)
				hit = string.sub(trimmed, 1, #wanted) == wanted and (after == "" or string.find(after, "%s") ~= nil)
			end
			if hit then
				return alias
			end
		end
	end
	return nil
end

-- What `text` sent to `channel` triggers: each enabled TextChatCommand
-- that matches it, under TextChatService or under that channel (one under
-- another channel only hears its own), with the alias it matched. When
-- any of them has DeliverMessage off, only those fire, with the whole
-- text, and the message goes no further; otherwise all fire with their
-- alias and the message is sent as well. Returns the triggers and whether
-- the message still goes out.
local function commandsFor(channel, text)
	local held, passed = {}, {}
	for _, command in TextChatService:GetDescendants() do
		if command:IsA("TextChatCommand") and command.Enabled then
			local home = command:FindFirstAncestorWhichIsA("TextChannel")
			local alias = (home == nil or home == channel) and aliasOf(command, text)
			if alias then
				if command.DeliverMessage then
					table.insert(passed, { command, alias })
				else
					table.insert(held, { command, text })
				end
			end
		end
	end
	if #held > 0 then
		return held, false
	end
	-- The emote command (TextChatService's RBXEmoteCommand) is not a
	-- message: the local Animate hears it through `Player.Chatted`.
	return passed, not (string.match(text, "^/e%s") or string.match(text, "^/emote%s"))
end

local function trigger(triggers, source)
	for _, fired in triggers do
		host.fire(fired[1], "Triggered", source, fired[2])
	end
end

local function sendAsync(channel, text)
	if not host.client() then
		error("TextChannel:SendAsync can only be called on the client.", 3)
	end
	text = tostring(text or "")
	local player = Players.LocalPlayer
	local source = player and sourceOf(channel, player.UserId)
	local id = host.guid()
	local m = message(channel, text, "Sending", source, id)
	-- A command fires here, and on the server once the text gets there;
	-- one that sinks the message keeps it from being said.
	local triggers, deliver = commandsFor(channel, text)
	-- Here and on the server, a script's own SendAsync and `/e` included, as
	-- live Roblox does.
	if player then
		host.fire(player, "Chatted", text)
	end
	trigger(triggers, source)
	if not deliver then
		host.send(channel, text, id)
		return m
	end
	incoming(channel, m)
	host.fire(TextChatService, "SendingMessage", m)
	host.send(channel, text, id)
	return m
end

local function displaySystemMessage(channel, text)
	if not host.client() then
		error("TextChannel:DisplaySystemMessage can only be called on the client.", 3)
	end
	local m = message(channel, tostring(text or ""), "Success", nil, host.guid())
	incoming(channel, m)
	host.write(m, "Text", string.format(SYSTEM_STYLE, m.Text))
	host.fire(TextChatService, "MessageReceived", m)
	host.fire(channel, "MessageReceived", m)
	host.log("", m.Text, channel.Name, 0)
	return m
end

local function addUserAsync(channel, userId)
	local existing = sourceOf(channel, userId)
	if existing then
		return existing, true
	end
	local player = Players:GetPlayerByUserId(userId)
	local source = host.new("TextSource")
	source.Name = player and player.Name or tostring(userId)
	host.write(source, "UserId", userId)
	source.Parent = channel
	return source, true
end

-- DisplayBubble: a bubble over a part or character that isn't a message
-- anyone sent; OnBubbleAdded may restyle it, BubbleDisplayed tells scripts.
local function displayBubble(_, adornee, text)
	if typeof(adornee) ~= "Instance" then
		error("Argument 1 missing or nil", 3)
	end
	local m = host.new("TextChatMessage")
	host.write(m, "Text", tostring(text or ""))
	host.write(m, "Status", Enum.TextChatMessageStatus.Success)
	host.write(m, "MessageId", host.guid())
	local style
	local f = callback(TextChatService, "OnBubbleAdded")
	if f then
		local ok, answer = pcall(f, m, adornee)
		if not ok then
			warn(answer)
		elseif typeof(answer) == "Instance" and answer:IsA("BubbleChatMessageProperties") then
			style = answer
		end
	end
	if host.client() then
		host.bubble(adornee, m.Text, style)
	end
	host.fire(TextChatService, "BubbleDisplayed", adornee, m)
end

local methods = {
	TextChannel = {
		SendAsync = sendAsync,
		DisplaySystemMessage = displaySystemMessage,
		AddUserAsync = addUserAsync,
		SetDirectChatRequester = function(channel, requester)
			if requester ~= nil and not (typeof(requester) == "Instance" and requester:IsA("Player")) then
				error("Unable to cast value to Object", 2)
			end
			host.write(channel, "DirectChatRequester", requester)
		end,
	},
	ChatWindowConfiguration = {
		DeriveNewMessageProperties = function(config)
			local props = host.new("ChatWindowMessageProperties")
			for _, name in { "FontFace", "TextColor3", "TextSize", "TextStrokeColor3", "TextStrokeTransparency" } do
				host.write(props, name, config[name])
			end
			return props
		end,
	},
	TextChatService = {
		CanUserChatAsync = function()
			return true
		end,
		CanUsersChatAsync = function()
			return true
		end,
		CanUsersDirectChatAsync = function(_, _, ids)
			return ids
		end,
		DisplayBubble = displayBubble,
		-- Chat groups need Roblox's chat backend (golden WebServices).
		GetChatGroupsAsync = function(_, players)
			if type(players) ~= "table" then
				error("Unable to cast " .. typeof(players) .. " to Instances", 0)
			end
			task.wait()
			error(
				"TextChatService:GetChatGroupsAsync error: GetChatGroupsAsync is not available in this experience.",
				0
			)
		end,
	},
}

-- A member of a TextChannel or of TextChatService.
function M.member(class, owner, key)
	local f = methods[class] and methods[class][key]
	if f then
		return f, true
	end
	if CALLBACKS[class] and CALLBACKS[class][key] then
		return callback(owner, key), true
	end
	return nil, false
end

-- A callback set (`OnIncomingMessage = f`); whether it was one.
function M.set(class, owner, key, value)
	if not (CALLBACKS[class] and CALLBACKS[class][key]) then
		return false
	end
	local id = host.id(owner)
	callbacks[id] = callbacks[id] or {}
	callbacks[id][key] = value
	return true
end

local LONGEST = 200

-- What of `text` the others may read, or nil: the game's filter decides. One
-- that fails lets nothing through.
local function allowed(rule, text, player)
	if type(rule) ~= "function" or not player then
		return nil
	end
	text = string.sub(text, 1, (utf8.offset(text, LONGEST + 1) or #text + 1) - 1)
	local ok, result = pcall(rule, text, player)
	if not ok then
		warn(`The chat filter failed, so nothing was said: {result}`)
		return nil
	end
	return if type(result) == "string" and result ~= "" then result else nil
end

local deliver

-- The server: `player` sent `text` to `channel`.
function M.fromClient(player, channel, text, id)
	local rule = host.rule()
	if rule == nil then
		return deliver(player, channel, text, id)
	end
	-- On a thread of its own: the filter may take its time. Commands still
	-- work, nobody else sees those.
	task.spawn(function()
		if not utf8.len(text) then
			return
		end
		deliver(player, channel, text, id, function()
			return allowed(rule, text, player)
		end)
	end)
end

function deliver(player, channel, text, id, filter)
	if not channel or not channel:IsA("TextChannel") then
		return
	end
	local sender = player and sourceOf(channel, player.UserId)
	if sender and not sender.CanSend then
		return
	end
	if player then
		host.fire(player, "Chatted", text)
	end
	local triggers, goes = commandsFor(channel, text)
	trigger(triggers, sender)
	if not goes then
		return
	end
	if filter then
		text = filter()
		if not text then
			return
		end
	end
	for _, to in channel:GetChildren() do
		if to:IsA("TextSource") then
			local deliver = true
			local should = callback(channel, "ShouldDeliverCallback")
			if should then
				local ok, result = pcall(should, message(channel, text, "Sending", sender, id), to)
				deliver = ok and result ~= false
			end
			local recipient = Players:GetPlayerByUserId(to.UserId)
			if deliver and recipient then
				host.deliver(recipient, channel, text, id, sender)
			end
		end
	end
end

-- A client: the server delivered a message.
function M.fromServer(channel, text, id, source)
	if not channel or (source and host.muted(source.UserId)) then
		return
	end
	local m = message(channel, text, "Success", source, id)
	incoming(channel, m)
	host.fire(TextChatService, "MessageReceived", m)
	host.fire(channel, "MessageReceived", m)
	host.log(m.PrefixText, m.Text, channel.Name, source and source.UserId or 0)
end

-- The editor's chat bar: what the local player typed, to the general
-- channel.
function M.say(text)
	local channels = TextChatService:FindFirstChild("TextChannels")
	local general = channels and channels:FindFirstChild("RBXGeneral")
	if general then
		sendAsync(general, text)
	end
end

return M
