-- CollectionService:CreateCollection and GetCollections on a server: what
-- each query answers (the handle or the parse error), the handle's members,
-- which collections GetCollections finds an instance in (as their queries)
-- as tags, names and parents change, Root, and Destroy.
return function(h, origin)
	local CollectionService = game:GetService("CollectionService")
	local result = {}
	local function try(f)
		local ok, value = pcall(f)
		if not ok then
			return "error: " .. (tostring(value):gsub("^.-:%d+: ", ""))
		end
		return value
	end
	local function show(v)
		local kind = typeof(v)
		if kind == "Instance" then
			return "Instance:" .. v.ClassName .. ":" .. v.Name
		end
		return kind .. ":" .. tostring(v)
	end
	local folder = Instance.new("Folder")
	folder.Name = "Box"
	folder.Parent = workspace
	local a = h.part({ Name = "A", Position = origin + Vector3.new(0, 5, 0), Anchored = true })
	a:AddTag("Probe")
	local handles = {}
	local function make(key, query, root)
		local v = try(function()
			return CollectionService:CreateCollection(query, root)
		end)
		result["make_" .. key] = show(v)
		if typeof(v) == "CollectionHandle" then
			table.insert(handles, v)
		end
		return v
	end
	local queries = {
		probe = "Probe", part = "Part", tag = ".Probe", name = "#A", basepart = "BasePart",
		class_tag = "Part.Probe", class_name = "Part#A", list = "Part, Model", missing = ".Missing",
		child = "Workspace > Part", desc = "Workspace Part", folder_child = "Box > Part",
		star = "*", attr = '[Size = "x"]', trailing = "Part >", open = "(", comma = "Part,",
		dot = ".", empty = "", space = " ", hash = "#", amp = "Probe & Other",
	}
	for key, query in queries do
		make(key, query)
	end
	make("rooted", ".Probe", folder)
	make("number", 5 :: any)
	local function inside(instance)
		local found = try(function()
			return CollectionService:GetCollections(instance)
		end)
		if type(found) ~= "table" then
			return show(found)
		end
		local list = {}
		for _, c in found do
			table.insert(list, (c :: any).Query .. (if (c :: any).Root then "@" .. (c :: any).Root.Name else ""))
		end
		table.sort(list)
		return table.concat(list, " | ")
	end
	-- Combinators, property filters, a leading combinator and a root.
	local child = h.part({ Name = "Kid", Position = origin + Vector3.new(0, 9, 0), Anchored = true })
	child.Parent = a
	for key, query in {
		ws_child = "Workspace > Part", ws_desc = "Workspace >> Part", part_child = "Part > Part",
		part_desc = "Part >> Part", space_desc = "Part Part", lead_child = "> Part", lead_desc = ">> Part",
		prop_name = '[Name = "Kid"]', prop_bool = "[Anchored = true]", prop_number = "Part[Transparency = 0]",
		prop_ne = '[Name ~= "Kid"]', prop_attr = "[$Level = 3]", prop_bare = "[Name]", prop_lt = "[Transparency < 1]",
	} do
		make(key, query)
	end
	make("kid_root", "Part", a)
	child:SetAttribute("Level", 3)
	result.in_kid = inside(child)
	local stored = h.part({ Name = "Stored", Position = origin, Anchored = true })
	stored:AddTag("Probe")
	stored.Parent = game:GetService("ReplicatedStorage")
	result.in_stored = inside(stored)
	stored:Destroy()
	result.in_a = inside(a)
	result.in_folder = inside(folder)
	result.in_workspace = inside(workspace)
	a:RemoveTag("Probe")
	result.in_a_untagged = inside(a)
	a:AddTag("Probe")
	a.Name = "B"
	result.in_a_renamed = inside(a)
	a.Name = "A"
	a.Parent = folder
	result.in_a_moved = inside(a)
	h.beat()
	result.in_a_moved_beat = inside(a)
	local probe = handles[1]
	for _, c in handles do
		if (c :: any).Query == "Probe" then
			probe = c
		end
	end
	result.query = show((probe :: any).Query)
	result.root = show((probe :: any).Root)
	result.tostring = tostring(probe)
	result.set_query = show(try(function()
		(probe :: any).Query = "Other"
		return (probe :: any).Query
	end))
	local members = {}
	for _, name in
		{
			"Name", "Query", "Root", "Destroy", "Count", "Size", "Instances", "Members", "GetInstances",
			"GetMembers", "Get", "GetAll", "GetTagged", "Contains", "Has", "Matches", "Added", "Removed",
			"InstanceAdded", "InstanceRemoved", "ItemAdded", "ItemRemoved", "MemberAdded", "MemberRemoved",
			"Changed", "Destroying", "Destroyed", "OnAdded", "OnRemoved", "Observe", "Each", "ForEach",
			"Connect", "Disconnect", "Close", "Enabled", "Active", "Parent", "ClassName", "IsA",
			"GetChildren", "Clone", "Iterate", "Items", "List", "ToArray", "Instance", "Filter", "Selector",
		}
	do
		local ok, v = pcall(function()
			return (probe :: any)[name]
		end)
		if ok and v ~= nil then
			table.insert(members, name .. "=" .. typeof(v))
		end
	end
	result.members = table.concat(members, " ")
	result.bad_member = show(try(function()
		return (probe :: any).Bogus
	end))
	result.same_query_equal = tostring(CollectionService:CreateCollection("Probe") == probe)
	result.number_query = show(try(function()
		return (CollectionService:CreateCollection(5 :: any) :: any).Query
	end))
	-- ForEach and Enabled on a ".Probe" collection.
	local tag = CollectionService:CreateCollection(".Probe")
	result.enabled = show((tag :: any).Enabled)
	local calls = {}
	local returned = try(function()
		return (tag :: any):ForEach(function(...)
			local args = {}
			for _, v in { ... } do
				table.insert(args, show(v))
			end
			table.insert(calls, table.concat(args, ","))
		end)
	end)
	result.foreach_returned = show(returned)
	result.foreach_calls_now = table.concat(calls, " ; ")
	result.foreach_bad = show(try(function()
		return (tag :: any):ForEach(5)
	end))
	local late = h.part({ Name = "Late", Position = origin + Vector3.new(8, 5, 0), Anchored = true })
	late:AddTag("Probe")
	h.beat()
	result.foreach_calls_late = table.concat(calls, " ; ")
	result.set_enabled = show(try(function()
		(tag :: any).Enabled = false
		return (tag :: any).Enabled
	end))
	result.in_late_disabled = inside(late)
	late:RemoveTag("Probe")
	late:AddTag("Probe")
	h.beat()
	result.foreach_calls_disabled = table.concat(calls, " ; ")
	late:Destroy()
	pcall(function()
		(tag :: any):Destroy()
	end)
	result.destroy = show(try(function()
		return (probe :: any):Destroy()
	end))
	result.destroy_again = show(try(function()
		return (probe :: any):Destroy()
	end))
	result.query_after_destroy = show(try(function()
		return (probe :: any).Query
	end))
	result.in_a_destroyed = inside(a)
	for _, c in handles do
		pcall(function()
			(c :: any):Destroy()
		end)
	end
	for _, c in CollectionService:GetCollections(a) do
		(c :: any):Destroy()
	end
	result.in_a_all_destroyed = inside(a)
	a:Destroy()
	folder:Destroy()
	return result
end
