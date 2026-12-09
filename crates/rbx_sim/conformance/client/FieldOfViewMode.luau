-- FieldOfViewMode on the client: waits for the window to be W x H, then
-- sets a mode and its angle ("set"), puts the camera back to Vertical at
-- 70 ("reset"), or only reads ("read"): the three angles and the viewport.
local SET = {
	Vertical = "FieldOfView",
	Diagonal = "DiagonalFieldOfView",
	MaxAxis = "MaxAxisFieldOfView",
}
local ANGLE = { Vertical = 70, Diagonal = 90, MaxAxis = 90 }

return function(ch, step, mode, width, height)
	local camera = workspace.CurrentCamera
	for _ = 1, 600 do
		if not width or camera.ViewportSize == Vector2.new(width, height) then
			break
		end
		ch.beats(1)
	end
	if step == "set" then
		camera.FieldOfViewMode = Enum.FieldOfViewMode[mode]
		camera[SET[mode]] = ANGLE[mode]
	elseif step == "reset" then
		camera.FieldOfViewMode = Enum.FieldOfViewMode.Vertical
		camera.FieldOfView = 70
	end
	ch.beats(2)
	local round = function(x)
		return math.round(x * 100) / 100
	end
	return {
		mode = camera.FieldOfViewMode.Name,
		vertical = round(camera.FieldOfView),
		diagonal = round(camera.DiagonalFieldOfView),
		max_axis = round(camera.MaxAxisFieldOfView),
		viewport = string.format("%dx%d", camera.ViewportSize.X, camera.ViewportSize.Y),
	}
end
