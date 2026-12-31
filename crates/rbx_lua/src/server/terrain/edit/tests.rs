use rbx_dom::{Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::Runtime;

fn place() -> (WeakDom, rbx_dom::Ref) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let terrain = dom.new_instance("Terrain", "Terrain", Some(workspace));
    (dom, terrain)
}

/// What one command bar run on `dom` prints.
fn run(bar: &mut Runtime, dom: &mut WeakDom, source: &str) -> Vec<String> {
    bar.start(source);
    bar.resume_in(dom).output.lines().to_vec()
}

#[test]
fn an_edit_follows_the_place_between_runs() {
    let (mut dom, terrain) = place();
    let mut bar = Runtime::lent(&mut dom, ReflectionDatabase::embedded()).unwrap();
    let fill = "workspace.Terrain:FillRegion(Region3.new(Vector3.zero, Vector3.one * 8), 4, Enum.Material.Rock) \
                print(workspace.Terrain:CountCells())";
    assert_eq!(run(&mut bar, &mut dom, fill), ["8"]);
    // An undo puts the old bytes back behind the bar's back.
    dom.set_property(
        terrain,
        "SmoothGrid",
        Variant::Unknown {
            type_id: 1,
            raw: Default::default(),
        },
    )
    .unwrap();
    let count = "print(workspace.Terrain:CountCells())";
    assert_eq!(run(&mut bar, &mut dom, count), ["0"]);
}

/// Helpers every case below runs with: `R` makes a region from two corners,
/// `E` gives the error a call raises, without the position.
const PRELUDE: &str = r#"
local T = workspace.Terrain
local M = Enum.Material
local function R(a, b) return Region3.new(a, b) end
local function V(x, y, z) return Vector3.new(x, y, z) end
local function E(f, ...)
    local ok, e = pcall(f, ...)
    return ok and "no error" or (tostring(e):gsub("^[^:]*:%d+: ", ""))
end
local function N(v) return string.format("%.3f", v) end
local function cell(x, y, z)
    local m, o = T:ReadVoxels(R(V(x, y, z) * 4, V(x + 1, y + 1, z + 1) * 4), 4)
    local c = T:ReadVoxelChannels(R(V(x, y, z) * 4, V(x + 1, y + 1, z + 1) * 4), 4,
        { "SolidMaterial", "SolidOccupancy", "LiquidOccupancy" })
    return m[1][1][1].Name .. " " .. N(o[1][1][1]) .. " / " .. c.SolidMaterial[1][1][1].Name
        .. " " .. N(c.SolidOccupancy[1][1][1]) .. " " .. N(c.LiquidOccupancy[1][1][1])
end
local function vox(x, y, z)
    local m, o = T:ReadVoxels(R(V(x, y, z) * 4, V(x + 1, y + 1, z + 1) * 4), 4)
    return m[1][1][1].Name .. " " .. N(o[1][1][1])
end
local function one(m, o) return { { { m } } }, { { { o } } } end
local function cube(v) return { { { v, v }, { v, v } }, { { v, v }, { v, v } } } end
local C0 = R(V(0, 0, 0), V(4, 4, 4))
T:Clear()
"#;

