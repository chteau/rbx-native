-- The emotes menu's API and Humanoid:PlayEmote, on the client (the menu
-- and the local character are its). Needs a player.
return function(h, origin)
	local result = {}
	for key, value in h.client("Emotes") do
		result["client_" .. key] = value
	end
	return result
end
