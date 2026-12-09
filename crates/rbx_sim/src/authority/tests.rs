use super::*;
use rbx_dom::{CFrameData, Vector3Data};

const ZERO: Vector3Data = Vector3Data {
    x: 0.0,
    y: 0.0,
    z: 0.0,
};

fn placed(part: Ref, x: f32) -> Placed {
    Placed {
        part,
        cframe: CFrameData {
            position: Vector3Data { x, y: 3.0, z: 0.0 },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        },
        linear: ZERO,
        angular: ZERO,
    }
}

fn at(parts: &[(Ref, f32)]) -> Snapshot {
    Snapshot {
        poses: parts.iter().map(|&(p, x)| (p, placed(p, x))).collect(),
        ..Default::default()
    }
}

#[test]
fn a_pose_within_tolerance_is_no_misprediction() {
    let part = Ref::new(7);
    assert!(mismatches(&at(&[(part, 1.0)]), &at(&[(part, 1.005)]), &[part].into()).is_empty());
    let found = mismatches(&at(&[(part, 1.0)]), &at(&[(part, 1.5)]), &[part].into());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].instance, part);
    assert_eq!(found[0].properties[0].0, "CFrame");
}

#[test]
fn only_what_the_server_reported_is_checked() {
    let (a, b) = (Ref::new(1), Ref::new(2));
    // `b` is predicted but the server said nothing of it this frame.
    assert!(mismatches(&at(&[(a, 0.0), (b, 9.0)]), &at(&[(a, 0.0)]), &[a, b].into()).is_empty());
}

#[test]
fn only_assembly_roots_poses_are_checked() {
    let (root, limb) = (Ref::new(1), Ref::new(2));
    let mine = at(&[(root, 0.0), (limb, 0.0)]);
    let server = at(&[(root, 0.0), (limb, 3.0)]);
    assert!(mismatches(&mine, &server, &[root].into()).is_empty());
}

#[test]
fn the_lead_is_the_uplink_in_whole_frames() {
    let way = |latency: f64, jitter: f64| crate::link::Way {
        latency,
        jitter,
        loss: 0.0,
    };
    assert_eq!(lead(&way(0.0, 0.0)), 3);
    assert_eq!(lead(&way(1.0 / 60.0, 0.0)), 4);
    assert_eq!(lead(&way(0.1, 0.0)), 9);
    assert_eq!(lead(&way(0.1, 0.02)), 11);
}

#[test]
fn late_inputs_are_dropped_and_lost_ones_repeat_the_last() {
    let steer = |x: f64| Inputs {
        steer: Some(Steer {
            humanoid: Ref::new(5),
            direction: [x, 0.0, 0.0],
            jump: false,
            facing: None,
        }),
        actions: Vec::new(),
    };
    let mut buffer = InputBuffer::default();
    buffer.arrive(10, steer(1.0), 8);
    buffer.arrive(8, steer(2.0), 8);
    assert_eq!(buffer.late, 1);
    // Frame 9 has nothing yet: the last (none) stands.
    assert_eq!(buffer.take(9), &Inputs::default());
    assert_eq!(buffer.take(10), &steer(1.0));
    // Frame 11's never came: frame 10's carries on.
    assert_eq!(buffer.take(11), &steer(1.0));
}

#[test]
fn history_answers_by_frame_and_resimulation_overwrites() {
    let part = Ref::new(4);
    let mut predictor = Predictor::default();
    for frame in 1..=5 {
        predictor.keep(frame, Inputs::default(), at(&[(part, frame as f32)]));
    }
    assert_eq!(
        predictor.after(3).iter().map(|e| e.0).collect::<Vec<_>>(),
        vec![4, 5]
    );
    predictor.keep(4, Inputs::default(), at(&[(part, 40.0)]));
    let pose = predictor.predicted(4).unwrap().poses[&part];
    assert_eq!(pose.cframe.position.x, 40.0);
    predictor.checked(3);
    assert!(predictor.predicted(3).is_none());
    assert!(predictor.predicted(5).is_some());
}
