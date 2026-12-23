//! Vector3 as Luau's native vector, against what Studio printed for the
//! same code (behaviour study probes, Studio 0.751).

use mlua::Value;
use rbx_dom::{Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::Runtime;

fn run(source: &str) -> Vec<String> {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    match runtime.run(source) {
        Ok(output) => output.lines().to_vec(),
        Err(error) => panic!("{error} after {:?}", error.output.lines()),
    }
}

const R: &str = "local function R(v) \
    if typeof(v) == 'number' then return string.format('%.4f', v) end \
    return string.format('%.4f,%.4f,%.4f', v.X, v.Y, v.Z) end \
    local v = Vector3.new(1, 2, 3) ";

#[test]
fn equal_vectors_are_one_table_key() {
    assert_eq!(
        run(
            "local t = {} t[Vector3.new(1, 2, 3)] = 1 t[Vector3.new(1, 2, 3)] = 2 \
             local n = 0 for _ in t do n += 1 end print(n, t[vector.create(1, 2, 3)])"
        ),
        ["1 2"]
    );
}

#[test]
fn the_vector_library_makes_vector3s() {
    assert_eq!(
        run(
            "print(typeof(vector.create(1, 2, 3)), tostring(vector.create(1, 2, 3)), \
             vector.create(1, 2, 3) == Vector3.new(1, 2, 3)) \
             print(typeof(Vector3.zero), type(Vector3.new()), typeof(Vector3.xAxis * 2)) \
             print(rawequal(Vector3.one, Vector3.new(1, 1, 1)), Vector3.new(1, 2, 3) == 1)"
        ),
        [
            "Vector3 1, 2, 3 true",
            "Vector3 vector Vector3",
            "true false"
        ]
    );
}

#[test]
fn members_match_studio() {
    let source = format!(
        "{R} print(R(v:Cross(Vector3.new(4, 5, 6))), R(v:Dot(Vector3.new(4, 5, 6))), \
         R(v:Angle(Vector3.new(-1, 0, 2)))) \
         print(R(Vector3.xAxis:Angle(Vector3.yAxis, Vector3.zAxis)), \
         R(Vector3.xAxis:Angle(Vector3.yAxis, -Vector3.zAxis))) \
         print(R(v:Max(Vector3.new(3, 0, 5), Vector3.new(0, 9, 0))), R(v:Min(Vector3.new(0, 5, 5)))) \
         print(R(Vector3.new(-1, 0, 2):Abs()), R(Vector3.new(-1, 0, 2):Sign()), \
         R(Vector3.new(-1.5, 0.5, 2.5):Floor()), R(Vector3.new(-1.5, 0.5, 2.5):Ceil())) \
         print(R(v:Lerp(Vector3.new(4, 5, 6), 1.5))) \
         print(v:FuzzyEq(v + Vector3.new(1e-6, 0, 0)), v:FuzzyEq(v + Vector3.new(1e-3, 0, 0))) \
         print(v == Vector3.new(1, 2, 3), Vector3.new(0.1, 0, 0) == Vector3.new(0.1 + 1e-9, 0, 0)) \
         print(tostring(Vector3.new(1e39, -1e39, 0)), tostring(Vector3.new(math.huge, 0 / 0, 0).Magnitude)) \
         print(tostring(v / 0), Vector3.new(1), 2 * v, R(v.Magnitude), v.Unit, Vector3.zero.Unit) \
         print(v.X, v.x, v.Y, v.y, v.Z, v.z, v:lerp(Vector3.zero, 0.5), v:dot(v)) \
         local k = 'Z' print(v[k], v['y'], Vector3.xAxis.X, Vector3.zAxis.Magnitude)"
    );
    assert_eq!(
        run(&source),
        [
            "-3.0000,6.0000,-3.0000 32.0000 0.9303",
            "1.5708 -1.5708",
            "3.0000,9.0000,5.0000 0.0000,2.0000,3.0000",
            "1.0000,0.0000,2.0000 -1.0000,0.0000,1.0000 -2.0000,0.0000,2.0000 -1.0000,1.0000,3.0000",
            "5.5000,6.5000,7.5000",
            "true false",
            "true true",
            "inf, -inf, 0 nan",
            "inf, inf, inf 1, 0, 0 2, 4, 6 3.7417 \
             0.26726123690605164, 0.5345224738121033, 0.8017836809158325 nan, nan, nan",
            "1 1 2 2 3 3 0.5, 1, 1.5 14",
            "3 2 1 1",
        ]
    );
}

#[test]
fn errors_name_vector3() {
    let source = "local v = Vector3.new(1, 2, 3) \
         print(pcall(function() return v + 1 end)) \
         print(pcall(function() return 1 - v end)) \
         print(pcall(function() return v % 2 end)) \
         print(pcall(function() return v + Vector2.new(1, 2) end)) \
         print(pcall(function() return v.Foo end)) \
         print(pcall(function() v.X = 1 end)) \
         print(pcall(function() return v:Dot(5) end)) \
         print(pcall(function() return v:Lerp(v, 'x') end)) \
         print(pcall(function() return CFrame.new(1, 2, 3) * 5 end)) \
         print(pcall(function() return CFrame.new(nil) end)) \
         print(getmetatable(v))";
    assert_eq!(
        run(source),
        [
            "false CommandBar:1: attempt to perform arithmetic (add) on Vector3 and number",
            "false CommandBar:1: attempt to perform arithmetic (sub) on number and Vector3",
            "false CommandBar:1: attempt to perform arithmetic (mod) on Vector3 and number",
            "false CommandBar:1: attempt to perform arithmetic (add) on Vector3 and Vector2",
            "false CommandBar:1: Foo is not a valid member of Vector3",
            "false CommandBar:1: attempt to index Vector3 with 'X'",
            "false CommandBar:1: invalid argument #2 to 'Dot' (Vector3 expected, got number)",
            "false CommandBar:1: invalid argument #3 to 'Lerp' (number expected, got string)",
            "false CommandBar:1: invalid argument #2 (Vector3 expected, got number)",
            "false CommandBar:1: invalid argument #1 to 'new' (Vector3 expected, got nil)",
            "The metatable is locked",
        ]
    );
}

/// `print` writes a Vector3 the way `tostring` does, not mlua's
/// `vector(…)`.
#[test]
fn text_is_luau_tostring() {
    let lua = crate::luau::new_vm();
    let tostring: mlua::Function = lua.globals().get("tostring").unwrap();
    for [x, y, z] in [
        [0.1, 1.0 / 3.0, 16_777_217.0],
        [1e-10, 1e21, 1e22],
        [-0.0, 123_456_789.0, 0.5],
        [1e-5, 1e-6, -3.4e38],
        [1.4e-45, f32::NAN, f32::NEG_INFINITY],
        [100.0, 0.001_25, -7.0e-7],
    ] {
        let v = mlua::Vector::new(x, y, z);
        let luau: String = tostring.call(Value::Vector(v)).unwrap();
        assert_eq!(super::text(&v), luau);
    }
}

#[test]
fn remotes_and_properties_carry_vector3s() {
    let lua = crate::luau::new_vm();
    let wire = crate::server::encode_args(
        &lua,
        [Value::Vector(mlua::Vector::new(1.0, 2.5, -3.0))].into_iter(),
    )
    .unwrap();
    assert_eq!(
        wire,
        [crate::server::Wire::Data(
            Variant::Vector3(rbx_dom::Vector3Data {
                x: 1.0,
                y: 2.5,
                z: -3.0
            }),
            "Vector3".into()
        )]
    );
    assert_eq!(
        run("local p = Instance.new('Part') p.Size = Vector3.new(1, 2, 3) \
             p:SetAttribute('a', vector.create(4, 5, 6)) \
             local o = Instance.new('Vector3Value') o.Value = p.Size * 2 \
             print(p.Size, typeof(p:GetAttribute('a')), p:GetAttribute('a') == Vector3.new(4, 5, 6), o.Value) \
             print(CFrame.new(1, 2, 3) * Vector3.one, CFrame.new(Vector3.one, Vector3.zero).Position) \
             print(pcall(function() p.Size = CFrame.new() end)) \
             print(pcall(function() p.CFrame = Vector3.one end))"),
        [
            "1, 2, 3 Vector3 true 2, 4, 6",
            "2, 3, 4 1, 1, 1",
            "false Unable to assign property Size. Vector3 expected, got CFrame",
            "false Unable to assign property CFrame. CFrame expected, got Vector3",
        ]
    );
}

/// `Magnitude` and `Unit` are answered natively, whichever way they are
/// spelled or asked for, and the methods and the rest as before.
#[test]
fn a_length_reads_the_same_however_it_is_asked() {
    let source = "local v = Vector3.new(2, 3, 6) \
         local key = 'Magnitude' \
         print(v.Magnitude, v.magnitude, v[key], (v * 2).Magnitude) \
         print(v.Unit == v / 7, v.unit == v.Unit, Vector3.zero.Unit ~= Vector3.zero.Unit) \
         print(v['X'], v['z'], v['Dot'] == v.dot, v:Dot(v)) \
         print(pcall(function() return v[1] end)) \
         print(pcall(function() return v[true] end))";
    assert_eq!(
        run(source),
        [
            "7 7 7 14",
            "true true true",
            "2 6 true 49",
            "false CommandBar:1: 1 is not a valid member of Vector3",
            "false CommandBar:1: true is not a valid member of Vector3",
        ]
    );
}
