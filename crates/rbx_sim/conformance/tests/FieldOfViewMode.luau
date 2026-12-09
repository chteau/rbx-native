-- Camera.FieldOfViewMode through a window resize, driven by the recorder
-- resizing the client's window (`resize W H`): per mode, the vertical,
-- diagonal and max-axis angles at 1200 x 800, then after the window goes
-- to 800 x 800 and back. Vertical sets FieldOfView 70, Diagonal sets
-- DiagonalFieldOfView 90, MaxAxis sets MaxAxisFieldOfView 90. Each read
-- waits on the client until the window has its new size. The window ends
-- at 800 x 600, where the other tests have it. Needs a player.
return function(h, origin)
	h.player()
	local result = {}
	local function gesture(text)
		print("CONFORMANCE_GESTURE " .. text)
		h.beats(60)
	end
	local function read(prefix, ...)
		local r = h.client("FieldOfViewMode", ...)
		for k, v in r do
			result[prefix .. "_" .. k] = v
		end
	end
	gesture("resize 1200 800")
	for _, mode in { "Vertical", "Diagonal", "MaxAxis" } do
		local key = string.lower(mode)
		read(key .. "_wide", "set", mode, 1200, 800)
		gesture("resize 800 800")
		read(key .. "_square", "read", mode, 800, 800)
		gesture("resize 1200 800")
		read(key .. "_back", "read", mode, 1200, 800)
	end
	-- Back to the window size the other tests expect.
	gesture("resize 800 600")
	h.client("FieldOfViewMode", "reset", nil, 800, 600)
	return result
end
