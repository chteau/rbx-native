-- `rbxnative` as a game's server scripts have it.

local Room = import("Room")

return table.freeze({
	version = host.setup.version,
	App = import("App")(false),
	Chat = Room.Chat,
	Multiplayer = Room.Multiplayer,
})
