-- `pcall` and its kin with a binding's error as the text Roblox gives, and the
-- globals Roblox changed beside them.
local text, rawpcall, rawxpcall, resume = ...
local function caught(ok, ...)
	if ok then
		return true, ...
	end
	return false, text((...))
end
pcall = function(...)
	if select("#", ...) == 0 then
		error("missing argument #1", 2)
	end
	return caught(rawpcall(...))
end
ypcall = pcall
collectgarbage = function(what)
	if what ~= "count" then
		error("collectgarbage must be called with 'count'; use gcinfo() instead", 2)
	end
	return gcinfo()
end
stats = function()
	return game:GetService("Stats")
end
Stats, Version = stats, version
-- Labels for the memory profiler, which has nothing to show here.
local category = "=Script"
debug.getmemorycategory = function()
	return category
end
debug.setmemorycategory = function(name)
	local before = category
	category = name
	return before
end
debug.resetmemorycategory = function()
	category = "=Script"
end
xpcall = function(f, handler, ...)
	return rawxpcall(f, function(e)
		return handler(text(e))
	end, ...)
end
coroutine.resume = function(co, ...)
	return caught(resume(co, ...))
end
