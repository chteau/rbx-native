//! rbx_sim against the goldens recorded from real Roblox. A test whose
//! golden names a `known_gap` is reported, not failed; an unrecorded one
//! is skipped, and so is a field named in the golden's `known_gaps`, and a
//! test whose Roblox assets aren't in the asset cache (a fresh CI machine).

use rbx_sim::conformance::{self, TESTS};

/// How many tests the recorded ones are dealt out over. All in one, they ran
/// one after another for most of the time the whole workspace's tests took.
const HANDS: usize = 12;

macro_rules! matches_the_recorded_goldens {
    ($($name:ident $hand:literal)*) => {
        $(#[test]
        fn $name() {
            matches_goldens($hand);
        })*

        /// A hand nobody holds would be recordings nobody checks.
        #[test]
        fn every_golden_is_in_a_hand() {
            assert_eq!([$($hand),*], std::array::from_fn::<usize, HANDS, _>(|i| i));
        }
    };
}

matches_the_recorded_goldens! {
    matches_the_recorded_goldens_a 0
    matches_the_recorded_goldens_b 1
    matches_the_recorded_goldens_c 2
    matches_the_recorded_goldens_d 3
    matches_the_recorded_goldens_e 4
    matches_the_recorded_goldens_f 5
    matches_the_recorded_goldens_g 6
    matches_the_recorded_goldens_h 7
    matches_the_recorded_goldens_i 8
    matches_the_recorded_goldens_j 9
    matches_the_recorded_goldens_k 10
    matches_the_recorded_goldens_l 11
}

