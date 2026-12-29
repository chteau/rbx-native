--!nonstrict
-- TextGenerator, from the creator docs: who writes the text is the host's
-- business (a server program's own, set in its server.toml). Without one
-- GenerateTextAsync fails, as on Roblox where it isn't to be had, so a game
-- needs its written lines either way.
--
-- Ours: before a player's words go to another company, that player has to
-- have agreed. The attribute `Player` on the TextGenerator says whose words
-- they are, a UserId, or 0 when no player wrote any of it. Without it
-- everybody in the server has to have agreed.
local host = ...

local M = {}

local Players = game:GetService("Players")

local function fail(message)
	error(message, 0)
end

local function optional(request, name, kind)
	local value = request[name]
	if value ~= nil and type(value) ~= kind then
		fail(`GenerateTextAsync: {name} must be a {kind}, not {typeof(value)}`)
	end
	return value
end

local function text(value)
	if value ~= nil and not utf8.len(value) then
		fail("GenerateTextAsync: the text isn't UTF-8")
	end
	return value
end

local function whose(self)
	local user = self:GetAttribute("Player")
	if user ~= nil and type(user) ~= "number" then
		fail("GenerateTextAsync: the attribute Player must be a UserId, or 0")
	end
	if user then
		return if user == 0 then {} else { user }
	end
	local all = {}
	for _, player in Players:GetPlayers() do
		table.insert(all, player.UserId)
	end
	return all
end

local function generate(self, request)
	if not host.server() then
		fail("GenerateTextAsync can only be called from the server")
	end
	if type(request) ~= "table" then
		fail("GenerateTextAsync takes a table")
	end
	local prompt = text(optional(request, "UserPrompt", "string"))
	local context = optional(request, "ContextToken", "string")
	local schema = text(optional(request, "JsonSchema", "string"))
	local most = optional(request, "MaxTokens", "number")
	if most and most ~= most then
		most = nil
	end
	local system = text(self.SystemPrompt)
	if (prompt == nil or prompt == "") and system == "" then
		fail("GenerateTextAsync needs a UserPrompt or a SystemPrompt")
	end
	local answer = host.write_text(host.encode({
		players = whose(self),
		system = system,
		prompt = prompt or "",
		context = context or "",
		schema = schema or "",
		most = if most then math.clamp(math.round(most), 1, 1e6) else 0,
		temperature = math.clamp(self.Temperature, 0.4, 1),
		top = math.clamp(self.TopP, 0.5, 1),
		seed = self.Seed,
	}))
	return { GeneratedText = answer.text, ContextToken = answer.context, Model = answer.model }
end

function M.member(_, _, key)
	if key == "GenerateTextAsync" then
		return generate, true
	end
	return nil, false
end

return M
