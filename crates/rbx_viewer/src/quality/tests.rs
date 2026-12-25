use super::*;

/// Every level, as the renderer would see it.
fn profiles() -> Vec<QualityProfile> {
    (QualityLevel::MIN..=QualityLevel::MAX)
        .map(|level| QualityLevel::Level(level).profile())
        .collect()
}

#[test]
fn tuned_ends_give_the_same_profile_at_every_level() {
    for level in QualityLevel::MIN..=QualityLevel::MAX {
        let level = QualityLevel::Level(level);
        assert_eq!(level.profile_in(&TUNED_BAND_ENDS), level.profile());
    }
}

#[test]
fn moving_an_end_moves_which_band_a_level_gets() {
    let moved = [3, 4, 6, 7, 8, 9, 15];
    let level = QualityLevel::Level(3);
    // The bands alone: how small it is drawn, and with which shaders, goes by
    // the level itself.
    let second = QualityProfile {
        render_scale: 1.0,
        ..QualityLevel::Level(2).profile()
    };
    let fourth = QualityProfile {
        lean: true,
        ..QualityLevel::Level(4).profile()
    };
    assert_eq!(level.profile_in(&moved), second);
    assert_eq!(level.profile(), fourth);
    assert_ne!(level.profile_in(&moved), level.profile());
}

#[test]
fn band_ends_must_ascend_strictly_within_the_levels() {
    assert!(valid_band_ends(&TUNED_BAND_ENDS));
    assert!(valid_band_ends(&[1, 2, 3, 4, 5, 6, 20]));
    assert!(!valid_band_ends(&[4, 2, 6, 7, 8, 9, 15]));
    assert!(!valid_band_ends(&[2, 4, 4, 7, 8, 9, 15]));
    assert!(!valid_band_ends(&[0, 4, 6, 7, 8, 9, 15]));
    assert!(!valid_band_ends(&[2, 4, 6, 7, 8, 9, 21]));
}

#[test]
fn every_level_in_range_resolves_to_itself() {
    for level in QualityLevel::MIN..=QualityLevel::MAX {
        assert_eq!(QualityLevel::Level(level).resolved(), level);
    }
}

#[test]
fn a_level_outside_the_range_is_clamped_rather_than_lost() {
    assert_eq!(QualityLevel::Level(0).resolved(), QualityLevel::MIN);
    assert_eq!(QualityLevel::Level(99).resolved(), QualityLevel::MAX);
}

// Resolving Automatic is the path screenshots and fixtures take, and it must be
// the top level rather than a guess; a host with a frame clock never resolves it
// at all, it drives `FrameRateManager` and sets the level itself.
#[test]
fn automatic_and_the_default_are_both_the_top_level() {
    assert_eq!(QualityLevel::Automatic.resolved(), QualityLevel::MAX);
    assert_eq!(QualityLevel::default().resolved(), QualityLevel::MAX);
    assert_eq!(
        QualityLevel::Automatic.profile(),
        QualityLevel::Level(QualityLevel::MAX).profile()
    );
}

#[test]
fn the_words_and_the_numbers_both_parse() {
    for text in ["auto", "AUTO", "automatic", " Automatic "] {
        assert_eq!(text.parse(), Ok(QualityLevel::Automatic), "{text}");
    }
    for text in ["7", "07", "Level07", "level7", "LEVEL07"] {
        assert_eq!(text.parse(), Ok(QualityLevel::Level(7)), "{text}");
    }
    assert_eq!("21".parse(), Ok(QualityLevel::Level(21)));
    assert_eq!("1".parse(), Ok(QualityLevel::Level(1)));
}

#[test]
fn anything_outside_the_enum_is_refused() {
    for text in ["0", "22", "300", "", "level", "high", "ultra", "-1", "7.5"] {
        assert!(text.parse::<QualityLevel>().is_err(), "{text}");
    }
}

