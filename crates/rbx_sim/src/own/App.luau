-- `rbxnative.App`: the program the game runs in.

local setup = host.setup

return function(client)
	local App = {
		-- "Windows", "macOS", "Linux", "Android" or "iOS".
		Platform = setup.platform,
		-- Whether this is an exported game, not the editor's Local Run.
		Exported = setup.exported,
		Title = setup.title,
		Version = setup.version,
	}

	local function onClient(name)
		if not client then
			error(`App:{name} can only be called from a LocalScript`, 3)
		end
	end

	-- Closes the game. DataStores and BindToClose get their time first.
	function App:Quit()
		onClient("Quit")
		host.request("Leave")
	end

	function App:SetFullscreen(on)
		onClient("SetFullscreen")
		if setup.windowed then
			host.request("Settings", { Fullscreen = on == true })
		end
	end

	function App:IsFullscreen()
		onClient("IsFullscreen")
		local settings = import("Api").state.settings
		return settings ~= nil and settings.Fullscreen == true
	end

	return table.freeze(App)
end
