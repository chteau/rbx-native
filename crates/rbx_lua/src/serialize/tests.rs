//! Every expected byte and message here was read off Studio 0.750's Command
//! Bar (`SerializeValue` then a hex dump, or a hand-made buffer through
//! `DeserializeValue`).

use rbx_dom::WeakDom;
use rbx_reflection::ReflectionDatabase;

use crate::Runtime;

const PRELUDE: &str = r#"
local S = game:GetService("SerializationService")
local function hex(b) local t = {} for i = 0, buffer.len(b) - 1 do t[#t + 1] = string.format("%02x", buffer.readu8(b, i)) end return table.concat(t) end
local function H(s) local b = buffer.create(#s // 2) for i = 1, #s, 2 do buffer.writeu8(b, (i - 1) // 2, tonumber(s:sub(i, i + 1), 16)) end return b end
local function ser(v) local ok, b = pcall(function() return S:SerializeValue(v) end) return ok and hex(b) or b end
local function des(h) local ok, v = pcall(S.DeserializeValue, S, H(h)) return ok and typeof(v) .. ":" .. tostring(v) or v end
"#;

fn run(body: &str) -> Vec<String> {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    match runtime.run(&format!("{PRELUDE}\n{body}")) {
        Ok(output) => output.lines().to_vec(),
        Err(error) => panic!("{error} after {:?}", error.output.lines()),
    }
}

fn serialized(cases: &[(&str, &str)]) {
    let body: String = cases
        .iter()
        .map(|(expr, _)| format!("print(ser({expr}))\n"))
        .collect();
    let got = run(&body);
    for ((expr, want), got) in cases.iter().zip(&got) {
        assert_eq!(got, want, "SerializeValue({expr})");
    }
}

fn deserialized(cases: &[(&str, &str)]) {
    let body: String = cases
        .iter()
        .map(|(hex, _)| format!("print(des({hex:?}))\n"))
        .collect();
    let got = run(&body);
    for ((hex, want), got) in cases.iter().zip(&got) {
        assert_eq!(got, want, "DeserializeValue({hex})");
    }
}

#[test]
fn scalars_and_strings_match_studio() {
    serialized(&[
        ("true", "0301"),
        ("false", "0300"),
        ("0", "060000000000000000"),
        ("-1", "06000000000000f0bf"),
        ("math.pi", "06182d4454fb210940"),
        // Studio on x86 printed this for `0/0`; the sign of a fresh NaN is
        // the CPU's (ARM gives it positive), so build the same bits by hand.
        (
            "buffer.readf64(buffer.fromstring('\\0\\0\\0\\0\\0\\0\\248\\255'), 0)",
            "06000000000000f8ff",
        ),
        ("-0", "060000000000000080"),
        ("math.huge", "06000000000000f07f"),
        ("''", "0200000000"),
        ("'abc'", "0203000000616263"),
        ("'a\"b\\\\c\\n\\t\\0x'", "02090000006122625c630a090078"),
        ("'\\255\\254'", "0202000000fffe"),
        ("buffer.fromstring('hi')", "28020000006869"),
        ("buffer.create(0)", "2800000000"),
    ]);
}

#[test]
fn tables_match_studio() {
    serialized(&[
        ("{}", "0700000000"),
        ("{1, 2, 3}", "070300000006000000000000f03f060000000000000040060000000000000840"),
        ("{1, nil, 3}", "070300000006000000000000f03f01060000000000000840"),
        ("{1, 2, x = 3}", "070200000006000000000000f03f060000000000000040"),
        ("{a = 1, b = 'x'}", "0802000000010000006106000000000000f03f0100000062020100000078"),
        // Sorted by bytes, capitals first.
        ("{b = 1, a = 2, c = 3, aa = 4, B = 5}", "080500000001000000420600000000000014400100000061060000000000000040020000006161060000000000001040010000006206000000000000f03f0100000063060000000000000840"),
        ("{[1.5] = 1}", "0801000000010000003106000000000000f03f"),
        ("{[-1] = 1}", "0801000000020000002d3106000000000000f03f"),
        ("{[1e20] = 1}", "0801000000140000002d3932323333373230333638353437373538303806000000000000f03f"),
        ("{[10] = 1}", "080100000002000000313006000000000000f03f"),
        ("{[1.5] = 1, [1.2] = 2}", "0801000000010000003106000000000000f03f"),
        ("{['1'] = 1, [1.5] = 2}", "08010000000100000031060000000000000040"),
        ("{a = coroutine.create(print)}", "0801000000010000006101"),
        ("{Enum.Material}", "070100000001"),
        ("setmetatable({a = 1}, {__index = function() return 1 end})", "0801000000010000006106000000000000f03f"),
        ("coroutine.create(print)", "01"),
        ("newproxy()", "01"),
        ("Enum", "01"),
        ("Enum.Material", "01"),
    ]);
}

#[test]
fn datatypes_match_studio() {
    serialized(&[
        ("Vector3.new(1, 2.5, -3)", "110000803f00002040000040c0"),
        ("vector.create(1, 2, 3)", "110000803f0000004000004040"),
        ("Vector2.new(1, 2)", "100000803f00000040"),
        ("CFrame.new(1, 2, 3)", "140000803f000000400000404002"),
        ("CFrame.new(1, 2, 3) * CFrame.Angles(0, math.pi / 2, 0)", "140000803f0000004000004040002ebd3bb3000000000000803f000000000000803f00000000000080bf000000002ebd3bb3"),
        ("CFrame.fromMatrix(Vector3.zero, Vector3.new(0, 1, 0), Vector3.new(1, 0, 0))", "1400000000000000000000000007"),
        ("Color3.new(1, 0.5, 0)", "0f0000803f0000003f00000000"),
        ("UDim.new(0.5, 10)", "090000003f0a000000"),
        ("UDim2.new(1, 2, 3, 4)", "0a0000803f020000000000404004000000"),
        ("UDim.new(0, 2^40)", "090000000000000080"),
        ("UDim2.new(-1, -2, 0.5, 2147483647)", "0a000080bffeffffff0000003fffffff7f"),
        ("BrickColor.new('Bright red')", "0e15000000"),
        ("Rect.new(1, 2, 3, 4)", "1c0000803f000000400000404000008040"),
        ("NumberRange.new(1, 2)", "1b0000803f00000040"),
        ("NumberSequence.new({NumberSequenceKeypoint.new(0, 1), NumberSequenceKeypoint.new(1, 0, 0.5)})", "170200000000000000000000000000803f0000003f0000803f00000000"),
        ("NumberSequenceKeypoint.new(0.5, 1, 0.25)", "180000803e0000003f0000803f"),
        ("ColorSequence.new(Color3.new(1, 0, 0), Color3.new(0, 0, 1))", "190200000000000000000000000000803f0000000000000000000000000000803f00000000000000000000803f"),
        ("ColorSequenceKeypoint.new(0.5, Color3.new(1, 0, 0))", "1a000000000000003f0000803f0000000000000000"),
        ("Enum.Material.Plastic", "15080000004d6174657269616c00010000"),
        ("Enum.KeyCode.A", "15070000004b6579436f646561000000"),
        ("Font.new('rbxasset://fonts/families/Arial.json', Enum.FontWeight.Bold)", "21bc02002400000072627861737365743a2f2f666f6e74732f66616d696c6965732f417269616c2e6a736f6e00000000"),
        ("Font.fromEnum(Enum.Font.SourceSansItalic)", "219001012c00000072627861737365743a2f2f666f6e74732f66616d696c6965732f536f7572636553616e7350726f2e6a736f6e2500000072627861737365743a2f2f666f6e74732f536f7572636553616e7350726f2d49742e747466"),
        ("PhysicalProperties.new(1, 2, 3, 4, 5)", "1d010000803f000000400000803f000080400000a0400000803f"),
        ("Ray.new(Vector3.new(1, 2, 3), Vector3.new(0, 1, 0))", "0b0000803f0000004000004040000000000000803f00000000"),
        ("Region3.new(Vector3.new(0, 0, 0), Vector3.new(2, 2, 2))", "1f000000000000000000000000000000400000004000000040"),
        ("Region3int16.new(Vector3int16.new(0, 0, 0), Vector3int16.new(1, 1, 1))", "20000000000000010001000100"),
        ("Vector3int16.new(1, 2, 3)", "13010002000300"),
        ("Vector2int16.new(1, 2)", "1201000200"),
        ("Faces.new(Enum.NormalId.Top)", "0c02000000"),
        ("Axes.new(Enum.Axis.X)", "0d01000000"),
        ("TweenInfo.new(1)", "240000803f0000000000000000030000000100000000"),
        ("TweenInfo.new(2, Enum.EasingStyle.Bounce, Enum.EasingDirection.InOut, 5, true, 0.25)", "24000000400000803e05000000060000000200000001"),
        ("Path2DControlPoint.new(UDim2.new(1, 2, 3, 4))", "230000803f0200000000004040040000000000000000000000000000000000000000000000000000000000000000000000"),
    ]);
}

#[test]
fn refusals_match_studio() {
    let cannot =
        "SerializationService:SerializeValue: value contains a type that cannot be serialized";
    serialized(&[
        ("print", cannot),
        ("workspace", cannot),
        ("{print}", cannot),
        ("DateTime.fromUnixTimestamp(1000)", cannot),
        ("RaycastParams.new()", cannot),
        ("workspace.ChildAdded", cannot),
        (
            "(function() local t = {} t.t = t return t end)()",
            "tables cannot be cyclic",
        ),
        ("{[true] = 1}", "Invalid table key type used"),
        (
            "{a = {[true] = 1}, b = print}",
            "Invalid table key type used",
        ),
        ("{a = print, b = {[true] = 1}}", cannot),
    ]);
    let got = run(r#"
        for _, n in {100, 101} do local t = {} local c = t for i = 1, n - 1 do c[1] = {} c = c[1] end local s = ser(t) print(s:match("^%x+$") and s:sub(1, 30) or s) end
        for _, n in {149, 150} do local t = {} local c = t for i = 1, n - 1 do c.x = {} c = c.x end local s = ser(t) print(s:match("^%x+$") and s:sub(1, 30) or s) end
        local axes = S:DeserializeValue(H("0dff000000")) print(axes.X, axes.Y, axes.Z)
        print(#ser(string.rep("x", 4194304)), ser(string.rep("x", 4194305)))
        print(#ser(table.create(250000, true)), ser(table.create(250001, true)))
        print(ser({table.create(125000, true), table.create(124999, true)}))
        print(select(1, pcall(S.SerializeValue, S)), pcall(S.SerializeValue, S, 1, Enum.SerializationFormat.Json))
        print(select(2, pcall(S.SerializeValue, S)))
        print(pcall(function() return S.SerializeValue(1) end))
        print(pcall(S.SerializeValue, S, 1, Enum.Material.Plastic))
    "#);
    assert_eq!(
        got,
        [
            "070100000007010000000701000000",
            "SerializationService:SerializeValue: value has tables nested deeper than the maximum of 100",
            "SerializationService:SerializeValue: value has tables nested deeper than the maximum of 100",
            "Max lua stack size reached",
            "true true true",
            "8388618 SerializationService:SerializeValue: value has more than the maximum of 4194304 bytes of strings, buffers and keys",
            "1000010 SerializationService:SerializeValue: value has more than the maximum of 250000 table entries",
            "SerializationService:SerializeValue: value has more than the maximum of 250000 table entries",
            "false false SerializationService:SerializeValue: SerializationFormat.Json is not yet implemented",
            "Argument 1 missing or nil",
            "false Expected ':' not '.' calling member function SerializeValue",
            "false Unable to cast Material to SerializationFormat",
        ]
    );
}

#[test]
fn reading_matches_studio() {
    deserialized(&[
        ("01", "nil:nil"),
        ("0500000040", "number:2"),
        ("04ffffffff", "number:-1"),
        ("26ffffffffffffffff", "number:-1"),
        ("1e010203", "nil:nil"),
        ("2703000000616263", "nil:nil"),
        ("0e99990000", "BrickColor:Medium stone grey"),
        ("15080000004d6174657269616c99999999", "nil:nil"),
        ("150800000046616b65456e756d00000000", "nil:nil"),
        ("1400000000000000000000000003", "CFrame:0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 1, 0"),
        ("1b000000400000803f", "NumberRange:2 1 "),
        ("1c0000803f000000000000000000000000", "Rect:0, 0, 1, 0"),
        ("170100000000000000000000000000803f", "NumberSequence:0 0 0 1 0 0 "),
        ("1900000000", "ColorSequence:0 1 1 1 0 1 1 1 1 0 "),
                ("2a0000803f0000003f05000000060000000200000001", "TweenInfo:Time:1 DelayTime:0.5 RepeatCount:5 Reverses:True EasingDirection:InOut EasingStyle:Bounce"),
        ("24000000000000000000000000ffffffffffffffff02", "TweenInfo:Time:0 DelayTime:0 RepeatCount:0 Reverses:True EasingDirection:Out EasingStyle:Quad"),
        ("", "Unexpected end of file while reading bytes"),
        ("00", "Unknown serialization type"),
        ("29", "Unknown serialization type"),
        ("0201000000", "VariantSerializer length exceeds remaining data"),
        ("020100000061ff", "SerializationService:DeserializeValue: buffer has data after the serialized value"),
        ("0302", "VariantSerializer bool is not 0 or 1"),
        ("16", "VariantSerializer Instance values cannot be deserialized"),
        ("25", "InstanceRef deserialization requires an ExpandedSerializer"),
        ("07ffffffff", "VariantSerializer length exceeds remaining data"),
        ("14000000000000000000000000ff", "VariantSerializer CFrame orientation is invalid"),
        ("1400000000000000000000000001", "VariantSerializer CFrame orientation is invalid"),
        ("21bc02ff0000000000000000", "VariantSerializer Font has an invalid weight or style"),
        ("21bc020a0000000000000000", "VariantSerializer Font has an invalid weight or style"),
    ]);
    let got = run(r#"
        local t = S:DeserializeValue(H("0801000000040000003132333406000000000000f03f"))
        print(t["1234"], t[1234])
        local pp = S:DeserializeValue(H("1d01000000470000004700000047000000470000004700000047"))
        print(pp.Density, pp.Friction, pp.Elasticity, pp.FrictionWeight, pp.ElasticityWeight)
        for _, n in {100, 101} do local b = buffer.create(5 * n) for i = 0, n - 1 do buffer.writeu8(b, i * 5, 7) buffer.writeu32(b, i * 5 + 1, i < n - 1 and 1 or 0) end print(pcall(S.DeserializeValue, S, b)) end
        local b = buffer.create(5 + 250001) buffer.writeu8(b, 0, 7) buffer.writeu32(b, 1, 250001) buffer.fill(b, 5, 1)
        print(pcall(S.DeserializeValue, S, b))
        print(select(2, pcall(S.DeserializeValue, S, "x")), pcall(S.DeserializeValue, S, H("0300"), Enum.SerializationFormat.Luau))
    "#);
    assert_eq!(got[0], "1 nil");
    assert_eq!(got[1], "100 2 1 100 100");
    assert!(got[2].starts_with("true table: "), "{}", got[2]);
    assert_eq!(
        got[3],
        "false VariantSerializer nesting exceeds the maximum depth"
    );
    assert_eq!(
        got[4],
        "false VariantSerializer element count exceeds the maximum"
    );
    assert_eq!(
        got[5],
        "Unable to cast string to buffer false SerializationService:DeserializeValue: SerializationFormat.Luau is not yet implemented"
    );
}

#[test]
fn values_round_trip() {
    let got = run(r#"
        local v = {1, "two", {x = Vector3.new(1, 2, 3), f = Font.fromEnum(Enum.Font.Code)}, Enum.Material.Wood, CFrame.Angles(0, 1, 0)}
        local back = S:DeserializeValue(S:SerializeValue(v))
        print(back[1], back[2], back[3].x, back[3].f == v[3].f, back[4] == Enum.Material.Wood, back[5] == v[5])
        print(hex(S:SerializeValue(back)) == hex(S:SerializeValue(v)))
    "#);
    assert_eq!(got, ["1 two 1, 2, 3 true true true", "true"]);
}

#[test]
fn font_from_enum_matches_studio() {
    let got = run(r#"
        for _, name in {"Legacy", "Arial", "Code", "Garamond", "SciFi", "GothamBlack", "BuilderSansExtraBold"} do
            local f = Font.fromEnum(Enum.Font[name])
            print(f.Family, f.Weight.Name, f.Style.Name, f == Font.new(f.Family, f.Weight, f.Style))
        end
        print(pcall(Font.fromEnum, Enum.Font.Unknown))
    "#);
    assert_eq!(
        got,
        [
            "rbxasset://fonts/families/LegacyArial.json Regular Normal true",
            "rbxasset://fonts/families/Arial.json Regular Normal true",
            "rbxasset://fonts/families/Inconsolata.json Regular Normal true",
            "rbxasset://fonts/families/Guru.json Regular Normal true",
            "rbxasset://fonts/families/Zekton.json Regular Normal true",
            "rbxasset://fonts/families/GothamSSm.json Heavy Normal true",
            "rbxasset://fonts/families/BuilderSans.json ExtraBold Normal true",
            "false Enum.Font.Unknown can't be passed to Font.fromEnum",
        ]
    );
}

#[test]
fn plugins_and_local_run_serialize_too() {
    let source = "local S = game:GetService('SerializationService') \
        return buffer.tostring(S:SerializeValue({a = Vector3.new(1, 2.5, -3)})) \
            == buffer.tostring(S:SerializeValue(S:DeserializeValue(S:SerializeValue({a = Vector3.new(1, 2.5, -3)}))))";
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let (lua, _env, _dom) = crate::plugin::testing::test_vm(dom, true);
    assert!(lua.load(source).eval::<bool>().unwrap());

    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let sss = dom.new_instance("ServerScriptService", "ServerScriptService", None);
    let script = dom.new_instance("Script", "S", Some(sss));
    let body = format!("print((function() {source} end)())");
    dom.set_property(script, "Source", rbx_dom::Variant::String(body))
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
    assert_eq!(vm.take_output().lines(), ["true"]);
}
