-- Coins in a DataStore, with retries: a failed call is tried again after
-- a growing wait, up to `attempts` times, then the last error is raised.
local DataStoreService = game:GetService("DataStoreService")

local store = DataStoreService:GetDataStore("PlayerData")

local PlayerData = {
	attempts = 3,
	backoff = 5,
}

local function retry(call)
	local lastError
	for attempt = 1, PlayerData.attempts do
		local ok, result = pcall(call)
		if ok then
			return result, attempt
		end
		lastError = result
		if attempt < PlayerData.attempts then
			task.wait(PlayerData.backoff * attempt)
		end
	end
	error(lastError, 0)
end

function PlayerData.save(userId, coins)
	local _, attempts = retry(function()
		return store:SetAsync(tostring(userId), coins)
	end)
	return attempts
end

function PlayerData.load(userId)
	return retry(function()
		return store:GetAsync(tostring(userId)) or 0
	end)
end

return PlayerData
