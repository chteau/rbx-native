-- Vector3's members, on Luau's native vector type: what this returns is
-- that type's metatable. Written in Luau rather than as host functions so
-- a member call stays inside the VM (the vector library's builtins are
-- fastcalls), which is the point of Vector3 being a value.
local vector, error, type, typeof, select, tostring, tonumber =
	vector, error, type, typeof, select, tostring, tonumber
local dot, cross, angle = vector.dot, vector.cross, vector.angle
local abs, floor, ceil, sign = vector.abs, vector.floor, vector.ceil, vector.sign
local vmin, vmax = vector.min, vector.max
local mabs, mmax = math.abs, math.max

local function vectorArg(value, n, name)
	if type(value) ~= "vector" then
		if value == nil then
			error(`missing argument #{n} (Vector3 expected)`, 3)
		end
		error(`invalid argument #{n} to '{name}' (Vector3 expected, got {typeof(value)})`, 3)
	end
end

local function numberArg(value, n, name)
	local number = tonumber(value)
	if number == nil then
		error(`invalid argument #{n} to '{name}' (number expected, got {typeof(value)})`, 3)
	end
	return number
end

local methods = {}

function methods.Dot(a, b)
	vectorArg(a, 1, "Dot")
	vectorArg(b, 2, "Dot")
	return dot(a, b)
end

function methods.Cross(a, b)
	vectorArg(a, 1, "Cross")
	vectorArg(b, 2, "Cross")
	return cross(a, b)
end

function methods.Lerp(a, b, t)
	vectorArg(a, 1, "Lerp")
	vectorArg(b, 2, "Lerp")
	return a + (b - a) * numberArg(t, 3, "Lerp")
end

function methods.Angle(a, b, axis)
	vectorArg(a, 1, "Angle")
	vectorArg(b, 2, "Angle")
	if axis ~= nil then
		vectorArg(axis, 3, "Angle")
	end
	-- Its result is a float32, like the vectors' own components.
	return vector.create(angle(a, b, axis), 0, 0).x
end

local function close(x, y, epsilon)
	return mabs(x - y) <= epsilon * (1 + mmax(mabs(x), mabs(y)))
end

function methods.FuzzyEq(a, b, epsilon)
	vectorArg(a, 1, "FuzzyEq")
	vectorArg(b, 2, "FuzzyEq")
	epsilon = if epsilon == nil then 1e-5 else numberArg(epsilon, 3, "FuzzyEq")
	return close(a.x, b.x, epsilon) and close(a.y, b.y, epsilon) and close(a.z, b.z, epsilon)
end

local function unary(name, f)
	methods[name] = function(a)
		vectorArg(a, 1, name)
		return f(a)
	end
end
unary("Abs", abs)
unary("Floor", floor)
unary("Ceil", ceil)
unary("Sign", sign)

local function fold(name, f)
	methods[name] = function(a, ...)
		vectorArg(a, 1, name)
		for i = 1, select("#", ...) do
			local b = select(i, ...)
			vectorArg(b, i + 1, name)
			a = f(a, b)
		end
		return a
	end
end
fold("Min", vmin)
fold("Max", vmax)

-- Roblox still answers to the deprecated lowercase spellings.
for _, name in { "Dot", "Cross", "Lerp", "Angle", "FuzzyEq", "Abs", "Floor", "Ceil", "Sign" } do
	methods[string.lower(string.sub(name, 1, 1)) .. string.sub(name, 2)] = methods[name]
end

-- Arithmetic the VM doesn't do itself (`v + 1`, `v * cf`) fails with its
-- own words; without these, the other operand's metamethod would answer
-- for a Vector3 on the left (`v + Vector2.new()`).
local meta = {}
for _, op in { "add", "sub", "mul", "div", "idiv", "mod", "pow" } do
	meta["__" .. op] = function(a, b)
		error(`attempt to perform arithmetic ({op}) on {typeof(a)} and {typeof(b)}`, 2)
	end
end

function meta.__newindex(_, key)
	error(`{tostring(key)} cannot be assigned to`, 0)
end

meta.__type = "Vector3"
meta.__metatable = "The metatable is locked"

-- What `index` in `vector3.rs` doesn't answer itself. It stands between
-- this and the script that asked, so the error is the level above it's.
local function member(v, key)
	-- The VM reads `v.X` itself, but not `v[key]`, an import chain
	-- (`Vector3.xAxis.X`) or a host `getfield`.
	if key == "X" or key == "x" then
		return v.x
	elseif key == "Y" or key == "y" then
		return v.y
	elseif key == "Z" or key == "z" then
		return v.z
	end
	if type(key) ~= "string" then
		error(`invalid argument #2 (string expected, got {typeof(key)})`, 3)
	end
	error(`{key} is not a valid member of Vector3`, 0)
end

return meta, methods, member
