-- `rbxnative.Account` and `rbxnative.AI` on a player's device: what the
-- server says of this player (`Doorman.luau`), and what they ask of it. A
-- login happens in the player's own browser, never in the game.

local Signal = import("Signal")
local Notices = import("Notices")

local setup = host.setup
-- How long after a press the server's link may still open the browser.
local OPENS = 20

local Mine = {
	offered = {},
	logins = {},
	company = "",
	privacy = "",
	-- What they said about the AI: nil until asked.
	agreed = nil,
	-- Where a login stands: { step, why, login, url }, "Idle" when nowhere.
	now = { step = "Idle" },
	answers = {},
	-- Set by `Client.luau`: shows the page.
	show = function() end,
}
local sayUpdated
Mine.Updated, sayUpdated = Signal.new()

local Account, AI = {}, {}
Mine.Account, Mine.AI = Account, AI
local sayChanged
-- Hears a login linked.
Account.Changed, sayChanged = Signal.new()

local remote = nil
local pressed = -OPENS

-- Whether players can log in here at all.
function Account:IsAvailable()
	return #Mine.offered > 0
end

function Account:IsLoggedIn()
	return #Mine.logins > 0
end

-- "Google", "Apple" or "Discord", or nil for a guest.
function Account:GetProvider()
	return Mine.logins[1]
end

function Account:GetProviders()
	return table.clone(Mine.logins)
end

-- Shows the page to log in on. Playing on as a guest is always fine.
function Account:Prompt()
	if #Mine.offered > 0 then
		Mine.show()
	end
end

-- Whether TextGenerator can write for this player. False in a game without
-- a server, so have written lines for it.
function AI:IsAvailable()
	return Mine.company ~= "" and Mine.agreed ~= false
end

-- Reports an answer the player was shown, by its text: put it behind a
-- button of your own next to the answer. False if it isn't a recent one.
function AI:Report(text)
	if type(text) ~= "string" then
		error(`Report takes the answer's text, not a {typeof(text)}`, 2)
	end
	for at = #Mine.answers, 1, -1 do
		local answer = Mine.answers[at]
		local start = string.gsub(answer.text, "%.%.%.$", "")
		if answer.text == text or (start ~= "" and string.sub(text, 1, #start) == start) then
			Mine.report(answer)
			return true
		end
	end
	return false
end

table.freeze(Account)
table.freeze(AI)

-- The page's side ------------------------------------------------------------

-- Whether there is anything to show.
function Mine.on()
	return #Mine.offered > 0 or Mine.company ~= ""
end

local function tell(kind, value)
	if remote then
		remote:FireServer(kind, value)
	end
end
Mine.tell = tell

function Mine.start(login)
	pressed = os.clock()
	tell("Start", login)
end

function Mine.open()
	if Mine.now.url then
		host.request("Open", Mine.now.url)
	end
end

function Mine.agree(yes)
	Mine.agreed = yes
	tell("Agree", yes)
	sayUpdated()
end

function Mine.report(answer)
	local at = table.find(Mine.answers, answer)
	if at then
		table.remove(Mine.answers, at)
		tell("Report", answer.id)
		Notices.show({ Title = "Reported", Text = "The game's owner is told about this answer." })
		sayUpdated()
	end
end

-- What this copy may offer of the server's logins. An iPhone's has to have
-- Apple's beside the others, or none.
local function offers(theirs)
	local list = {}
	for _, login in setup.logins or {} do
		if table.find(theirs, login) then
			table.insert(list, login)
		end
	end
	if setup.platform == "iOS" and not table.find(list, "Apple") then
		return {}
	end
	return list
end

local asking = false

local function ask()
	if asking or Mine.agreed ~= nil then
		return
	end
	asking = true
	local function answered(yes)
		return function()
			asking = false
			Mine.agree(yes)
		end
	end
	Notices.show({
		Title = "Let an AI answer you?",
		Text = `What you write to it goes to {Mine.company}.`,
		Duration = 60,
		Buttons = {
			{ Text = "Allow", Callback = answered(true) },
			{ Text = "No", Callback = answered(false) },
		},
	})
	task.delay(60, function()
		asking = false
	end)
end

local hears = {}

function hears.Status(said)
	local before = #Mine.logins
	Mine.offered = offers(said.offered)
	Mine.logins = said.logins
	Mine.privacy, Mine.company, Mine.agreed = said.privacy, said.company, said.agreed
	if #Mine.logins ~= before then
		sayChanged()
	end
end

function hears.Step(said)
	-- The later steps of one login don't repeat all of it.
	if said.step ~= "Idle" then
		said.url = said.url or Mine.now.url
		said.login = said.login or Mine.now.login
	end
	local fresh = said.step == "Browser" and said.why == nil
	Mine.now = said
	if fresh and os.clock() - pressed < OPENS then
		pressed = -OPENS
		Mine.open()
	end
end

function hears.Answer(answer)
	table.insert(Mine.answers, answer)
	if #Mine.answers > 10 then
		table.remove(Mine.answers, 1)
	end
end

hears.Ask = ask

function hears.Prompt()
	Account:Prompt()
end

local function listen(made)
	remote = made
	made.OnClientEvent:Connect(function(kind, value)
		if hears[kind] then
			hears[kind](value)
			sayUpdated()
		end
	end)
	tell("Hello")
end

-- The remote comes from the server a little after the place, and only if it
-- has logins or an AI.
function Mine.listen()
	task.spawn(function()
		local storage = nil
		while not storage do
			storage = game:FindFirstChildOfClass("RobloxReplicatedStorage")
			task.wait(0.25)
		end
		local found = storage:FindFirstChild("Account")
		if found then
			listen(found)
			return
		end
		local waiting
		waiting = storage.ChildAdded:Connect(function(child)
			if child.Name == "Account" and child:IsA("RemoteEvent") then
				waiting:Disconnect()
				listen(child)
			end
		end)
	end)
end

return Mine
