-- `rbxnative` as a game's server scripts have it.

local Room = import("Room")
local Doorman = import("Doorman")

return table.freeze({
	version = host.setup.version,
	App = import("App")(false),
	Chat = Room.Chat,
	Multiplayer = Room.Multiplayer,
	Account = Doorman.Account,
	AI = Doorman.AI,
})
