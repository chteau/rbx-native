//! `Terrain`'s methods from the command bar in Edit: the conformance spec a
//! live server recorded (TerrainFill), run through `rbx_lua::Runtime`, must
//! read back the same voxels. Studio 0.751's command bar gives those same
//! values in edit mode, colours aside (a new place stores Studio's own).

use rbx_dom::WeakDom;
use rbx_reflection::ReflectionDatabase;
use rbx_sim::conformance::{compare, golden, TESTS};

/// `Harness.round` and `Harness.vec`, the only helpers TerrainFill uses.
const HARNESS: &str = r#"
local h = {}
function h.round(x, digits)
	local m = 10 ^ (digits or 4)
	return math.floor(x * m + 0.5) / m
end
function h.vec(v, digits)
	local d = digits or 2
	return string.format("%s,%s,%s", h.round(v.X, d), h.round(v.Y, d), h.round(v.Z, d))
end
"#;

#[test]
fn terrain_fill_from_the_command_bar_matches_roblox() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Terrain", "Terrain", Some(workspace));
    let mut bar = rbx_lua::Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    let test = TESTS.iter().find(|t| t.name == "TerrainFill").unwrap();
    let source = format!(
        "{HARNESS}\nlocal spec = (function()\n{}\nend)()\n\
         print(game:GetService(\"HttpService\"):JSONEncode(spec(h, Vector3.new(2000, 300, 2000))))",
        test.source
    );
    let output = bar.run(&source).unwrap();
    let ours = serde_json::from_str(output.lines().last().unwrap()).unwrap();
    let rows = compare(test, &golden(test.name).unwrap(), &ours);
    let failed: Vec<_> = rows.iter().filter(|r| !r.pass).collect();
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(rows.len() > 90, "{} fields compared", rows.len());
}

/// The `SmoothGrid` and `PhysicsGrid` bytes of `dom`'s terrain.
fn grids(dom: &WeakDom) -> [rbx_dom::Blob; 2] {
    let workspace = dom
        .root_refs()
        .iter()
        .find_map(|r| dom.get(*r).filter(|i| i.class() == "Workspace"))
        .expect("a Workspace");
    let terrain = workspace
        .children()
        .iter()
        .find_map(|r| dom.get(*r).filter(|i| i.class() == "Terrain"))
        .expect("a Terrain");
    ["SmoothGrid", "PhysicsGrid"].map(|name| match terrain.properties().get(name) {
        Some(rbx_dom::Variant::Unknown { raw, .. }) => raw.clone(),
        Some(rbx_dom::Variant::String(text)) => text.as_bytes().to_vec().into(),
        other => panic!("{name}: {other:?}"),
    })
}

#[test]
fn a_command_bar_edit_saves_in_binary_and_xml() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Terrain", "Terrain", Some(workspace));
    let mut bar = rbx_lua::Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    bar.run(
        "workspace.Terrain:FillBlock(CFrame.new(0, 8, 0), Vector3.new(16, 16, 16), Enum.Material.Grass)",
    )
    .unwrap();
    let dom = bar.into_dom();
    let written = grids(&dom);
    let grid = rbx_terrain::smooth_grid::decode(&written[0]).unwrap();
    assert_eq!(grid.get([0, 1, 0]).material, rbx_terrain::Material::Grass);
    assert_eq!(written[1], rbx_terrain::physics_grid::encode(&grid).into());
    let binary = rbx_binary::deserialize(&rbx_binary::serialize(&dom).unwrap()).unwrap();
    assert_eq!(grids(&binary), written);
    let xml = rbx_xml::deserialize(&rbx_xml::serialize(&dom).unwrap()).unwrap();
    assert_eq!(grids(&xml), written);
}
