-- `rbxnative` as a game's server scripts have it.
return table.freeze({ version = host.setup.version, App = import("App")(false) })
