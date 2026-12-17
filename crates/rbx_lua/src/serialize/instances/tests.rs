//! Every expected message and outcome here was read off Studio 0.751, from
//! a local plugin, the Command Bar and a Play session's scripts. The
//! `assets/tests/serialize` buffers are Studio's own output.

use rbx_dom::WeakDom;
use rbx_reflection::ReflectionDatabase;

use crate::Runtime;

const STUDIO_FOLDER: &[u8] =
    include_bytes!("../../../../../assets/tests/serialize/StudioFolder.rbxm");
const STUDIO_ATTRIBUTES: &[u8] =
    include_bytes!("../../../../../assets/tests/serialize/StudioAttributes.rbxm");
const STUDIO_REFS: &[u8] = include_bytes!("../../../../../assets/tests/serialize/StudioRefs.rbxm");

const PRELUDE: &str = r#"
local S = game:GetService("SerializationService")
local function H(s) local b = buffer.create(#s // 2) for i = 1, #s, 2 do buffer.writeu8(b, (i - 1) // 2, tonumber(s:sub(i, i + 1), 16)) end return b end
local function try(f, ...) local ok, e = pcall(f, ...) return ok and typeof(e) or e end
local function ser(...) return S:SerializeInstancesAsync(...) end
local function des(...) return S:DeserializeInstancesAsync(...) end
"#;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn run(body: &str) -> Vec<String> {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Lighting", "Lighting", None);
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    match runtime.run(&format!("{PRELUDE}\n{body}")) {
        Ok(output) => output.lines().to_vec(),
        Err(error) => panic!("{error} after {:?}", error.output.lines()),
    }
}

