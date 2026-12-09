-- The client half of PredictionRadius: which of the rows it predicts,
-- every half second.
local RunService = game:GetService("RunService")

local steps = {}

-- Of one row (`prefix` .. distance): the farthest predicted and the
-- nearest not, by the number in the name, and how many it predicts.
local function row(folder, prefix)
	local inner, outer = 0, -1
	for _, part in folder:GetChildren() do
		local n = tonumber(part.Name:match("^" .. prefix .. "(%d+)$"))
		if n then
			if RunService:GetPredictionStatus(part) == Enum.PredictionStatus.Predicted then
				inner = math.max(inner, n)
			elseif outer < 0 or n < outer then
				outer = n
			end
		end
	end
	return inner .. "/" .. outer
end

local function wait(seconds)
	local t = os.clock()
	while os.clock() - t < seconds do
		RunService.Heartbeat:Wait()
	end
end

-- Every half second for `seconds`: the X row, and the V row too.
local function timeline(folder, seconds)
	local x, v = {}, {}
	for _ = 1, seconds * 2 do
		wait(0.5)
		table.insert(x, row(folder, "X"))
		table.insert(v, row(folder, "V"))
	end
	return table.concat(x, " "), table.concat(v, " ")
end

-- A busy wait of `ms` in each simulation step (`sim`) or each rendered
-- frame, until the returned function is called.
local function burn(ms, sim)
	local function spin()
		local t = os.clock()
		while os.clock() - t < ms / 1000 do
		end
	end
	local connection = sim and RunService:BindToSimulation(spin, Enum.StepFrequency.Hz60)
		or RunService.RenderStepped:Connect(spin)
	return function()
		connection:Disconnect()
	end
end

-- How long the simulation phase (PreSimulation to PostSimulation) takes
-- on average over `seconds`, in ms.
local function phase_ms(seconds)
	local total, count, started = 0, 0, nil
	local pre = RunService.PreSimulation:Connect(function()
		started = os.clock()
	end)
	local post = RunService.PostSimulation:Connect(function()
		if started then
			total += os.clock() - started
			count += 1
			started = nil
		end
	end)
	wait(seconds)
	pre:Disconnect()
	post:Disconnect()
	return count > 0 and math.floor(total / count * 10000 + 0.5) / 10 or -1
end

function steps.sweep(_, folder)
	local r = {}
	r["idle.x"], r["idle.v"] = timeline(folder, 30)
	r._phase_ms = phase_ms(2)
	-- Simulation steps that take longer and longer, each followed by a
	-- rest.
	for ms = 2, 8 do
		local stop = burn(ms, true)
		r["sim" .. ms .. ".x"] = timeline(folder, 6)
		if ms == 5 then
			r._phase_ms_burn5 = phase_ms(1)
		end
		stop()
		r["rest" .. ms .. ".x"] = timeline(folder, 4)
	end
	-- Down to nothing, then back up resting, and again then back up with
	-- long rendered frames.
	local stop = burn(12, true)
	r["sim12.x"], r["sim12.v"] = timeline(folder, 8)
	stop()
	r["up.x"] = timeline(folder, 6)
	stop = burn(12, true)
	r["sim12b.x"] = timeline(folder, 8)
	stop()
	stop = burn(14, false)
	r["upburn.x"] = timeline(folder, 6)
	stop()
	r["after.x"] = timeline(folder, 10)
	-- A long rest: how far it goes.
	r["long.x"] = timeline(folder, 60)
	return r
end

function steps.crowd(_, folder, crowd)
	local r = {}
	r["crowd.x"] = timeline(folder, 4)
	r["crowd.c"] = row(crowd, "C")
	return r
end

return function(ch, step, ...)
	return steps[step](ch, ...)
end
