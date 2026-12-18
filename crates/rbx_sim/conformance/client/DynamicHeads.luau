-- The client half of DynamicHeads: the player's character from a
-- description with a dynamic head and a mood (what its Head and Animate
-- hold, which tracks play on its Animator, how its face moves, a write of
-- its own), and the server's rig as this client sees it (the server's
-- write and the server's smile at half weight). With `rigOnly`, the rig's
-- face alone, after a write to `JawDrop` and `Pucker` when it is "write".
local Players = game:GetService("Players")

return function(ch, rig, rigOnly)
	local channels = ch.shared.faceChannels
	local r = {}
	local rigFace = rig and rig:FindFirstChild("Head") and rig.Head:FindFirstChildOfClass("FaceControls")
	r.rig_face = rigFace and channels(rigFace) or "none"
	if rigOnly == "write" and rigFace then
		rigFace.JawDrop = 0.9
		rigFace.Pucker = 0.9
		ch.beats(3)
		r.rig_face = channels(rigFace)
	end
	if rigOnly then
		return r
	end
	local character = Players.LocalPlayer.Character
	local head = character and character:FindFirstChild("Head")
	r.head = head and head.ClassName or "none"
	local face = head and head:FindFirstChildOfClass("FaceControls")
	r.face = tostring(face ~= nil)
	local function children(of)
		local names = {}
		for _, child in of:GetChildren() do
			table.insert(names, child.ClassName .. ":" .. child.Name)
		end
		table.sort(names)
		return table.concat(names, ",")
	end
	if face then
		r.face_children = children(face)
	end
	local animate = character and character:FindFirstChild("Animate")
	if animate then
		local names = {}
		for _, child in animate:GetChildren() do
			table.insert(names, child.Name)
		end
		table.sort(names)
		r.animate = table.concat(names, ",")
		local moodValue = animate:FindFirstChild("mood")
		if moodValue then
			local ids = {}
			for _, a in moodValue:GetChildren() do
				table.insert(ids, a.Name .. "=" .. (a:IsA("Animation") and a.AnimationId or a.ClassName))
			end
			table.sort(ids)
			r.animate_mood = table.concat(ids, ",")
		end
	end
	local humanoid = character and character:FindFirstChildOfClass("Humanoid")
	local animator = humanoid and humanoid:FindFirstChildOfClass("Animator")
	if animator then
		local tracks = {}
		for _, track in animator:GetPlayingAnimationTracks() do
			local id = track.Animation and track.Animation.AnimationId or "?"
			table.insert(
				tracks,
				string.format(
					"%s %s %s %.2f",
					string.match(id, "%d+$") or id,
					track.Priority.Name,
					tostring(track.Looped),
					track.WeightCurrent
				)
			)
		end
		table.sort(tracks)
		r.tracks = table.concat(tracks, "; ")
	end
	if face then
		local seen, order, ever = {}, 0, {}
		for _ = 1, 180 do
			local now = channels(face)
			if not seen[now] then
				seen[now] = true
				order += 1
			end
			for name in string.gmatch(now, "(%a+)=") do
				ever[name] = true
			end
			ch.beat()
		end
		r.face_states = order
		local names = {}
		for name in ever do
			table.insert(names, name)
		end
		table.sort(names)
		r.face_ever = table.concat(names, ",")
		face.JawDrop = 1
		ch.beats(3)
		r.face_write = string.format("%.3f", face.JawDrop)
	end
	r.rig_face = rigFace and channels(rigFace) or "none"
	return r
end
