-- Fails on purpose: what a failure, a flaky test and a timeout look like.
describe("broken on purpose", function()
	it("expects the wrong sum", function()
		expect(1 + 1).to.equal(3)
	end)

	it("fails on one seed in four", function()
		expect(math.random(1, 4)).never.to.equal(1)
	end)

	it("waits longer than --timeout allows", function()
		task.wait(1e6)
	end)
end)
