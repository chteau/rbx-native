use super::{listing, matching_places, opening, Listing};

fn mocked_places() -> Listing {
    let universe = rbx_cloud::Universe {
        display_name: "Game".into(),
        description: String::new(),
        visibility: rbx_cloud::Visibility::Private,
        owner: rbx_cloud::Owner::User(1),
        root_place_id: 20,
    };
    let places = [(10, "Lobby test"), (20, "Main"), (30, "Arena")]
        .map(|(id, name)| rbx_cloud::PlaceSummary {
            id,
            name: name.into(),
        })
        .to_vec();
    listing(7, universe, places)
}

#[::core::prelude::v1::test]
fn places_list_the_start_place_first_and_marked() {
    let listing = mocked_places();
    let ids: Vec<u64> = listing.rows.iter().map(|row| row.id).collect();
    assert_eq!(ids, [20, 10, 30]);
    let starts: Vec<bool> = listing.rows.iter().map(|row| row.start).collect();
    assert_eq!(starts, [true, false, false]);
    assert_eq!(listing.experience.universe_id, 7);
    assert_eq!(listing.experience.root_place_id, 20);
    assert_eq!(listing.experience.name, "Game");
}

#[::core::prelude::v1::test]
fn places_filter_by_name_or_id() {
    let listing = mocked_places();
    let names = |query: &str| -> Vec<String> {
        matching_places(&listing.rows, query)
            .into_iter()
            .map(|row| row.name.clone())
            .collect()
    };
    assert_eq!(names(""), ["Main", "Lobby test", "Arena"]);
    assert_eq!(names("ARENA"), ["Arena"]);
    assert_eq!(names("10"), ["Lobby test"]);
    assert!(names("nothing").is_empty());
}

#[::core::prelude::v1::test]
fn opening_a_place_aims_the_experience_at_it() {
    let listing = mocked_places();
    let target = opening(&listing.experience, 30);
    assert_eq!(target.root_place_id, 30);
    assert_eq!(target.universe_id, 7);
    assert_eq!(target.name, "Game");
    assert_eq!(listing.experience.root_place_id, 20);
}
