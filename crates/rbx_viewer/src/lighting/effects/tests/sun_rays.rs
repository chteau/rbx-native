use super::*;

#[test]
fn a_lighting_with_no_sun_rays_effect_at_all_has_no_sun_rays() {
    let effects = read_effects(&[]);

    assert_eq!(effects.sun_rays, None);
}

// Parse sun rays properties: subtle intensity (0.01) and spread (0.1) values
// are easy to miss if rendered incorrectly.
#[test]
fn a_sun_rays_effect_is_read_property_by_property() {
    let effects = read_effects(&[(
        "SunRaysEffect",
        &[
            ("Intensity", Variant::Float32(0.01)),
            ("Spread", Variant::Float32(0.1)),
        ],
    )]);

    assert_eq!(
        effects.sun_rays,
        Some(SunRays {
            intensity: 0.01,
            spread: 0.1,
            color: Vec3::ONE,
        })
    );
}

// No known fixture ever omits either property, so this is the fallback this
// renderer picked rather than one lifted from a captured default: no rays
// rather than guessed ones.
#[test]
fn a_sun_rays_effect_that_never_serialized_its_properties_renders_no_rays() {
    let effects = read_effects(&[("SunRaysEffect", &[])]);

    assert_eq!(
        effects.sun_rays,
        Some(SunRays {
            intensity: 0.0,
            spread: 0.0,
            color: Vec3::ONE,
        })
    );
}

#[test]
fn a_disabled_sun_rays_effect_leaves_no_sun_rays_at_all() {
    let effects = read_effects(&[(
        "SunRaysEffect",
        &[
            ("Enabled", Variant::Bool(false)),
            ("Intensity", Variant::Float32(1.0)),
        ],
    )]);

    assert_eq!(effects.sun_rays, None);
}

#[test]
fn a_disabled_sun_rays_effect_lets_the_next_enabled_one_win() {
    let effects = read_effects(&[
        (
            "SunRaysEffect",
            &[
                ("Enabled", Variant::Bool(false)),
                ("Intensity", Variant::Float32(9.0)),
            ],
        ),
        ("SunRaysEffect", &[("Intensity", Variant::Float32(0.5))]),
    ]);

    assert_eq!(
        effects.sun_rays,
        Some(SunRays {
            intensity: 0.5,
            spread: 0.0,
            color: Vec3::ONE,
        })
    );
}

#[test]
fn the_rays_are_pale_blue_by_day_and_orange_at_either_end_of_it() {
    use crate::lighting::sun::rays_at;

    let day = rays_at(12.0);
    assert!(day.x < day.y && day.y < day.z, "{day}");
    for clock in [8.0, 14.5, 16.0] {
        assert_eq!(rays_at(clock), day, "{clock}");
    }
    let evening = rays_at(17.0);
    assert!(evening.x > 1.0 && evening.y < 0.5 && evening.z == 0.0);
    assert_eq!(rays_at(7.0), evening);
    let between = rays_at(16.75);
    assert!(between.x < evening.x && between.x > day.x);
    assert!(between.z > evening.z && between.z < day.z);
    for night in [0.0, 6.0, 18.0, 23.0] {
        assert_eq!(rays_at(night), Vec3::ZERO, "{night}");
    }
}