/// The whole promise of the table: no knob may get *worse* as the level rises.
/// A row edited by hand is exactly where that would break.
#[test]
fn every_knob_only_ever_improves_with_the_level() {
    for pair in profiles().windows(2) {
        let [low, high] = [pair[0], pair[1]];
        assert!(!low.shadows || high.shadows);
        assert!(low.shadow_map_size <= high.shadow_map_size);
        assert!(low.shadow_pcf_radius_scale <= high.shadow_pcf_radius_scale);
        assert!(low.shadow_distance <= high.shadow_distance);
        assert!(!low.bloom || high.bloom);
        assert!(!low.screen_effects || high.screen_effects);
        assert!(!low.color_correction || high.color_correction);
        assert!(low.local_lights_max <= high.local_lights_max);
        assert!(low.local_shadow_lights_max <= high.local_shadow_lights_max);
        assert!(low.texture_max_size <= high.texture_max_size);
        assert!(low.anisotropy <= high.anisotropy);
        assert!(!low.env_reflections || high.env_reflections);
        assert!(low.env_specular <= high.env_specular);
        assert!(low.render_distance <= high.render_distance);
        assert!(low.msaa_samples <= high.msaa_samples);
        assert!(!low.decals || high.decals);
        assert!(low.grass_distance <= high.grass_distance);
        assert!(low.grass_density <= high.grass_density);
        assert!(!low.water_waves || high.water_waves);
        assert!(!low.water_reflections || high.water_reflections);
    }
}

#[test]
fn shadows_appear_at_five_and_never_switch_off_again() {
    for level in QualityLevel::MIN..5 {
        assert!(!QualityLevel::Level(level).profile().shadows, "{level}");
    }
    for level in 5..=QualityLevel::MAX {
        assert!(QualityLevel::Level(level).profile().shadows, "{level}");
    }
}

// Shadows arrive hard-edged and only start honouring the place's own
// `ShadowSoftness` at 7, which is also where the map doubles.
#[test]
fn the_map_grows_and_softens_in_step_with_the_bands() {
    let profile = |level| QualityLevel::Level(level).profile();

    assert_eq!(profile(6).shadow_map_size, 1024);
    assert_eq!(profile(6).shadow_pcf_radius_scale, table::HARD_SHADOW_EDGE);
    assert_eq!(profile(7).shadow_map_size, 2048);
    assert_eq!(
        profile(7).shadow_pcf_radius_scale,
        table::PLACE_SHADOW_SOFTNESS
    );
    assert_eq!(profile(9).shadow_map_size, 2048);
    assert_eq!(profile(10).shadow_map_size, 4096);
    // The top band doubles the map again rather than just the distance (see
    // `table::FAR_SHADOWS_STUDS`'s doc comment): otherwise max quality would
    // hand back the same texel density as level 9, not an improvement on it.
    assert_eq!(profile(QualityLevel::MAX).shadow_map_size, 8192);
}

#[test]
fn the_shadow_distance_steps_at_nine_and_at_sixteen() {
    let distance = |level| QualityLevel::Level(level).profile().shadow_distance;

    assert_eq!(distance(8), table::NEAR_SHADOWS_STUDS);
    assert_eq!(distance(9), table::MID_SHADOWS_STUDS);
    assert_eq!(distance(15), table::MID_SHADOWS_STUDS);
    assert_eq!(distance(16), table::FAR_SHADOWS_STUDS);
}

// The community's reading puts the bloom at level 5, the same level shadows
// arrive at. Neon's own glow steps by its own levels, see below.
#[test]
fn the_bloom_arrives_at_five_and_the_grade_at_three() {
    assert!(!QualityLevel::Level(4).profile().bloom);
    assert!(QualityLevel::Level(5).profile().bloom);
    // Sun rays and depth of field go with it.
    assert!(!QualityLevel::Level(4).profile().screen_effects);
    assert!(QualityLevel::Level(5).profile().screen_effects);
    assert!(!QualityLevel::Level(2).profile().color_correction);
    assert!(QualityLevel::Level(3).profile().color_correction);
}

