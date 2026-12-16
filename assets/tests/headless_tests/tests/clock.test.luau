local RunService = game:GetService("RunService")

describe("the simulated clock", function()
	it("gets through a minute of waiting at once", function()
		local started = time()
		task.wait(60)
		expect(time() - started).to.be.near(60, 0.1)
	end)

	it("moves wait, delay and Heartbeat together", function()
		local fired
		task.delay(30, function()
			fired = time()
		end)
		local stepped = 0
		local connection = RunService.Heartbeat:Connect(function(dt)
			stepped += dt
		end)
		local started = time()
		wait(31)
		connection:Disconnect()
		expect(fired - started).to.be.near(30, 0.1)
		expect(stepped).to.be.near(31, 0.1)
	end)
end)