#[test]
fn bad_arguments_fail_as_in_studio() {
    let got = run(r#"
        local p = Instance.new("Part")
        print(try(ser, {}))
        print(try(ser, nil))
        print(try(function() return S:SerializeInstancesAsync() end))
        print(try(ser, "x"))
        print(try(ser, p))
        print(try(ser, {1}))
        print(try(ser, {p, 5}))
        print(try(ser, {a = p}))
        print(try(function() return S.SerializeInstancesAsync({p}) end))
        print(try(ser, {workspace}))
        print(try(ser, {workspace, game:GetService("Lighting")}))
        print(try(des, nil))
        print(try(des, "<roblox!"))
        print(try(des, 5))
        print(try(des, {}))
        print(try(function() return S.DeserializeInstancesAsync(buffer.create(0)) end))
    "#);
    assert_eq!(
        got,
        [
            "No instances provided for serialization",
            "Argument 1 missing or nil",
            "Argument 1 missing or nil",
            "Unable to cast value to Objects",
            "Unable to cast value to Objects",
            "Unable to cast value to Object",
            "Unable to cast value to Object",
            "Unable to cast value to Objects",
            "Expected ':' not '.' calling member function SerializeInstancesAsync",
            "Provided instances can't be serialized",
            "Provided instances can't be serialized",
            "Argument 1 missing or nil",
            "Unable to cast string to buffer",
            "Unable to cast double to buffer",
            "Unable to cast Array to buffer",
            "Expected ':' not '.' calling member function DeserializeInstancesAsync",
        ]
    );
}

#[test]
fn bad_buffers_fail_as_in_studio() {
    let folder = hex(STUDIO_FOLDER);
    let got = run(&format!(
        r#"
        local s = buffer.tostring(H("{folder}"))
        print(try(des, buffer.create(0)))
        print(try(des, buffer.fromstring("hello world")))
        print(try(des, buffer.fromstring("<roblox!")))
        print(try(des, buffer.fromstring(s:sub(1, #s - 10))))
        print(try(des, buffer.fromstring(s:sub(1, #s // 2))))
        print(des(buffer.fromstring(s .. "xyz"))[1].Name)
        print(des(buffer.fromstring('<roblox version="4"><Item class="Folder"><Properties><string name="Name">X</string></Properties></Item></roblox>'))[1].Name)
    "#
    ));
    assert_eq!(
        got,
        [
            "Serializer::checkHeaderForXML can't read header",
            "Invalid XML",
            "readData error: OK 0 bad 0 fail 1 gcount 8 readsize 32 offset -1 flength -1 << header << file header",
            "readData error: OK 0 bad 0 fail 1 gcount 15 readsize 16 offset -1 flength -1 << header << chunk#13 data",
            "readData error: OK 0 bad 0 fail 1 gcount 12 readsize 16 offset -1 flength -1 << header << chunk#6 data",
            "F",
            "X",
        ]
    );
}

#[test]
fn serialize_yields_and_deserialize_does_not() {
    let got = run(r#"
        local f = Instance.new("Folder")
        local done, done2 = false, false
        task.spawn(function() ser({f}) done = true end)
        local b = ser({f})
        task.spawn(function() des(b) done2 = true end)
        print(done, done2, typeof(b))
    "#);
    assert_eq!(got, ["true true buffer"]);
    let got = run(r#"
        local done = false
        task.spawn(function() ser({Instance.new("Folder")}) done = true end)
        print(done)
    "#);
    assert_eq!(got, ["false"]);
}

#[test]
fn what_is_written_matches_studio() {
    let got = run(r#"
        local f = Instance.new("Folder") f.Name = "F"
        local m = Instance.new("Model") m.Name = "M"
        local a = Instance.new("Part", m) a.Name = "A"
        local hidden = Instance.new("Part", m) hidden.Name = "Hidden" hidden.Archivable = false
        local function names(list)
            local t = {}
            for _, i in list do t[#t + 1] = i.Name .. "/" .. #i:GetChildren() .. "/" .. tostring(i.Parent) end
            return #list .. " " .. table.concat(t, ",")
        end
        print(names(des(ser({f, f}))))
        print(names(des(ser({m, a}))))
        print(names(des(ser({a, m}))))
        print(names(des(ser({f, workspace}))))
        print(names(des(ser({hidden}))))
        print(names(des(ser({[1] = f, [3] = m}))))
        local gone = Instance.new("Folder") gone.Name = "Gone" gone:Destroy()
        print(names(des(ser({gone}))))
        print(des(ser({f}))[1] == f)
    "#);
    assert_eq!(
        got,
        [
            "1 F/0/nil",
            "1 M/1/nil",
            "1 M/1/nil",
            "1 F/0/nil",
            "0 ",
            "1 F/0/nil",
            "1 Gone/0/nil",
            "false",
        ]
    );
}

#[test]
fn what_is_read_back_matches_studio() {
    let one = |class: &str| {
        let mut dom = WeakDom::new();
        dom.new_instance(class, "X", None);
        hex(&rbx_binary::serialize(&dom).unwrap())
    };
    let mut dom = WeakDom::new();
    let outer = dom.new_instance("Folder", "Outer", None);
    dom.new_instance("Lighting", "L", Some(outer));
    let with_service = hex(&rbx_binary::serialize(&dom).unwrap());
    let got = run(&format!(
        r#"
        for _, h in {{"{}", "{}", "{}", "{}", "{}"}} do
            local list = des(H(h))
            print(#list, list[1] and list[1].ClassName)
        end
        print(#des(H("{with_service}"))[1]:GetChildren())
        print(try(des, H("{}")))
    "#,
        one("Workspace"),
        one("NotARealClass"),
        one("Terrain"),
        one("Camera"),
        one("Folder"),
        one("Player"),
    ));
    assert_eq!(
        got,
        [
            "0 nil",
            "0 nil",
            "1 Terrain",
            "1 Camera",
            "1 Folder",
            "1",
            "The current thread cannot create 'Player' (lacking capability WritePlayer)",
        ]
    );
}

/// Studio's buffer of a model `M` (parts `A` and `B`, `PrimaryPart` `A`, a
/// non-archivable `Hidden`, `ToOutside` and `ToHidden` object values and a
/// weld from `A` to a part outside), `W` pointing at `B` and `WSelf` at
/// itself; then the same through our own writer.
#[test]
fn studio_references_load_and_survive_our_round_trip() {
    let script = |list: &str| {
        format!(
            r#"
            local list = {list}
            local M, W, WS = list[1], list[2], list[3]
            local kids = {{}}
            for _, c in M:GetChildren() do kids[#kids + 1] = c.Name end
            print(#list, table.concat(kids, ","))
            print(M.PrimaryPart == M.A, M.ToOutside.Value, M.ToHidden.Value, W.Value == M.B, WS.Value == WS)
            print(M.WeldConstraint.Part0 == M.A, M.WeldConstraint.Part1)
            "#
        )
    };
    let studio = format!("des(H(\"{}\"))", hex(STUDIO_REFS));
    let want = [
        "3 A,B,ToOutside,ToHidden,WeldConstraint",
        "true nil nil true true",
        "true nil",
    ];
    assert_eq!(run(&script(&studio)), want);
    assert_eq!(run(&script(&format!("des(ser({studio}))"))), want);
}

#[test]
fn studio_attributes_and_tags_load_and_survive_our_round_trip() {
    let script = |list: &str| {
        format!(
            r#"
            local a = {list}[1]
            print(a.Name, a:GetAttribute("Num"), a:GetAttribute("Str"), a:GetAttribute("V3"))
            print(table.concat(a:GetTags(), ","), a.Child.Value)
            "#
        )
    };
    let studio = format!("des(H(\"{}\"))", hex(STUDIO_ATTRIBUTES));
    let want = ["Attr 3.5 hi 1, 2, 3", "TagA,TagB hello"];
    assert_eq!(run(&script(&studio)), want);
    assert_eq!(run(&script(&format!("des(ser({studio}))"))), want);
    let got = run(r#"
        local s = Instance.new("Script") s.Source = "print('hi')"
        print(des(ser({s}))[1].Source)
    "#);
    assert_eq!(got, ["print('hi')"]);
}

#[test]
fn plugins_deserialize_and_game_scripts_cannot_call_either() {
    let source = format!(
        "local S = game:GetService('SerializationService') \
         return S:DeserializeInstancesAsync(buffer.fromstring('{}'))[1].Name",
        STUDIO_FOLDER
            .iter()
            .map(|b| format!("\\x{b:02x}"))
            .collect::<String>()
    );
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let (lua, _env, _dom) = crate::plugin::testing::test_vm(dom, true);
    assert_eq!(lua.load(&source).eval::<String>().unwrap(), "F");

    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let sss = dom.new_instance("ServerScriptService", "ServerScriptService", None);
    let script = dom.new_instance("Script", "S", Some(sss));
    let body = r#"
        local S = game:GetService("SerializationService")
        print(typeof(S.SerializeInstancesAsync))
        print(select(2, pcall(function() return S:SerializeInstancesAsync({Instance.new("Folder")}) end)))
        print(select(2, pcall(function() return S:DeserializeInstancesAsync(buffer.create(0)) end)))
    "#;
    dom.set_property(script, "Source", rbx_dom::Variant::String(body.into()))
        .unwrap();
    struct NoPhysics;
    impl crate::server::Physics for NoPhysics {
        fn mass(&self, _: rbx_dom::Ref) -> Option<f64> {
            None
        }
        fn assembly_mass(&self, _: rbx_dom::Ref) -> Option<f64> {
            None
        }
        fn apply_impulse(&self, _: rbx_dom::Ref, _: [f64; 3], _: bool) {}
    }
    let dom = std::rc::Rc::new(std::cell::RefCell::new(dom));
    let db = ReflectionDatabase::shared().clone();
    let mut vm = crate::server::ServerVm::new(dom, db, std::rc::Rc::new(NoPhysics)).unwrap();
    vm.start_script(script).unwrap();
    vm.resume();
    assert_eq!(
        vm.take_output().lines(),
        [
            "function",
            "The current thread cannot call 'SerializeInstancesAsync' (lacking capability PluginOrOpenCloud)",
            "The current thread cannot call 'DeserializeInstancesAsync' (lacking capability PluginOrOpenCloud)",
        ]
    );
}
