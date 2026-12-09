-- Instance stitching under Server Authority (creator-docs
-- `projects/server-authority/techniques`): `Instance.new`, `Clone` and
-- `Instance.fromExisting` in a binding of a module both sides require,
-- on the same simulation frame on both, then on one side only. The
-- client says what it saw of its own instance and the server's.
local ReplicatedStorage = game:GetService("ReplicatedStorage")

local FRAME = 1 / 60

return function(h)
	local r = {}
	local player = h.player()
	local character = player.Character or player.CharacterAdded:Wait()
	local root = character:WaitForChild("HumanoidRootPart")
	h.beats(30)
	local at = root.Position + Vector3.new(0, 20, 12)
	local template = h.new("Part", {
		Name = "STTemplate",
		Anchored = true,
		Size = Vector3.new(1, 1, 1),
	}, ReplicatedStorage)
	h.beats(30)
	local shared = require(ReplicatedStorage:WaitForChild("ConformanceClient"):WaitForChild("InstanceStitching"))
	local function frame_ahead(seconds)
		return math.floor((time() + seconds) / FRAME + 0.5) * FRAME
	end
	-- Both sides, same frame.
	local due = frame_ahead(1)
	h.client("InstanceStitching", "arm", "both", due, at, template)
	shared(nil, "arm", "both", due, at, template)
	h.beats(150)
	for key, value in h.client("InstanceStitching", "report", "both") do
		r[key] = value
	end
	r["both.server_count"] = shared(nil, "count", "both")
	-- The client only.
	due = frame_ahead(1)
	h.client("InstanceStitching", "arm", "client", due, at, template)
	h.beats(150)
	for key, value in h.client("InstanceStitching", "report", "client") do
		r[key] = value
	end
	-- The server only.
	due = frame_ahead(1)
	h.client("InstanceStitching", "watch", "server", due)
	shared(nil, "arm", "server", due, at, template)
	h.beats(150)
	for key, value in h.client("InstanceStitching", "report", "server") do
		r[key] = value
	end
	r["server.server_count"] = shared(nil, "count", "server")
	-- Both sides, a frame apart: no match.
	due = frame_ahead(1)
	h.client("InstanceStitching", "arm", "apart", due, at, template)
	shared(nil, "arm", "apart", due + FRAME, at, template)
	h.beats(150)
	for key, value in h.client("InstanceStitching", "report", "apart") do
		r[key] = value
	end
	r["apart.server_count"] = shared(nil, "count", "apart")
	shared(nil, "clear")
	h.client("InstanceStitching", "clear")
	template:Destroy()
	return r
end