// Measured in Studio 0.748 by stepping `EditQualityLevel` over the same Neon
// parts. The steps go by the level, whatever the band ends are set to.
#[test]
fn neon_glows_reduced_from_six_and_in_full_from_twelve() {
    let glow = |level| QualityLevel::Level(level).profile().neon_glow;
    let moved = |level| {
        QualityLevel::Level(level)
            .profile_in(&[3, 5, 7, 9, 10, 11, 13])
            .neon_glow
    };

    for level in [1, 5] {
        assert_eq!(glow(level), NeonGlow::Off);
    }
    for level in [6, 11] {
        assert_eq!(glow(level), NeonGlow::Reduced);
        assert_eq!(moved(level), NeonGlow::Reduced);
    }
    for level in [12, 15, 16, 21] {
        assert_eq!(glow(level), NeonGlow::Full);
    }
    assert_eq!(moved(5), NeonGlow::Off);
}

// Measured in Studio 0.751: a Future place's local lights stay voxel-lit up
// to level 12, whatever the band ends are set to.
#[test]
fn future_lights_take_over_from_level_thirteen() {
    let future = |level, ends: &[u8; 7]| QualityLevel::Level(level).profile_in(ends).future_lights;
    for ends in [&TUNED_BAND_ENDS, &[3, 5, 7, 9, 10, 11, 13]] {
        assert!(!future(1, ends) && !future(12, ends));
        assert!(future(13, ends) && future(21, ends));
    }
}

#[test]
fn the_local_light_cap_lifts_band_by_band_and_ends_unlimited() {
    let cap = |level| QualityLevel::Level(level).profile().local_lights_max;

    // Never none: Studio shows a place's lights at level 1 too, though the
    // low-end level keeps only the nearest few.
    assert_eq!(cap(1), 8);
    assert_eq!(cap(2), 32);
    assert_eq!(cap(3), 32);
    assert_eq!(cap(5), 64);
    assert_eq!(cap(7), 256);
    assert_eq!(cap(9), 256);
    assert_eq!(cap(10), usize::MAX);
    assert_eq!(cap(QualityLevel::MAX), usize::MAX);
}

// One map per shadowed light, so the cap is also the shadow texture array's
// layer count: it has to stay a handful of small bands, not grow with the
// place's own light count the way `local_lights_max` does.
#[test]
fn the_local_shadow_cap_lifts_at_seven_ten_and_sixteen() {
    let cap = |level| QualityLevel::Level(level).profile().local_shadow_lights_max;

    assert_eq!(cap(6), 0);
    assert_eq!(cap(7), 4);
    assert_eq!(cap(9), 4);
    assert_eq!(cap(10), 8);
    assert_eq!(cap(15), 8);
    assert_eq!(cap(16), 16);
    assert_eq!(cap(QualityLevel::MAX), 16);
}

// "Apparent texture resolution" is the one thing Roblox's own wording is
// explicit about, and it is what these two bands are.
#[test]
fn texture_detail_climbs_in_two_steps_and_anisotropy_in_two_more() {
    let profile = |level| QualityLevel::Level(level).profile();

    assert_eq!(profile(2).texture_max_size, 256);
    assert_eq!(profile(3).texture_max_size, 512);
    assert_eq!(profile(6).texture_max_size, 512);
    assert_eq!(profile(7).texture_max_size, 1024);
    assert_eq!(profile(QualityLevel::MAX).texture_max_size, 1024);

    assert_eq!(profile(4).anisotropy, 1);
    assert_eq!(profile(5).anisotropy, 4);
    assert_eq!(profile(9).anisotropy, 4);
    assert_eq!(profile(10).anisotropy, 16);
}

