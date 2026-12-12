local HttpService = game:GetService("HttpService")
local LogService = game:GetService("LogService")
local RunService = game:GetService("RunService")
local Players = game:GetService("Players")
local ReplicatedStorage = game:GetService("ReplicatedStorage")

local BASE = script:GetAttribute("BASE")
local TOKEN = script:GetAttribute("TOKEN")
local SESSION = script:GetAttribute("SESSION")
local MAX_BYTES = 400000
local FLUSH_PERIOD = 0.25

local codec = require(ReplicatedStorage:WaitForChild("__rbxnative_codec"))
local Live = require(ReplicatedStorage:WaitForChild("__rbxnative_live"))

local Debug = require(ReplicatedStorage:WaitForChild("__rbxnative_debug"))
local Print = require(ReplicatedStorage:WaitForChild("__rbxnative_print"))
local Exec = require(ReplicatedStorage:WaitForChild("__rbxnative_exec"))
-- Game scripts' MarketplaceService is rewritten to this module's proxy
-- (test purchases); start it before any of them prompts.
require(ReplicatedStorage:WaitForChild("__rbxnative_market")).start()

local t0 = os.clock()
local buffer = {}
local running = true
local tester = nil
-- Client-bound commands that arrived before the tester's client did; sent
-- in order once it joins (a RemoteEvent queues them until the mirror
-- connects its handler).
local forLater = {}
-- Players whose client reported a teleport under way (`Player.OnTeleport`):
-- their leaving is a move to another server, not the end of the test.
local teleporting = {}

local function post(items)
	local ok, res = pcall(function()
		return HttpService:RequestAsync({
			Url = BASE .. "/v1/ingest",
			Method = "POST",
			Headers = {
				["Content-Type"] = "application/json",
				["X-Probe-Token"] = TOKEN,
			},
			Body = HttpService:JSONEncode(items),
		})
	end)
	return ok and res.Success
end

