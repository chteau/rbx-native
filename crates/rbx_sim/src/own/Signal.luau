-- A small signal for what the `rbxnative` API tells games: it hands tables
-- and functions over as they are, which a BindableEvent doesn't.

local Signal = {}
Signal.__index = Signal

function Signal.new()
	local listeners = {}
	local public = {}

	function public:Connect(callback)
		if type(callback) ~= "function" then
			error("Connect takes a function", 2)
		end
		local connection = { Connected = true }
		listeners[connection] = callback
		function connection:Disconnect()
			connection.Connected = false
			listeners[connection] = nil
		end
		return connection
	end

	function public:Once(callback)
		local connection
		connection = public:Connect(function(...)
			connection:Disconnect()
			callback(...)
		end)
		return connection
	end

	function public:Wait()
		local thread = coroutine.running()
		public:Once(function(...)
			task.spawn(thread, ...)
		end)
		return coroutine.yield()
	end

	return public, function(...)
		for _, callback in table.clone(listeners) do
			task.spawn(callback, ...)
		end
	end
end

return Signal