fn matches_goldens(hand: usize) {
    let dealt = || TESTS.iter().skip(hand).step_by(HANDS);
    let names: Vec<String> = dealt().map(|test| test.name.to_owned()).collect();
    let ours =
        conformance::run_some_in_sim(2400.0, &names, None).expect("the suite runs in rbx_sim");
    let mut failures = Vec::new();
    for test in dealt() {
        let Some(golden) = conformance::golden(test.name).filter(|g| g["status"] == "recorded")
        else {
            continue;
        };
        let missing = conformance::missing_assets(test.name);
        if !missing.is_empty() {
            eprintln!("skipped {}: assets {missing:?} aren't cached", test.name);
            continue;
        }
        let mine = ours.get(test.name).cloned().unwrap_or_default();
        let rows = conformance::compare(test, &golden, &mine);
        let off: Vec<String> = rows
            .iter()
            .filter(|r| !r.pass)
            .filter(|r| {
                r.gap
                    .as_ref()
                    .inspect(|gap| eprintln!("known gap in {}.{}: {gap}", r.test, r.field))
                    .is_none()
            })
            .map(|r| {
                format!(
                    "{}.{}: roblox {} ours {}",
                    r.test, r.field, r.golden, r.ours
                )
            })
            .collect();
        if off.is_empty() {
            continue;
        }
        match golden["known_gap"].as_str() {
            Some(gap) => eprintln!("known gap in {}: {gap}", test.name),
            None => failures.extend(off),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Frame by frame, not only where they end up: characters step onto blocks
/// and climb slopes as the recorded ones did (the median test only sees the
/// last frame), and one on a slope too steep for it stays at its foot,
/// stepping up and sliding back.
#[test]
fn characters_climb_steps_and_slopes_frame_for_frame() {
    let names = ["HumanoidStep".to_owned(), "HumanoidSlope".to_owned()];
    let ours = conformance::run_some_in_sim(600.0, &names, None).expect("both run in rbx_sim");
    let heights = |v: &serde_json::Value| -> Vec<f64> {
        (v.as_array().unwrap().iter())
            .map(|y| y.as_f64().unwrap())
            .collect()
    };
    for (test, trace, within) in [
        ("HumanoidStep", "_r15_15", 0.06),
        ("HumanoidStep", "_r6_2", 0.06),
        ("HumanoidSlope", "_s30", 0.1),
        ("HumanoidSlope", "_s60", 0.4),
    ] {
        let golden = conformance::golden(test).unwrap();
        let ours = heights(&ours[test][trace]);
        // The nearest pass: they start a fraction of a frame apart.
        let off = (golden["raw"].as_array().unwrap().iter())
            .map(|pass| {
                (heights(&pass[trace]).iter().zip(&ours))
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f64::max)
            })
            .fold(f64::INFINITY, f64::min);
        assert!(off < within, "{test}.{trace}: {off} studs off: {ours:?}");
    }
    let steep = heights(&ours["HumanoidSlope"]["_s60m"]);
    let foot = steep[30..].iter().all(|y| (0.6..1.3).contains(y));
    assert!(foot, "not held at the slope's foot: {steep:?}");
}

/// Water, without the goldens: a character dropped in falls freely until
/// its middle is about a stud from the surface (its legs going in first
/// don't slow it), and one that reaches a pool's bottom bounces off it and
/// keeps swimming instead of getting up under water.
#[test]
fn a_character_falls_into_water_and_swims_off_the_bottom() {
    let ours = conformance::run_some_in_sim(600.0, &["WaterEntry".to_owned()], None)
        .expect("WaterEntry runs in rbx_sim");
    let result = &ours["WaterEntry"];
    let fields = result.as_object().unwrap();
    for (name, states) in fields.iter().filter(|(k, _)| k.ends_with("_states")) {
        assert!(
            !states.as_str().unwrap().contains("GettingUp"),
            "{name}: {states}"
        );
    }
    let frames = |name: &str| -> Vec<(f64, f64)> {
        result[format!("_{name}_trace")]
            .as_str()
            .unwrap()
            .split(", ")
            .map(|row| {
                let mut cells = row.split(' ').map(|c| c.parse::<f64>().unwrap_or(0.0));
                (cells.next().unwrap(), cells.next().unwrap())
            })
            .collect()
    };
    for rig in ["r6", "r15"] {
        let lake = frames(&format!("{rig}_lake24"));
        // Every frame that ends with the root 1.6 studs or more above the
        // surface gained a full frame of gravity (196.2 / 60).
        for pair in lake.windows(2).skip(8) {
            if pair[1].0 >= 1.6 {
                assert!(
                    (pair[0].1 - pair[1].1 - 3.27).abs() < 0.1,
                    "{rig}: {pair:?}"
                );
            }
        }
    }
    let pool = frames("r6_pool48");
    let bounce = pool.windows(2).any(|p| p[0].1 < -30.0 && p[1].1 > 10.0);
    assert!(bounce, "no bounce off the pool's bottom: {pool:?}");
}

/// Swimming, without the goldens: born deep it swims at once and floats
/// up, Move with a part down dives, a swimmer leans into its stroke and
/// stands back up when it stops, Jump held under water rises faster, and
/// the player's camera steers it up and down.
#[test]
fn a_swimmer_dives_leans_and_rises() {
    let ours = conformance::run_some_in_sim(900.0, &["SwimMove".to_owned()], None)
        .expect("SwimMove runs in rbx_sim");
    let result = &ours["SwimMove"];
    let num = |name: &str| result[name].as_f64().unwrap_or_else(|| panic!("{name}"));
    let rows = |name: &str| -> Vec<Vec<String>> {
        result[format!("_{name}")]
            .as_str()
            .unwrap()
            .split(", ")
            .map(|row| row.split(' ').map(str::to_owned).collect())
            .collect()
    };
    for rig in ["r6", "r15"] {
        assert_eq!(result[format!("{rig}_rise_states")], "Running>Swimming");
        let rise = rows(&format!("{rig}_rise"));
        assert!(rise.iter().all(|r| r[5] == "Swimming"), "{rig}: {rise:?}");
        assert!(
            num(&format!("{rig}_rise_y")) > -6.0,
            "{rig} didn't float up"
        );
        assert!(num(&format!("{rig}_down_y")) < -9.0, "{rig} didn't dive");
        // Leaning while it strokes, upright again once it stops.
        let stop = rows(&format!("{rig}_stop"));
        let up = |r: &Vec<String>| r[4].parse::<f64>().unwrap();
        assert!(up(&stop[20]) < 0.5, "{rig}: {:?}", stop[20]);
        assert!(up(stop.last().unwrap()) > 0.99, "{rig}: {stop:?}");
        assert!(
            num(&format!("{rig}_jumphold_y")) > num(&format!("{rig}_rise_y")),
            "{rig}: Jump held rose no faster"
        );
    }
    assert_eq!(result["cam_down_movedir"], "0,-0.71,-0.71");
    assert!(num("cam_down_dy") < -5.0 && num("cam_up_dy") > 0.5);
}

/// A rig walking into and standing on a ragdoll, or a block shoving
/// through it, without the goldens: nothing is flung, whichever peer
/// simulates the ragdoll.
#[test]
fn a_rig_standing_on_a_ragdoll_flings_nothing() {
    let ours = conformance::run_some_in_sim(300.0, &["RagdollPush".to_owned()], None)
        .expect("RagdollPush runs in rbx_sim");
    let result = &ours["RagdollPush"];
    for pass in ["server", "player", "pusher"] {
        let num = |name: &str| result[format!("{pass}_{name}")].as_f64().unwrap();
        // A block teleported through a limb pushes it out at up to ~70
        // stud/s; a fling is hundreds and leaves it far away.
        assert!(num("fastest") < 100.0, "{pass}: {result:#}");
        assert!(num("farthest") < 15.0, "{pass}: {result:#}");
        assert!(num("walker_y").abs() < 10.0, "{pass}: {result:#}");
    }
}