/// What Studio 0.751's Command Bar printed for the same calls (measured
/// on a blank place, see the PR).
const STUDIO: &[(&str, &str)] = &[
    // Regions are not refused for being off the grid: corners divide by 4
    // and truncate toward zero.
    ("T:FillRegion(R(V(1, 0, 0), V(5, 4, 4)), 4, M.Rock) print(T:CountCells())", "1"),
    ("T:FillRegion(R(V(-3, 0, 0), V(1, 4, 4)), 4, M.Rock) print(T:CountCells())", "0"),
    (
        "local s = T:ReadVoxels(R(V(1, 1, 1), V(13, 9, 5)), 4).Size print(s.X, s.Y, s.Z)",
        "3 2 1",
    ),
    ("print(E(T.ReadVoxels, T, R(V(4, 0, 0), V(0, 4, 4)), 4))", "Region is too large"),
    (
        "print(E(T.ReadVoxels, T, R(V(0, 0, 0), V(512, 512, 1028)), 4))",
        "Region is too large",
    ),
    ("print(E(T.ReadVoxels, T, C0, 8))", "Resolution has to be 4"),
    // Materials terrain has not got land as Grass.
    ("T:FillRegion(C0, 4, M.Plastic) print(cell(0, 0, 0))", "Grass 1.000 / Grass 1.000 0.000"),
    ("print(E(T.GetMaterialColor, T, M.Air))", "Unsupported terrain material"),
    ("print(E(T.SetMaterialColor, T, M.Water, Color3.new()))", "Unsupported terrain material"),
    ("print(E(T.GetMaterialColor, T, M.Plastic))", "Invalid terrain material"),
    (
        "T:SetMaterialColor(M.Rock, Color3.new(2, -1, 0.5)) \
         local c = T:GetMaterialColor(M.Rock) print(N(c.R), N(c.G), N(c.B))",
        "1.000 0.000 0.502",
    ),
    ("print(E(T.FillBlock, T, CFrame.new(), V(4, 4, 4), nil))", "Argument 3 missing or nil"),
    ("print(E(T.FillBall, T, V(0, 0, 0), -1, M.Rock))", "Extents cannot be empty"),
    ("print(E(T.FillBlock, T, CFrame.new(), V(-4, 4, 4), M.Rock))", "Extents cannot be empty"),
    (
        "print(E(T.WriteVoxels, T, R(V(0, 0, 0), V(8, 8, 8)), 4, one(M.Rock, 1)))",
        "Bad argument materials to 'WriteVoxels' (2x2x2 array expected)",
    ),
    (
        "print(E(T.WriteVoxels, T, R(V(0, 0, 0), V(8, 8, 8)), 4, \
         { {}, {} }, { {}, {} }))",
        "Bad argument materials[1] to 'WriteVoxels' (2x2 array expected)",
    ),
    (
        "print(E(T.WriteVoxels, T, C0, 4, { { { \"Rock\" } } }, { { { 1 } } }))",
        "Bad argument materials[1][1][1] to 'WriteVoxels' (Enum.Material expected, got string)",
    ),
    (
        "local o = cube(1) o[1][1] = { 1 } \
         print(E(T.WriteVoxels, T, R(V(0, 0, 0), V(8, 8, 8)), 4, cube(M.Rock), o))",
        "Bad argument occupancy[1][1] to 'WriteVoxels' (2-element array expected)",
    ),
    (
        "print(E(T.WriteVoxelChannels, T, R(V(0, 0, 0), V(12, 4, 4)), 4, \
         { SolidOccupancy = { { { 1 } } } }))",
        "Array of size 4 expected for X dimension",
    ),
    (
        "print(E(T.ReadVoxelChannels, T, C0, 4, { \"Foo\" }))",
        "Unknown channel id 'Foo'",
    ),
    (
        "T:FillRegion(C0, 4, M.Rock) \
         print(T:ReadVoxelChannels(C0, 4, { \"SolidMaterialIndex\" }).SolidMaterialIndex[1][1][1])",
        "8",
    ),
    (
        "T:WriteVoxelChannels(C0, 4, { SolidMaterialIndex = { { { 5 } } }, \
         SolidOccupancy = { { { 1 } } } }) print(cell(0, 0, 0))",
        "Brick 1.000 / Brick 1.000 0.000",
    ),
    // WriteVoxels and water.
    ("T:WriteVoxels(C0, 4, one(M.Water, 0.5)) print(cell(0, 0, 0))", "Water 0.500 / Air 0.000 0.502"),
    (
        "T:FillRegion(C0, 4, M.Rock) T:WriteVoxels(C0, 4, one(M.Water, 1)) print(cell(0, 0, 0))",
        "Water 1.000 / Air 0.000 1.000",
    ),
    (
        "T:WriteVoxels(C0, 4, one(M.Rock, 0.5)) T:WriteVoxels(C0, 4, one(M.Water, 0.75)) \
         print(cell(0, 0, 0))",
        "Rock 0.500 / Rock 0.502 0.749",
    ),
    (
        "T:FillRegion(C0, 4, M.Water) T:WriteVoxels(C0, 4, one(M.Rock, 0.5)) print(cell(0, 0, 0))",
        "Rock 0.500 / Rock 0.502 1.000",
    ),
    ("T:WriteVoxels(C0, 4, one(M.Rock, 0.002)) print(vox(0, 0, 0))", "Rock 0.004"),
    ("T:WriteVoxels(C0, 4, one(M.Rock, -1)) print(vox(0, 0, 0))", "Air 0.000"),
    // WriteVoxelChannels stores 255ths.
    (
        "T:WriteVoxelChannels(C0, 4, { SolidMaterial = { { { M.Snow } } }, \
         SolidOccupancy = { { { 0.5 } } }, LiquidOccupancy = { { { 0.75 } } } }) print(cell(0, 0, 0))",
        "Snow 0.496 / Snow 0.498 0.749",
    ),
    (
        "T:WriteVoxelChannels(C0, 4, { SolidMaterial = { { { M.Snow } } }, \
         SolidOccupancy = { { { 0 } } }, LiquidOccupancy = { { { 2 } } } }) print(cell(0, 0, 0))",
        "Water 0.992 / Air 0.000 0.996",
    ),
    // ReplaceMaterial keeps how full a cell is.
    (
        "T:WriteVoxels(C0, 4, one(M.Rock, 0.75)) T:ReplaceMaterial(C0, 4, M.Rock, M.Water) \
         print(vox(0, 0, 0))",
        "Water 0.750",
    ),
    // CopyRegion and PasteRegion.
    (
        "print(E(T.CopyRegion, T, \
         Region3int16.new(Vector3int16.new(0, 0, 0), Vector3int16.new(-1, 0, 0))))",
        "The region can not be empty or inverted.",
    ),
    (
        "T:FillRegion(C0, 4, M.Rock) \
         local r = T:CopyRegion(Region3int16.new(Vector3int16.new(0, 0, 0), Vector3int16.new(1, 2, 1))) \
         T:PasteRegion(r, Vector3int16.new(4, 0, 0), true) \
         print(r.Parent, r.SizeInCells, r.IsSmooth, T:CountCells(), cell(4, 0, 0))",
        "nil 2, 3, 2 true 2 Rock 1.000 / Rock 1.000 0.000",
    ),
    (
        "print(E(T.PasteRegion, T, nil, Vector3int16.new(), true))",
        "region has to be a TerrainRegion",
    ),
];

#[test]
fn terrain_calls_answer_like_studio() {
    let (mut dom, _) = place();
    let mut bar = Runtime::lent(&mut dom, ReflectionDatabase::embedded()).unwrap();
    let mut wrong = Vec::new();
    for (source, studio) in STUDIO {
        let got = run(&mut bar, &mut dom, &format!("{PRELUDE}{source}")).join("\n");
        if got != *studio {
            wrong.push(format!("{source}\n  studio: {studio}\n  ours:   {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
