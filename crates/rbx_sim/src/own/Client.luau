-- The interface starts here. What this returns is a client's `rbxnative`.

local UserInputService = game:GetService("UserInputService")

local Theme = import("Theme")
local Api = import("Api")
local Hud = import("Hud")
local Menu = import("Menu")
local Talk = import("Talk")
local Account = import("Account")
local Names = import("Names")

Theme.style = host.setup.style
Api.rebuild()

-- The thumbstick and the jump button do nothing behind the menu. By their
-- frame: `Enabled` is the PlayerModule's, and a game may have hidden them.
local touch: GuiObject?
local function showTouch(show)
	if show then
		if touch then
			touch.Visible = true
		end
		touch = nil
		return
	end
	local player = game:GetService("Players").LocalPlayer
	local gui = player and player:FindFirstChildOfClass("PlayerGui")
	local screen = gui and gui:FindFirstChild("TouchGui")
	local controls = screen and screen:FindFirstChild("TouchControlFrame")
	if controls and controls:IsA("GuiObject") and controls.Visible then
		touch = controls
		controls.Visible = false
	end
end

Menu.Opened:Connect(function()
	Hud.dim(Theme.style ~= "Classic")
	Talk.dim(true)
	showTouch(false)
end)
Menu.Closed:Connect(function()
	Hud.dim(false)
	Talk.dim(false)
	showTouch(true)
end)

host.onState(Api.update)
host.onNames(Names.update)
Talk.start(function()
	Talk.update(Api.state)
end)
Account.show = function()
	Menu.show("Account")
end
Account.listen()

-- The key that lets go of a text box, Escape or Return, does nothing else.
local letGo = false
UserInputService.TextBoxFocusReleased:Connect(function()
	letGo = true
	task.delay(0, function()
		letGo = false
	end)
end)

UserInputService.InputBegan:Connect(function(input, processed)
	local kind = input.UserInputType
	local keys = kind == Enum.UserInputType.Keyboard
	if not keys and not string.find(kind.Name, "Gamepad") then
		return
	end
	local name = input.KeyCode.Name
	if name == "Escape" or name == "ButtonStart" then
		if not letGo and UserInputService:GetFocusedTextBox() == nil then
			Menu.escape()
		end
	elseif Menu.open then
		if not letGo and UserInputService:GetFocusedTextBox() == nil then
			Menu.key(name)
		end
	elseif not processed and Talk.key(name) then
		return
	elseif name == "Tab" and not processed then
		Hud.folded = not Hud.folded
		Hud.update(Api.state)
	end
end)

return table.freeze({
	version = host.setup.version,
	App = import("App")(true),
	CoreGui = Api.CoreGui,
	Multiplayer = import("Multiplayer").api,
	Account = Account.Account,
	AI = Account.AI,
	Ads = import("Ads").api,
})
