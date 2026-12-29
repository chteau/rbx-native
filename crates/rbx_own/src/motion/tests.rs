use rbx_animation::import::asset::clip_from_model;
use rbx_sim::character::animate;

use super::*;

/// Every state and variant the stock `Animate` scripts name.
fn all() -> impl Iterator<Item = (&'static str, usize, bool)> {
    [true, false].into_iter().flat_map(|r15| {
        animate::states(r15).flat_map(move |(state, n)| (0..n).map(move |v| (state, v, r15)))
    })
}

#[test]
fn every_state_of_the_animate_script_has_a_motion() {
    for (state, variant, r15) in all() {
        let clip = clip(Look::RbxNative, state, variant, r15);
        let clip = clip.unwrap_or_else(|| panic!("nothing for {state}"));
        let emote = ["wave", "point", "cheer", "laugh"].contains(&state);
        let swing = state == "jump" || state == "toolslash" || state == "toollunge";
        assert_eq!(clip.looped, !(emote || swing), "{state}");
    }
}

#[test]
fn loops_end_where_they_start_and_nothing_jumps() {
    for (state, variant, r15) in all() {
        let clip = clip(Look::RbxNative, state, variant, r15).unwrap();
        let (first, last) = (&clip.keyframes[0], clip.keyframes.last().unwrap());
        if clip.looped {
            assert_eq!(first.poses, last.poses, "{state}");
            assert_eq!(first.faces, last.faces, "{state}");
        }
        for pair in clip.keyframes.windows(2) {
            let long = pair[1].time - pair[0].time;
            for (part, key) in &pair[0].poses {
                let (a, b) = (key.cframe, pair[1].poses[part].cframe);
                let turned = a.rotation.angle_between(b.rotation) / long;
                let moved = a.position.distance(b.position) / long;
                // Radians and studs a second no joint of a person goes past.
                assert!(
                    turned < 40.,
                    "{state}: {part} turns {turned} at {}",
                    pair[0].time
                );
                assert!(
                    moved < 20.,
                    "{state}: {part} moves {moved} at {}",
                    pair[0].time
                );
            }
        }
    }
}

#[test]
fn a_motion_reads_back_as_an_animation_asset() {
    for (state, r15) in [("walk", true), ("cheer", false), ("mood", true)] {
        let bytes = file(path(state, 0, r15).strip_prefix(OWN_PREFIX).unwrap()).unwrap();
        let read = clip_from_model(&bytes, state).unwrap();
        let made = clip(Look::RbxNative, state, 0, r15).unwrap();
        assert_eq!(read.looped, made.looped);
        assert_eq!(read.keyframes.len(), made.keyframes.len());
        assert_eq!(read.keyframes[3].poses.len(), made.keyframes[3].poses.len());
        assert_eq!(read.keyframes[3].faces.len(), made.keyframes[3].faces.len());
    }
}

#[test]
fn only_our_own_names_are_files() {
    assert!(file("animations/r15/idle-2.rbxm").is_some());
    for path in [
        "animations/r15/idle-0.rbxm",
        "animations/r7/idle.rbxm",
        "animations/r15/x.rbxm",
    ] {
        assert!(file(path).is_none(), "{path}");
    }
}
