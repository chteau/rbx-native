-- Run with `--players 2`.
local Players = game:GetService("Players")

describe("two players", function()
	it("are in before the tests start", function()
		expect(#Players:GetPlayers()).to.equal(2)
	end)

	it("start on 0 coins", function()
		for _, player in Players:GetPlayers() do
			expect(player.leaderstats.Coins.Value).to.equal(0)
		end
	end)

	it("each run client scripts", function()
		local player = Players:GetPlayers()[1]
		local name = LocalRun.client(player):eval([[
			return game:GetService("Players").LocalPlayer.Name
		]])
		expect(name).to.equal(player.Name)
	end)
end)
