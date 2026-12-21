//! A ContentId and its `Content` twin are one property in Roblox, and
//! Studio refuses a file where the two disagree: every script write keeps
//! both halves an instance holds the same.

use rbx_dom::{Content, Instance, Ref, Variant, WeakDom};
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

const WORKSPACE: Ref = Ref::new(1);
const PART: Ref = Ref::new(2);

fn uri(text: &str) -> Variant {
    Variant::Content(Content::Uri(text.to_owned()))
}

/// A MeshPart the way a Roblox-written asset holds one: both halves of its
/// texture, plus a Content-only mesh.
fn runtime() -> Runtime {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(WORKSPACE, "Workspace", "Workspace"));
    let mut part = Instance::new(PART, "MeshPart", "Trunk");
    let props = part.properties_mut();
    props.insert("MeshContent".into(), uri("rbxassetid://1"));
    props.insert("TextureContent".into(), uri("rbxassetid://2"));
    props.insert("TextureID".into(), Variant::String("rbxassetid://2".into()));
    dom.insert(part);
    dom.set_parent(PART, Some(WORKSPACE));
    Runtime::new(dom, ReflectionDatabase::embedded()).expect("runtime must start")
}

fn texture(runtime: &Runtime, referent: Ref) -> (Option<Variant>, Option<Variant>) {
    let dom = runtime.dom();
    let props = dom.get(referent).unwrap().properties();
    (
        props.get("TextureID").cloned(),
        props.get("TextureContent").cloned(),
    )
}

#[test]
fn script_writes_keep_both_halves_equal() {
    for script in [
        r#"workspace.Trunk.TextureID = "rbxassetid://9""#,
        r#"workspace.Trunk.TextureContent = Content.fromUri("rbxassetid://9")"#,
        r#"local c = workspace.Trunk:Clone() c.Parent = workspace workspace.Trunk:Destroy() c.TextureID = "rbxassetid://9""#,
    ] {
        let mut runtime = runtime();
        runtime.run(script).expect("script must run");
        let dom = runtime.dom();
        let part = dom
            .get(WORKSPACE)
            .unwrap()
            .children()
            .iter()
            .copied()
            .find(|&r| dom.get(r).is_some_and(|i| i.name() == "Trunk"))
            .unwrap();
        drop(dom);
        assert_eq!(
            texture(&runtime, part),
            (
                Some(Variant::String("rbxassetid://9".into())),
                Some(uri("rbxassetid://9"))
            ),
            "{script}"
        );
    }
}
