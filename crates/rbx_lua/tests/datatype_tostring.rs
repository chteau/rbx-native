//! `tostring` of the datatypes holding float32s, against what Studio 0.751
//! printed for the same values over MCP `execute_luau`: most write `%.9g`
//! (`0.1` reads `0.100000001`), `Vector3` writes each component as Luau
//! writes a number, and the colour and sequence types keep six digits.

use rbx_dom::WeakDom;
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

fn printed(source: &str) -> Vec<String> {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    runtime.run(source).unwrap().lines().to_vec()
}

#[test]
fn float32_datatypes_print_like_studio() {
    let cases = [
        (
            "UDim.new(0.1, 5), UDim.new(1/3, -3), UDim.new(1e-7, 0), UDim.new(1e20, 0), UDim.new(123456.7, 0), UDim.new(16777217, 0)",
            "0.100000001, 5 0.333333343, -3 1.00000001e-07, 0 1.00000002e+20, 0 123456.703, 0 16777216, 0",
        ),
        (
            "UDim.new(1/0, 0), UDim.new(-1/0, 0), UDim.new(0/0, 0), UDim.new(-0, 0), UDim.new(1e-5, 0), UDim.new(1e9, 0), UDim.new(123456789, 0)",
            "INF, 0 -INF, 0 NAN, 0 -0, 0 9.99999975e-06, 0 1e+09, 0 123456792, 0",
        ),
        (
            "UDim2.new(0.1, 1, 1/3, 2), UDim2.new(0, 0, 1, 0)",
            "{0.100000001, 1}, {0.333333343, 2} {0, 0}, {1, 0}",
        ),
        (
            "Vector3.new(0.1, 1/3, 123456.7), Vector3.new(1e-7, 1e20, 16777217), Vector3.new(-0, 1e21, 1e-5), Vector3.new(1, 2, 3)",
            "0.10000000149011612, 0.3333333432674408, 123456.703125 1.0000000116860974e-07, 100000002004087730000, 16777216 -0, 1.0000000200408773e+21, 0.000009999999747378752 1, 2, 3",
        ),
        (
            "Vector2.new(0.1, 1/3), Vector2.new(1e-7, 1e20), Vector2.new(1/0, 0/0)",
            "0.100000001, 0.333333343 1.00000001e-07, 1.00000002e+20 INF, NAN",
        ),
        (
            "Color3.new(0.1, 1/3, 0.7), Color3.new(1e-7, 2, 123.456), Color3.fromRGB(255, 128, 0)",
            "0.1, 0.333333, 0.7 1e-07, 2, 123.456 1, 0.501961, 0",
        ),
        (
            "CFrame.new(0.1, 1/3, 1e20) * CFrame.Angles(0.1, 0, 0), CFrame.new(1, 2, 3)",
            "0.100000001, 0.333333343, 1.00000002e+20, 1, 0, 0, 0, 0.995004177, -0.0998334214, 0, 0.0998334214, 0.995004177 1, 2, 3, 1, 0, 0, 0, 1, 0, 0, 0, 1",
        ),
        (
            "Rect.new(0.1, 1/3, 1e-7, 1e20), Rect.new(1, 2, 3, 4)",
            "1.00000001e-07, 0.333333343, 0.100000001, 1.00000002e+20 1, 2, 3, 4",
        ),
        (
            "Ray.new(Vector3.new(0.1, 0, 0), Vector3.new(1/3, 0, 0))",
            "{0.100000001, 0, 0}, {0.333333343, 0, 0}",
        ),
        (
            "Region3.new(Vector3.new(0.1, 0, 0), Vector3.new(1/3, 1, 1)), Region3.new(Vector3.new(0, 0, 0), Vector3.new(2, 4, 6))",
            "0.216666669, 0.5, 0.5, 1, 0, 0, 0, 1, 0, 0, 0, 1; 0.233333349, 1, 1 1, 2, 3, 1, 0, 0, 0, 1, 0, 0, 0, 1; 2, 4, 6",
        ),
        (
            "TweenInfo.new(0.1, Enum.EasingStyle.Linear, Enum.EasingDirection.In, 0, false, 1/3)",
            "Time:0.1 DelayTime:0.333333 RepeatCount:0 Reverses:False EasingDirection:In EasingStyle:Linear",
        ),
        (
            "PathWaypoint.new(Vector3.new(0.1, 1/3, 0), Enum.PathWaypointAction.Walk), PathWaypoint.new(Vector3.new(1, 2, 3), Enum.PathWaypointAction.Jump, 'lab')",
            "{0.100000001, 0.333333343, 0}, Walk,  {1, 2, 3}, Jump, lab",
        ),
        (
            "FloatCurveKey.new(0.1, 1/3, Enum.KeyInterpolationMode.Linear)",
            "{Linear, 0.100000001, 0.333333343, nil, nil}",
        ),
        (
            "Path2DControlPoint.new(UDim2.new(0.1, 0, 0, 0))",
            "Path2DControlPoint { Position = {0.100000001, 0}, {0, 0}, LeftTangent = {0, 0}, {0, 0}, RightTangent = {0, 0}, {0, 0} }",
        ),
    ];
    for (values, studio) in cases {
        let lines = printed(&format!("print({values})"));
        assert_eq!(lines, [studio], "{values}");
    }
}
