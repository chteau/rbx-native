local PlayerData = require(game.ServerScriptService.Game.PlayerData)

describe("PlayerData", function()
	it("saves on the first try when nothing fails", function()
		expect(PlayerData.save(1, 10)).to.equal(1)
		expect(PlayerData.load(1)).to.equal(10)
	end)

	it("retries past two failures, waiting between them", function()
		rbxnative.datastore.failNext("SetAsync", 2)
		local started = time()
		expect(PlayerData.save(2, 20)).to.equal(3)
		-- 5 s then 10 s of backoff, on the simulated clock.
		expect(time() - started >= 15).to.equal(true)
		expect(PlayerData.load(2)).to.equal(20)
	end)

	it("gives up after three failures with Roblox's error", function()
		rbxnative.datastore.failNext("SetAsync", 3)
		local ok, err = pcall(PlayerData.save, 3, 30)
		expect(ok).to.equal(false)
		expect(err).to.equal(
			"502: API Services rejected request with error. Error code: 0 Reason: An internal server error occurred."
		)
	end)

	it("handles a dropped request the same way", function()
		rbxnative.datastore.failNext("GetAsync", 1, "throttle")
		local coins, attempts = PlayerData.load(1)
		expect(coins).to.equal(10)
		expect(attempts).to.equal(2)
	end)

	it("waits out a throttled request", function()
		rbxnative.datastore.throttleNext("GetAsync", 1, 6)
		local started = time()
		expect(PlayerData.load(1)).to.equal(10)
		expect(time() - started >= 6).to.equal(true)
	end)
end)
