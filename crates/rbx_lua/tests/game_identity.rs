//! `game` is one object however a script gets to it, and the top of what is in
//! the place and nothing else.

use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

const PLACE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/tests/TestPlace.rbxl"
));

#[test]
fn game_is_one_object_above_the_place_and_nothing_else() {
    let dom = rbx_binary::deserialize(PLACE).expect("fixture must deserialize");
    let mut runtime =
        Runtime::new(dom, ReflectionDatabase::embedded()).expect("runtime must start");
    let wrong = runtime
        .run(
            r#"
        local function check(name, want, got)
            if got ~= want then print(name, "gave", got) end
        end
        local loose = Instance.new("Model") loose.Name = "Loose"
        local inner = Instance.new("Part", loose)
        local part = Instance.new("Part", workspace)
        local gone = Instance.new("Part", workspace) gone:Destroy()
        local taken = Instance.new("Model", workspace)
        local held = Instance.new("Part", taken)
        check("held desc game", true, held:IsDescendantOf(game))
        taken.Parent = nil
        check("taken out desc game", false, held:IsDescendantOf(game))
        check("parent==game", true, workspace.Parent == game)
        check("game==parent", true, game == workspace.Parent)
        check("rawequal", true, rawequal(workspace.Parent, game))
        check("key", 1, ({[game]=1})[workspace.Parent])
        check("table.find", 1, table.find({game}, workspace.Parent))
        check("other service", true, game:GetService("ReplicatedStorage").Parent == game)
        check("new service", true, game:GetService("TweenService").Parent == game)
        check("part grandparent", true, part.Parent.Parent == game)
        check("game~=workspace", false, game == workspace)
        check("workspace~=game", false, workspace == game)
        check("ws desc game", true, workspace:IsDescendantOf(game))
        check("part desc game", true, part:IsDescendantOf(game))
        check("loose desc game", false, loose:IsDescendantOf(game))
        check("inner desc game", false, inner:IsDescendantOf(game))
        check("gone desc game", false, gone:IsDescendantOf(game))
        check("game anc inner", false, game:IsAncestorOf(inner))
        check("game anc ws", true, game:IsAncestorOf(workspace))
        check("anc of class", true, part:FindFirstAncestorOfClass("DataModel") == game)
        check("anc isa", true, part:FindFirstAncestorWhichIsA("DataModel") == game)
        check("anc isa ServiceProvider", true, part:FindFirstAncestorWhichIsA("ServiceProvider") == game)
        check("anc name", true, part:FindFirstAncestor(game.Name) == game)
        check("inner anc", nil, inner:FindFirstAncestorOfClass("DataModel"))
        check("children has loose", nil, table.find(game:GetChildren(), loose))
        check("desc has inner", nil, table.find(game:GetDescendants(), inner))
        check("find loose", nil, game:FindFirstChild("Loose"))
        check("find loose rec", nil, game:FindFirstChild("Loose", true))
        check("wait ws", true, game:WaitForChild("Workspace") == workspace)
        check("game.Loose", false, (pcall(function() return game.Loose end)))
        check("typeof", "Instance", typeof(workspace.Parent))
        "#,
        )
        .expect("script must run")
        .text();
    assert_eq!(wrong, "");
}
