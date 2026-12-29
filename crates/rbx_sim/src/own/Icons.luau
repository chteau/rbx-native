-- Our own icons by name; anything else is taken for the game's own image.

local NAMES = {}
for _, name in
	{
		"menu", "play", "gear", "people", "person", "reset", "leave", "emote", "keys", "heart", "close", "back", "check",
		"bell", "sound", "screen", "camera", "star", "chat", "copy", "wifi", "logo", "shard",
	}
do
	NAMES[name] = `rbxasset://rbxnative/icons/{name}.png`
end

local Icons = {}

function Icons.image(name)
	if type(name) == "number" then
		return `rbxassetid://{name}`
	end
	return NAMES[name] or name or ""
end

return Icons
