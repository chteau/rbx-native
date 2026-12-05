//! Our default controls and camera on a gamepad: the left stick walks, A
//! jumps, the right stick turns the camera, each past the dead zone the
//! real client has.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Input, Session};

fn playing() -> Session {
    let dom: WeakDom = conformance::bare_place();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    session.clients[0].sim.input(Input::Gamepad {
        pad: 1,
        connected: true,
    });
    session.step();
    session
}

fn stick(session: &mut Session, code: &str, x: f32, y: f32) {
    session.clients[0].sim.input(Input::GamepadAxis {
        pad: 1,
        code: code.into(),
        position: [x, y, 0.0],
    });
}

fn root(session: &Session) -> [f32; 3] {
    let sim = &session.clients[0].sim;
    let (_, character) = sim.local_player().expect("joined");
    let dom = sim.dom();
    let model = dom.get(character.expect("a character")).unwrap();
    let root = model
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.name() == "HumanoidRootPart"))
        .unwrap();
    match dom.get(root).unwrap().properties().get("CFrame") {
        Some(Variant::CFrame(c)) => [c.position.x, c.position.y, c.position.z],
        _ => panic!("no root CFrame"),
    }
}

/// The camera's turn about +Y and its pitch, in degrees.
fn camera_angles(session: &Session) -> (f32, f32) {
    let (c, _) = session.clients[0].sim.camera().expect("a camera");
    let look = [-c.rotation[2], -c.rotation[5], -c.rotation[8]];
    (
        (-look[0]).atan2(-look[2]).to_degrees(),
        look[1].asin().to_degrees(),
    )
}

#[test]
fn the_left_stick_walks_past_the_dead_zone() {
    let mut session = playing();
    let start = root(&session);
    stick(&mut session, "Thumbstick1", 0.0, 0.19);
    session.run_for(1.0);
    let still = root(&session);
    assert!((still[2] - start[2]).abs() < 0.1, "{start:?} -> {still:?}");
    stick(&mut session, "Thumbstick1", 0.0, 1.0);
    session.run_for(1.0);
    stick(&mut session, "Thumbstick1", 0.0, 0.0);
    session.step();
    let moved = root(&session);
    // Up walks away from the camera (it starts behind, looking down -Z).
    assert!(moved[2] < start[2] - 10.0, "{start:?} -> {moved:?}");
}

#[test]
fn a_jumps() {
    let mut session = playing();
    let start = root(&session);
    session.clients[0].sim.input(Input::GamepadButton {
        pad: 1,
        code: "ButtonA".into(),
        down: true,
    });
    session.run_for(0.25);
    assert!(root(&session)[1] > start[1] + 1.0);
}

#[test]
fn the_right_stick_turns_the_camera_at_the_clients_speed() {
    let mut session = playing();
    let (yaw, pitch) = camera_angles(&session);
    stick(&mut session, "Thumbstick2", 0.19, 0.0);
    session.run_for(0.5);
    let (still, _) = camera_angles(&session);
    assert!((still - yaw).abs() < 0.01, "{yaw} -> {still}");
    stick(&mut session, "Thumbstick2", 1.0, 0.0);
    session.run_for(1.0);
    stick(&mut session, "Thumbstick2", 0.0, 0.0);
    session.step();
    let (turned, _) = camera_angles(&session);
    // 48.1 degrees a second to the right (yaw about +Y goes down).
    let turn = (yaw - turned).rem_euclid(360.0);
    assert!((turn - 48.1).abs() < 2.0, "{yaw} -> {turned}: {turn}");
    stick(&mut session, "Thumbstick2", 0.0, 1.0);
    session.run_for(0.5);
    stick(&mut session, "Thumbstick2", 0.0, 0.0);
    session.step();
    let (_, up) = camera_angles(&session);
    assert!((up - pitch - 34.9 / 2.0).abs() < 1.5, "{pitch} -> {up}");
}
