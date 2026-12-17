use rbx_dom::{CFrameData, Vector3Data};

use super::{cframe_of, pose_of};

#[test]
fn cframe_round_trips_through_a_pose() {
    let c = std::f32::consts::FRAC_1_SQRT_2;
    // 45 degrees about Y, row-major.
    let cframe = CFrameData {
        position: Vector3Data {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
        rotation: [c, 0.0, c, 0.0, 1.0, 0.0, -c, 0.0, c],
    };
    let back = cframe_of(&pose_of(&cframe));
    assert_eq!(back.position, cframe.position);
    for (a, b) in back.rotation.iter().zip(cframe.rotation) {
        assert!(
            (a - b).abs() < 1e-6,
            "{:?} vs {:?}",
            back.rotation,
            cframe.rotation
        );
    }
}

#[test]
fn a_weld_constraint_saved_off_does_not_weld() {
    use rbx_dom::{Variant, WeakDom};
    use rbx_reflection::ReflectionDatabase;

    let db = ReflectionDatabase::embedded();
    let mut dom = WeakDom::new();
    let a = dom.new_instance("Part", "A", None);
    let b = dom.new_instance("Part", "B", None);
    let weld = dom.new_instance("WeldConstraint", "Weld", None);
    dom.set_property(weld, "Part0", Variant::Ref(a)).unwrap();
    dom.set_property(weld, "Part1", Variant::Ref(b)).unwrap();
    let read = |dom: &WeakDom| super::Joint::read(dom, &db, dom.get(weld).unwrap()).is_some();

    dom.set_property(weld, "State", Variant::Int32(3)).unwrap();
    assert!(read(&dom));
    dom.set_property(weld, "State", Variant::Int32(0)).unwrap();
    assert!(!read(&dom));
}
