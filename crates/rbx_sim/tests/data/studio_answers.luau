-- Asks each of LINES in the same small scene and prints its answer.
local old = workspace:FindFirstChild("DUMB") if old then old:Destroy() end
local folder = Instance.new("Folder") folder.Name = "DUMB"
local part = Instance.new("Part") part.Name = "P" part.Anchored = true part.Position = Vector3.new(0,700,0) part.Parent = folder
Instance.new("SpecialMesh", part).Name = "Mesh"
folder.Parent = workspace
local hit = Instance.new("Part") hit.Name = "Hit" hit.Anchored = true hit.Size = Vector3.new(4,4,4) hit.Position = Vector3.new(300,700,300) hit.Parent = workspace
local loose = Instance.new("Model") loose.Name = "Loose"
local cf = CFrame.new(1,2,3) * CFrame.Angles(0.3,0.5,0.7)
local PRE = "local part,folder,loose,hit,cf = ... ; "
local function show(v)
    local t = typeof(v)
    if t == "table" then local n = 0 for _ in pairs(v) do n += 1 end return "{" .. n .. "}" end
    if t == "string" then return '"' .. v .. '"' end
    local ok, s = pcall(tostring, v)
    return t .. ":" .. (ok and s or "?" .. tostring(s))
end
local out = {}
for i, line in LINES do
    local f, e = loadstring(PRE .. "return " .. line, "=t")
    if not f then f, e = loadstring(PRE .. line, "=t") end
    if not f then out[i] = "SYNTAX " .. tostring(e) continue end
    local done
    local th = task.spawn(function()
        local r = table.pack(pcall(f, part, folder, loose, hit, cf))
        local parts = {}
        if r[1] then for k = 2, r.n do parts[k-1] = show(r[k]) end done = table.concat(parts, " | ")
        else done = "ERROR " .. (type(r[2]) == "string" and r[2] or show(r[2])) end
    end)
    local t0 = os.clock()
    while not done and os.clock() - t0 < 1.2 do task.wait() end
    if not done then pcall(task.cancel, th) end
    out[i] = string.gsub(done or "HANGS", "[\128-\255%z\1-\31]", function(c) return string.format("\\x%02x", string.byte(c)) end)
end
folder:Destroy() hit:Destroy()
for i, answer in out do
    print("@@" .. i .. "@@" .. answer)
end