-- The in-game dev panel's relay (macOS Play), set once the remote exists;
-- what comes before that waits in `early` (a game's first prints).
local panelForward = nil
local panelReady = nil
local early = {}

local function queue(message)
	table.insert(buffer, message)
	if panelForward then
		panelForward(message)
	elseif early then
		table.insert(early, message)
		if #early > 1000 then
			table.remove(early, 1)
		end
	end
end

local function flush()
	if #buffer == 0 then
		return
	end
	local pending = buffer
	buffer = {}
	local batch = {}
	local size = 0
	for _, message in pending do
		local okEnc, encoded = pcall(HttpService.JSONEncode, HttpService, message)
		if okEnc then
			if size + #encoded > MAX_BYTES and #batch > 0 then
				post(batch)
				batch = {}
				size = 0
			end
			table.insert(batch, message)
			size += #encoded + 1
		end
	end
	if #batch > 0 then
		post(batch)
	end
end

local levels = {
	[Enum.MessageType.MessageOutput] = "output",
	[Enum.MessageType.MessageInfo] = "info",
	[Enum.MessageType.MessageWarning] = "warning",
	[Enum.MessageType.MessageError] = "error",
}

-- `userId`: the player whose client printed it; nil for the server.
local function push(side, level, message, time, parts, origin, userId)
	local log = {
		type = "log",
		side = side,
		level = level,
		message = message,
		time = time,
		user_id = userId,
	}
	if parts ~= nil and #parts > 0 then
		log.parts = parts
	end
	if origin ~= nil then
		log.origin = origin
	end
	queue(log)
end

-- Neither flag can simply be read: LoadStringEnabled is not scriptable at
-- all, so loadstring is probed by calling it; HttpEnabled is read in a pcall.
local http_read, http_value = pcall(function()
	return HttpService.HttpEnabled
end)
local http_enabled = http_read and http_value == true
local compiled, chunk = pcall(loadstring, "return 1")
local loadstring_enabled = compiled and type(chunk) == "function"

LogService.MessageOut:Connect(function(message, messageType)
	local level = levels[messageType] or "output"
	local parts, origin
	if level == "output" or level == "warning" then
		local record = Print.take(message)
		if record then
			parts = record.parts
			origin = record.origin
		end
	end
	push("server", level, message, os.clock() - t0, parts, origin)
end)

Debug.attach("server", queue)

local remote = ReplicatedStorage:WaitForChild("__rbxnative_remote")
panelForward, panelReady = require(ReplicatedStorage:WaitForChild("__rbxnative_panel")).server(remote, function()
	return tester
end, Debug)
if panelForward then
	for _, message in early do
		panelForward(message)
	end
end
early = nil
local Record = require(ReplicatedStorage:WaitForChild("__rbxnative_record"))
Record.startServer(queue, t0, remote)

local live = Live.new("server", queue, codec)

remote.OnServerEvent:Connect(function(player, payload)
	if type(payload) ~= "table" then
		return
	end
	if payload.kind == "rec_cam" or payload.kind == "rec_mark" then
		Record.fromClient(player, payload)
		return
	end
	if payload.kind == "teleport" then
		teleporting[player] = payload.started == true or nil
		return
	end
	if payload.kind == "panel_ready" then
		if panelReady then
			panelReady(player)
		end
		return
	end
	if payload.kind == "panel_resume" then
		-- The dev panel's stepping buttons, for a pause on the server.
		local cmd = payload.command
		if player == tester and type(cmd) == "table" and cmd.type == "debug_resume" then
			Debug.command(cmd)
		end
		return
	end
	if payload.kind == "msg" then
		if player == tester and type(payload.message) == "table" then
			payload.message.side = "client"
			queue(payload.message)
		end
		return
	end
	for _, entry in payload do
		if type(entry) == "table" and type(entry.message) == "string" then
			local level = entry.level
			if level ~= "output" and level ~= "info" and level ~= "warning" and level ~= "error" then
				level = "output"
			end
			local parts = nil
			if type(entry.parts) == "table" then
				parts = entry.parts
			end
			local origin = nil
			local eo = entry.origin
			if type(eo) == "table" and type(eo.script) == "string" and type(eo.line) == "number" then
				origin = { script = eo.script, line = eo.line }
			end
			push("client", level, entry.message, tonumber(entry.time) or 0, parts, origin, player.UserId)
		end
	end
end)

local function joined(player)
	if tester == nil then
		tester = player
		for _, cmd in forLater do
			remote:FireClient(player, { kind = "cmd", command = cmd })
		end
		table.clear(forLater)
	end
	queue({ type = "joined", user_id = player.UserId })
end

Players.PlayerRemoving:Connect(function(player)
	local teleport = teleporting[player] == true
	teleporting[player] = nil
	queue({ type = "left", user_id = player.UserId, teleport = teleport })
	if player == tester then
		tester = nil
		if teleport then
			-- The tester's next server runs its own probe and takes over the
			-- link: this one stops polling (it would take that server's
			-- commands) and streaming, and sends what it has left.
			running = false
			live.stop()
			flush()
		end
	end
end)

Players.PlayerAdded:Connect(joined)
for _, player in Players:GetPlayers() do
	joined(player)
end

game:BindToClose(function()
	running = false
	live.stop()
	queue({ type = "bye", job_id = game.JobId })
	flush()
end)

queue({
	type = "hello",
	session = SESSION,
	place_version = game.PlaceVersion,
	http_enabled = http_enabled,
	loadstring_enabled = loadstring_enabled,
	is_studio = RunService:IsStudio(),
	job_id = game.JobId,
})

task.spawn(function()
	while running do
		flush()
		task.wait(FLUSH_PERIOD)
	end
end)

task.spawn(live.snapshot)

require(ReplicatedStorage:WaitForChild("__rbxnative_stats")).start(queue, function()
	return running
end)

local function ack(id, ok, result)
	queue({ type = "ack", id = id, ok = ok, result = result })
end

local function ackLive(cmd, ok, result)
	ack(cmd.id, ok == true, tostring(result))
end

local function handleLive(cmd)
	local kind = cmd.type
	if kind == "watch" then
		live.watch(cmd.items or {})
		ack(cmd.id, true, "watching")
	elseif kind == "set" then
		ackLive(cmd, live.set(cmd.target, cmd.prop, cmd.value))
	elseif kind == "set_attribute" then
		ackLive(cmd, live.set_attribute(cmd.target, cmd.name, cmd.value))
	elseif kind == "set_tags" then
		ackLive(cmd, live.set_tags(cmd.target, cmd.tags or {}))
	elseif kind == "destroy" then
		ackLive(cmd, live.destroy(cmd.target))
	elseif kind == "reparent" then
		ackLive(cmd, live.reparent(cmd.target, cmd.parent))
	elseif kind == "create" then
		ackLive(cmd, live.create(cmd.class, cmd.name, cmd.parent))
	elseif kind == "debug_set" or kind == "debug_resume" or kind == "debug_watch" then
		Debug.command(cmd)
	else
		ackLive(cmd, live.resync())
	end
end

local LIVE_COMMANDS = {
	watch = true,
	set = true,
	set_attribute = true,
	set_tags = true,
	destroy = true,
	reparent = true,
	create = true,
	resync = true,
	debug_set = true,
	debug_resume = true,
	debug_watch = true,
}

-- The MCP input tools' commands: the client runs and acks them itself.
local CLIENT_COMMANDS = {
	navigate = true,
	locate = true,
	type_text = true,
}

local function handle(cmd)
	local kind = cmd.type
	if CLIENT_COMMANDS[kind] then
		if tester then
			remote:FireClient(tester, { kind = "cmd", command = cmd })
		else
			table.insert(forLater, cmd)
		end
		return
	end
	if kind == "pointer" or kind == "keyboard" then
		-- Only the latest matters, and only to a client that is playing.
		if tester then
			remote:FireClient(tester, { kind = "cmd", command = cmd })
		end
		ack(cmd.id, true, kind)
		return
	end
	if LIVE_COMMANDS[kind] then
		if cmd.side == "client" then
			if tester then
				remote:FireClient(tester, { kind = "cmd", command = cmd })
			else
				table.insert(forLater, cmd)
			end
		else
			handleLive(cmd)
		end
	elseif kind == "exec" then
		if cmd.side == "client" then
			if tester then
				remote:FireClient(tester, { kind = "cmd", command = cmd })
			else
				table.insert(forLater, cmd)
			end
		else
			Exec.server(cmd, ack)
		end
	elseif kind == "eval" then
		local fn, err = loadstring(cmd.source)
		if not fn then
			ack(cmd.id, false, tostring(err))
			return
		end
		local ok, value = pcall(fn)
		ack(cmd.id, ok, tostring(value))
	elseif kind == "reload" then
		local fn, err = loadstring(cmd.source)
		if not fn then
			ack(cmd.id, false, tostring(err))
			return
		end
		task.spawn(fn)
		ack(cmd.id, true, "reloaded " .. tostring(cmd.path))
	elseif kind == "shutdown" then
		for _, p in Players:GetPlayers() do
			p:Kick("Play session ended")
		end
		ack(cmd.id, true, "shutdown")
		running = false
	else
		ack(cmd.id, false, "unknown command: " .. tostring(kind))
	end
end

local last = 0
local backoff = 0
while running do
	local ok, res = pcall(function()
		return HttpService:RequestAsync({
			Url = BASE .. "/v1/poll?since=" .. last,
			Method = "GET",
			Headers = { ["X-Probe-Token"] = TOKEN },
		})
	end)
	if ok and res.StatusCode == 404 then
		break
	end
	if ok and (res.StatusCode == 200 or res.StatusCode == 204) then
		backoff = 0
		if res.StatusCode == 200 then
			local decoded, cmds = pcall(function()
				return HttpService:JSONDecode(res.Body)
			end)
			if decoded and type(cmds) == "table" then
				for _, cmd in cmds do
					if cmd.id > last then
						handle(cmd)
						last = cmd.id
						if not running then
							break
						end
					end
				end
			end
		end
	else
		backoff = if backoff == 0 then 2 else math.min(backoff * 2, 8)
		task.wait(backoff)
	end
end
flush()
