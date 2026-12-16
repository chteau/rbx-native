-- The floor and a spawn; each player gets a Coins leaderstat loaded from
-- PlayerData.
local Players = game:GetService("Players")

local PlayerData = require(script.Parent.PlayerData)

local floor = Instance.new("Part")
floor.Name = "Baseplate"
floor.Anchored = true
floor.Size = Vector3.new(256, 4, 256)
floor.Position = Vector3.new(0, -2, 0)
floor.Parent = workspace

local spawn = Instance.new("SpawnLocation")
spawn.Anchored = true
spawn.Neutral = true
spawn.Size = Vector3.new(8, 1, 8)
spawn.Position = Vector3.new(0, 0.5, 0)
spawn.Parent = workspace

Players.PlayerAdded:Connect(function(player)
	local stats = Instance.new("Folder")
	stats.Name = "leaderstats"
	local coins = Instance.new("IntValue")
	coins.Name = "Coins"
	coins.Value = PlayerData.load(player.UserId)
	coins.Parent = stats
	stats.Parent = player
end)
