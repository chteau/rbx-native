---
name: build-mesh-in-place
description: Modeling custom meshes inside the editor with EditableMesh, no Blender needed. Covers profiles turned on a lathe, sweeps along a path, chamfered boxes, plates cut from an outline, joining pieces, hard and soft edges, UVs, vertex colours, triangle budgets, collision, how to keep a mesh, and checks for holes and flipped faces. Pull it for props, trims, vases, weapons, pipes, rings, slash and shockwave shapes, or when Blender isn't available. For creatures and characters use build-3d-modeling.
---

# Modeling meshes in place

Goal: clean shapes that parts can't make, built by script and looked at from every side.

If you have `edit_model` (rbx-native's MCP tool), use it for every solid model instead: it does all of section 2 for you and what it makes stays in the place (`build-model-in-steps`). Build a mesh by script when a script has to change it while the game runs, or when it is an open sheet.

Otherwise, ask whether you need a mesh. Straight walls, crates and most furniture are better as parts (`build-modeling`): they collide exactly, take materials and stay editable. Use a mesh for turned shapes (vases, columns, wheels), swept shapes (pipes, rails, horns), soft edges, flat cut-outs, and effect shapes (rings, crescents, domes).

## 1. Plan in tables

Write the shape as numbers before code: a profile (radius and height pairs), an outline, or a path. Real sizes in studs: a character is about 5 tall. Build one function that reads the tables, so a change is a rerun.

**Triangle budgets:** small prop 100 to 500, hero prop 500 to 3,000, building piece 200 to 1,500, effect shape under 300. An `EditableMesh` holds at most 60,000 vertices and 20,000 triangles, a quad counting as two. Spend them on the outline seen from the side; a flat face needs none.

**Sides on a round shape:** 8 for a pole, 12 to 16 for something held, 24 to 32 only for a big smooth thing seen up close.

## 2. The toolkit

A small kit covers nearly everything: `ring` rows joined by `skin`, and caps.

```lua
local AssetService = game:GetService("AssetService")
local Kit = {}

-- A row of vertices from a list of points.
function Kit.row(mesh, points)
	local ids = {}
	for i, p in points do ids[i] = mesh:AddVertex(p) end
	return ids
end

-- Faces between two rows of the same length. `closed` joins the last to the first.
function Kit.skin(mesh, lower, upper, closed)
	local n, faces = #lower, {}
	for i = 1, closed and n or n - 1 do
		local j = i % n + 1
		table.insert(faces, mesh:AddFace(lower[i], upper[i], upper[j], lower[j]))
	end
	return faces
end

-- Closes a row with a fan. `up` says which side faces out.
function Kit.cap(mesh, row, up)
	local middle = Vector3.zero
	for _, id in row do middle += mesh:GetPosition(id) end
	local centre = mesh:AddVertex(middle / #row)
	for i = 1, #row do
		local a, b = row[i], row[i % #row + 1]
		local face = if up then mesh:AddTriangle(centre, b, a) else mesh:AddTriangle(centre, a, b)
		local flat = mesh:AddNormal(Vector3.new(0, up and 1 or -1, 0))
		mesh:SetFaceNormals(face, { flat, flat, flat })
	end
end

function Kit.circle(radius, y, sides)
	local points = {}
	for i = 1, sides do
		local a = (i - 1) / sides * math.pi * 2
		points[i] = Vector3.new(math.cos(a) * radius, y, math.sin(a) * radius)
	end
	return points
end

-- A profile of {radius, height} pairs, bottom to top, turned round the Y axis.
function Kit.lathe(profile, sides)
	local mesh, rows = AssetService:CreateEditableMesh(), {}
	for i, p in profile do rows[i] = Kit.row(mesh, Kit.circle(p[1], p[2], sides)) end
	for i = 1, #rows - 1 do Kit.skin(mesh, rows[i], rows[i + 1], true) end
	Kit.cap(mesh, rows[1], false)
	Kit.cap(mesh, rows[#rows], true)
	return mesh
end

-- The same check for every mesh: each edge must belong to exactly two faces.
function Kit.check(mesh)
	local edges, triangles = {}, 0
	for _, face in mesh:GetFaces() do
		local v = mesh:GetFaceVertices(face)
		triangles += #v - 2
		for i = 1, #v do
			local a, b = v[i], v[i % #v + 1]
			local key = math.min(a, b) .. ":" .. math.max(a, b)
			edges[key] = (edges[key] or 0) + 1
		end
	end
	local open = 0
	for _, count in edges do if count ~= 2 then open += 1 end end
	return triangles, open
end

local vase = Kit.lathe({ { 0.6, 0 }, { 0.95, 0.5 }, { 1.1, 1.2 }, { 0.8, 2.1 }, { 0.42, 2.7 }, { 0.6, 3.1 } }, 16)
local triangles, open = Kit.check(vase)
print("triangles", triangles, "open edges", open)
```

- **Lathe:** vases, columns, bottles, wheels, bells, helmets, shockwave rings (a thin profile that returns to its start).
- **Sweep:** a small outline carried along a path. At each point, turn the outline to face along the path and carry the last "up" direction on, rather than using world up, or it twists where the path goes vertical. Pipes, rails, horns, handles, roots.
- **Cut-out:** an outline as front and back rows, `skin` between them, caps on both sides. Fan caps only work for outlines that are visible from their middle; split others into pieces. Blades, signs, brackets, crescents.
- **Chamfered box:** eight corners each cut into three points. A chamfer of 2 to 5% of the size catches light along every edge, and it's the biggest step from "box" to "model".

## 3. Hard and soft edges

A vertex is shared, its normal isn't. New faces reuse the normals of vertices they share, so everything comes out smooth, and a smooth box looks inflated.

- **Hard edge:** give the face its own normal: `local n = mesh:AddNormal()` then `SetFaceNormals(face, { n, n, n, n })`. The caps above do this.
- Rule: hard where the angle between two faces is over about 40 degrees, soft below.
- **Flat, low-poly look:** one new normal per face, everywhere.
- Shading that looks dirty on a flat area nearly always means a soft normal that should be hard.

## 4. Faces point outward

Only the front of a face is drawn: the side from which its vertices run counterclockwise. If you see inside the model, reverse the order. `MeshPart.DoubleSided` hides the mistake and costs more; keep it for leaves, cloth and effect shapes.

## 5. Colour and UVs

- **Vertex colours** need no texture and no upload: `AddColor(color, alpha)` and `SetFaceColors(face, ids)`. Best choice for low-poly props. Keep to 3 to 6 colours.
- **UVs** are for textures: `AddUV(Vector2)` and `SetFaceUVs`. A lathe unrolls to a rectangle: U round, V along the profile by real length, not by row number, or it stretches. Put the seam at the back.
- For a scrolling effect texture (energy ring, slash), run U along the motion from 0 to 1 and V across.

## 6. Put it in the place

```lua
local AssetService = game:GetService("AssetService")
local mesh = AssetService:CreateEditableMesh()
local a, b, c = mesh:AddVertex(Vector3.new(0, 0, 0)), mesh:AddVertex(Vector3.new(0, 0, 2)), mesh:AddVertex(Vector3.new(2, 0, 0))
mesh:AddTriangle(a, b, c)

local part = AssetService:CreateMeshPartAsync(Content.fromObject(mesh))
part.Name, part.Anchored = "Triangle", true
part.Position = Vector3.new(0, 5, 0)
part.Parent = workspace
```

- Collision comes from `CreateMeshPartAsync`. After editing the mesh later, call it again and `ApplyMesh` the result onto the part. Looks update at once, collision doesn't.
- Pick `CollisionFidelity`: `Box` for small props, `Hull` for most, `PreciseConvexDecomposition` only when players walk in or on it. For effect shapes turn collision, touch and query off.
- One mesh can serve many parts. Use the same content for every copy.

## 7. Keeping it

An `EditableMesh` lives in memory. **Saving the place does not keep it,** and neither does a `MeshPart` made from it. Choose with the user, before they lose work:

1. **Build at run time:** keep the script and its tables in the game and make the mesh when it starts. No upload, but it counts against a tight memory budget on players' devices. Convert it with `CreateDataModelContentAsync` and `Destroy` the editable copy when it no longer changes.
2. **Make it with `edit_model`** if it is solid: a union keeps its shape in the place itself.
3. **Upload it as an asset:** permanent and cheap to load. It goes on the user's account, so ask first, naming the mesh.

Say plainly which one you did. "It's in the place" is not true for a mesh that disappears on reload.

## 8. Look and check

1. `Kit.check`: no open edges on a solid shape, triangles within budget.
2. `render_sheet` (rbx-native's MCP tool) on the part: six sides on one sheet. In Studio, `screen_capture` from front, side, top and three-quarter. Then one picture at the size it has in the game, next to a character for scale.
3. Turn it against the light: hard edges crisp, soft areas free of dark patches, nothing visible from inside.
4. Compare the outline with the reference or your table. Fix proportions first, details last.

## Checklist

- [ ] A mesh was really needed; parts wouldn't do.
- [ ] Shape defined by tables, built by one function.
- [ ] Edges chamfered; hard and soft normals set on purpose.
- [ ] No open edges, no flipped faces, triangles counted.
- [ ] Collision chosen and tested by walking into it.
- [ ] The user knows how the mesh is kept, and agreed to any upload.