// Studio 0.748 shows no environment specular on a surface up to level 5 and
// ramps it in from 6 to 16 (black SmoothPlastic reflecting the sky, as a share
// of level 21's in linear light), and the view distance only stops being a
// limit at the top band, which is what keeps a reference capture identical.
#[test]
fn reflections_start_at_six_and_the_view_distance_ends_unlimited() {
    let profile = |level| QualityLevel::Level(level).profile();

    assert!(!profile(5).env_reflections);
    assert!(profile(6).env_reflections);
    for (level, share) in [
        (1, 0.0),
        (5, 0.0),
        (6, 0.29),
        (7, 0.63),
        (8, 0.77),
        (12, 0.94),
        (16, 1.0),
        (21, 1.0),
    ] {
        assert_eq!(profile(level).env_specular, share, "level {level}");
    }
    // By the level, not the band, wherever the band ends are set.
    let moved = QualityLevel::Level(6).profile_in(&[1, 2, 3, 4, 5, 10, 15]);
    assert_eq!(moved.env_specular, 0.29);

    assert_eq!(profile(2).render_distance, table::NEAR_RENDER_STUDS);
    assert_eq!(profile(6).render_distance, table::MID_RENDER_STUDS);
    assert_eq!(profile(9).render_distance, table::FAR_RENDER_STUDS);
    assert_eq!(profile(15).render_distance, table::DISTANT_RENDER_STUDS);
    assert!(profile(16).render_distance.is_infinite());
    assert!(profile(QualityLevel::MAX).render_distance.is_infinite());
}

// The one band where the surface pipelines differ, which is why the boundary is
// worth pinning: a switch across it rebuilds them.
#[test]
fn multisampling_starts_at_the_top_band() {
    assert_eq!(QualityLevel::Level(15).profile().msaa_samples, 1);
    assert_eq!(QualityLevel::Level(16).profile().msaa_samples, 4);
}

#[test]
fn decals_survive_every_level() {
    assert!(profiles().iter().all(|profile| profile.decals));
}

// `renderer::texture` uploads to `table::MAX_TEXTURE_SIZE` and relies on no
// band ever viewing past it, a band that did would be silently cropped.
#[test]
fn no_band_asks_to_view_past_the_upload_cap() {
    assert!(profiles()
        .iter()
        .all(|profile| profile.texture_max_size <= table::MAX_TEXTURE_SIZE));
}

// Roblox only draws a `ForceField`'s intersection glow above level 15.
#[test]
fn force_field_intersections_start_at_level_16() {
    assert!(!QualityLevel::Level(15).profile().force_field_intersections);
    assert!(QualityLevel::Level(16).profile().force_field_intersections);
    assert!(
        QualityLevel::Level(QualityLevel::MAX)
            .profile()
            .force_field_intersections
    );
}

// Calm water below 7, ripples from 7, the scene in its reflections from 10;
// the top band (Roblox's own "highest Editor Quality Level") has both.
#[test]
fn water_ripples_at_seven_and_reflects_the_scene_from_ten() {
    let profile = |level| QualityLevel::Level(level).profile();

    assert!(!profile(6).water_waves);
    assert!(profile(7).water_waves);
    assert!(!profile(9).water_reflections);
    assert!(profile(10).water_reflections);
    assert!(profile(QualityLevel::MAX).water_waves);
    assert!(profile(QualityLevel::MAX).water_reflections);
}

// The lowest level alone draws as cheaply as the renderer can; the two above
// it share its shaders, and the pixels come back one step at a time.
#[test]
fn the_lowest_levels_are_lean_and_drawn_small() {
    let profile = |level| QualityLevel::Level(level).profile();
    assert!(profile(1).low_end);
    assert!(!profile(2).low_end);
    assert_eq!(
        [1, 2, 3, 4].map(|l| profile(l).lean),
        [true, true, true, false]
    );
    assert_eq!(
        [1, 2, 3, 4].map(|l| profile(l).render_scale),
        [0.5, 0.75, 1.0, 1.0]
    );
}

// The lean shaders read no shadow map: a user whose own band ends bring the
// shadowed band down to level 3 still gets the shadows.
#[test]
fn a_shadowed_band_is_never_lean() {
    let moved = QualityLevel::Level(3).profile_in(&[1, 2, 3, 4, 5, 6, 7]);
    assert!(moved.shadows);
    assert!(!moved.lean);
}
