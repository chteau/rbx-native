//! rbx_sim against the goldens recorded from real Roblox. A test whose
//! golden names a `known_gap` is reported, not failed; an unrecorded one
//! is skipped, and so is a field named in the golden's `known_gaps`, and a
//! test whose Roblox assets aren't in the asset cache (a fresh CI machine).

use rbx_sim::conformance::{self, TESTS};

#[test]
fn matches_the_recorded_goldens() {
    let ours = conformance::run_in_sim(2400.0).expect("the suite runs in rbx_sim");
    let mut failures = Vec::new();
    for test in TESTS {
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
