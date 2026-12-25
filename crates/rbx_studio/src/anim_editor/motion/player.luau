--!strict
-- Plays an animation kept in the place, with nothing uploaded, on any rig:
--
--	local Player = require(game.ReplicatedStorage.Animations.Player)
--	local track = Player.play(workspace.Fox, game.ReplicatedStorage.Animations.Fox.Walk)
--	track.speed = 1.5
--	track.stop(0.2)
--
-- Run it from a LocalScript: joints moved this way are not sent to other
-- players. Publish the animation and play it through an Animator when
-- everybody has to see it, or when it has to blend with others.
local RunService = game:GetService("RunService")
local TweenService = game:GetService("TweenService")

export type Track = {
	speed: number,
	time: number,
	weight: number,
	length: number,
	looped: boolean,
	playing: boolean,
	onMarker: ((name: string) -> ())?,
	stop: (fade: number?) -> (),
}

type Key = { time: number, cframe: CFrame, style: string, direction: string }

local Player = {}

local function keysOf(sequence: Instance)
	local keys: { [string]: { Key } } = {}
	local markers: { { time: number, name: string } } = {}
	local length = 0
	for _, keyframe in sequence:GetChildren() do
		if not keyframe:IsA("Keyframe") then
			continue
		end
		length = math.max(length, keyframe.Time)
		for _, item in keyframe:GetDescendants() do
			if item:IsA("KeyframeMarker") then
				table.insert(markers, { time = keyframe.Time, name = item.Name })
			elseif item:IsA("Pose") and item.Weight > 0 then
				local list = keys[item.Name] or {}
				keys[item.Name] = list
				table.insert(list, {
					time = keyframe.Time,
					cframe = item.CFrame,
					style = item.EasingStyle.Name,
					direction = item.EasingDirection.Name,
				})
			end
		end
	end
	for _, list in keys do
		table.sort(list, function(a, b)
			return a.time < b.time
		end)
	end
	return keys, markers, length
end

local function at(list: { Key }, time: number): CFrame
	local before = list[1]
	for _, key in list do
		if key.time > time then
			if key == before then
				return key.cframe
			end
			local alpha = (time - before.time) / (key.time - before.time)
			if before.style == "Constant" then
				return if before.direction == "In" then key.cframe else before.cframe
			elseif before.style ~= "Linear" then
				local style = if before.style == "CubicV2" then "Cubic" else before.style
				alpha = TweenService:GetValue(
					alpha,
					(Enum.EasingStyle :: any)[style],
					(Enum.EasingDirection :: any)[before.direction]
				)
			end
			return before.cframe:Lerp(key.cframe, alpha)
		end
		before = key
	end
	return before.cframe
end

-- Plays `sequence` on `rig`, coming in over `fade` seconds.
function Player.play(rig: Instance, sequence: Instance, fade: number?): Track
	local keys, markers, length = keysOf(sequence)
	local joints: { [any]: { Key } } = {}
	for _, joint in rig:GetDescendants() do
		if joint:IsA("Motor6D") then
			local part = joint.Part1
			if part and keys[part.Name] then
				joints[joint] = keys[part.Name]
			end
		elseif joint:IsA("AnimationConstraint") then
			local attachment = joint.Attachment1
			local part = attachment and attachment.Parent
			if part and keys[part.Name] then
				joints[joint] = keys[part.Name]
			end
		end
	end
	local coming = if fade then fade else 0.1
	local going: number? = nil
	local connection: RBXScriptConnection
	local track = {} :: Track
	track.speed = 1
	track.time = 0
	track.weight = if coming > 0 then 0 else 1
	track.length = length
	track.looped = (sequence :: any).Loop
	track.playing = true

	local function finish()
		if track.playing then
			track.playing = false
			connection:Disconnect()
			for joint in joints do
				joint.Transform = CFrame.identity
			end
		end
	end

	track.stop = function(out: number?)
		if out and out > 0 then
			going = out
		else
			finish()
		end
	end

	-- PreSimulation is after animations were worked out and before joints
	-- are put where they say.
	connection = RunService.PreSimulation:Connect(function(dt: number)
		if not rig.Parent then
			track.playing = false
			connection:Disconnect()
			return
		end
		local from = track.time
		local time = from + dt * track.speed
		local onMarker = track.onMarker
		if onMarker then
			for _, marker in markers do
				local again = track.looped and time >= length and marker.time <= time - length
				if (marker.time > from or from == 0) and marker.time <= time and marker.time >= from or again then
					onMarker(marker.name)
				end
			end
		end
		if track.looped and length > 0 then
			time %= length
		elseif time >= length then
			time = length
			going = going or 0.1
		end
		track.time = time
		if going then
			track.weight -= dt / going
			if track.weight <= 0 then
				finish()
				return
			end
		elseif track.weight < 1 then
			track.weight = math.min(1, track.weight + dt / coming)
		end
		for joint, list in joints do
			joint.Transform = CFrame.identity:Lerp(at(list, time), track.weight)
		end
	end)
	return track
end

return Player
