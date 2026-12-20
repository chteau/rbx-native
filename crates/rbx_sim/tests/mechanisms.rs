//! Mechanisms and characters against what real Roblox does with them: the
//! goldens of HumanoidOwnParts, AlignOrientationJointed, AngularImpulseMore
//! and ImpulseOwned, and the impulse arithmetic the docs give.

use rbx_sim::conformance::{self, TESTS};
use serde_json::Value;

/// Runs `name` in rbx_sim and checks it against its golden (fields with a
/// known gap aside): what it gave.
fn run(name: &str) -> Value {
    let ours = conformance::run_some_in_sim(600.0, &[name.to_owned()], None)
        .unwrap_or_else(|e| panic!("{name} runs in rbx_sim: {e}"));
    let result = ours[name].clone();
    let test = TESTS.iter().find(|t| t.name == name).expect("a test");
    let golden = conformance::golden(name).expect("a recorded golden");
    let off: Vec<String> = conformance::compare(test, &golden, &result)
        .into_iter()
        .filter(|r| !r.pass && r.gap.is_none())
        .map(|r| format!("{}: roblox {} ours {}", r.field, r.golden, r.ours))
        .collect();
    assert!(off.is_empty(), "{name}: {off:#?}");
    result
}

fn num(result: &Value, field: &str) -> f64 {
    result[field]
        .as_f64()
        .unwrap_or_else(|| panic!("{field} in {result}"))
}

/// A character whose upper torso, or head, is an assembly of its own (on an
/// AnimationConstraint) stands where it was: its floor sensor doesn't land
/// on the torso it starts inside, which carried it up 93 stud/s.
#[test]
fn own_parts_around_the_root_are_not_floor() {
    let result = run("HumanoidOwnParts");
    for rig in ["torso", "head", "legs_off"] {
        for second in 1..=3 {
            let y = num(&result, &format!("{rig}_y_{second}"));
            assert!((y - 2.95).abs() < 0.1, "{rig} at {second} s: {y}");
        }
        assert!(num(&result, &format!("{rig}_vy_fastest")) < 0.5, "{rig}");
        assert_eq!(result[format!("{rig}_state")], "Running");
    }
}

/// An AlignOrientation on a HumanoidRootPart turns the character to its
/// target (it stayed within half a degree of where it was).
#[test]
fn align_orientation_turns_a_character() {
    let result = run("AlignOrientationJointed");
    for rig in ["root", "root_still"] {
        let yaw = num(&result, &format!("{rig}_yaw_120"));
        assert!((yaw - 60.0).abs() < 1.0, "{rig}: {yaw}");
    }
}

/// ApplyAngularImpulse spins a free block at impulse / moment of inertia:
/// a 2x2x2 block of density 0.7 (mass 5.6, I = 5.6 * 8 / 12) given 20 about
/// Y, whether it was made that frame or hangs from a socket.
#[test]
fn angular_impulse_over_inertia() {
    let result = run("AngularImpulseMore");
    let expected = 20.0 / (5.6 * 8.0 / 12.0);
    for field in ["fresh_wy", "socket_wy"] {
        let wy = num(&result, field);
        assert!(
            (wy - expected).abs() < 0.05,
            "{field}: {wy} against {expected}"
        );
    }
}

/// A server script's impulses reach a part the player's client owns by
/// auto ownership; one SetNetworkOwner gave the player ignores them.
#[test]
fn server_impulses_reach_auto_owned_parts() {
    let result = run("ImpulseOwned");
    assert_eq!(result["auto_owner"], "player");
    assert!(num(&result, "auto_wy") > 4.5, "{result}");
    assert!(num(&result, "auto_vy_top") > 2.0, "{result}");
    assert_eq!(num(&result, "given_wy"), 0.0);
}
