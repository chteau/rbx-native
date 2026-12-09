-- The newer ImageCombineTypes on an EditableImage, enough samples to pin
-- their arithmetic: each mode draws three colours over three canvases at
-- Transparency 0, 0.25 and 0.5, and once over a half transparent canvas.
return function(h)
	local AssetService = game:GetService("AssetService")
	local r = {}
	local canvases = { { 100, 150, 200 }, { 30, 60, 90 }, { 220, 240, 10 } }
	local paints = { { 200, 100, 50 }, { 250, 20, 128 }, { 0, 255, 77 } }
	local function draw(mode, dest, destTransparency, src, transparency)
		return h.try(function()
			local image = AssetService:CreateEditableImage({ Size = Vector2.one })
			image:DrawRectangle(Vector2.zero, Vector2.one, Color3.fromRGB(dest[1], dest[2], dest[3]), destTransparency, Enum.ImageCombineType.Overwrite)
			image:DrawRectangle(Vector2.zero, Vector2.one, Color3.fromRGB(src[1], src[2], src[3]), transparency, Enum.ImageCombineType[mode])
			local b = image:ReadPixelsBuffer(Vector2.zero, Vector2.one)
			image:Destroy()
			return string.format("%d,%d,%d,%d", buffer.readu8(b, 0), buffer.readu8(b, 1), buffer.readu8(b, 2), buffer.readu8(b, 3))
		end)
	end
	for _, mode in { "Darken", "Lighten", "Screen", "Overlay", "SoftLight", "HardLight", "Difference" } do
		for i, dest in canvases do
			for j, src in paints do
				for _, t in { 0, 0.25, 0.5 } do
					r[string.format("%s_%d%d_%s", mode, i, j, t)] = draw(mode, dest, 0, src, t)
				end
			end
		end
		r[mode .. "_half_canvas"] = draw(mode, canvases[1], 0.5, paints[1], 0.25)
	end
	return r
end
