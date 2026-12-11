//! `terrain_seed <universe id>`: joins, lays the saved place's terrain under the session's, prints sizes.
use rbx_dom::{Variant, WeakDom};
use rbx_tc::replica::Replica;

fn grid(dom: &WeakDom) -> Option<Vec<u8>> {
    let mut stack = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let i = dom.get(r)?;
        if i.class() == "Terrain" {
            return match i.properties().get("SmoothGrid") {
                Some(Variant::Unknown { raw, .. }) => Some(raw.clone()),
                _ => None,
            };
        }
        stack.extend_from_slice(i.children());
    }
    None
}

fn main() {
    let u: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let cookie = rbx_cloud::keyring::stored_session().expect("sign-in");
    let place = rbx_cloud::universe_root_place(&cookie, u).unwrap();
    let mut rep = Replica::connect(
        cookie.expose_secret().to_string(),
        place,
        rbx_tc::builds::Builds::compiled().attempts(None),
    );
    let mut dom = WeakDom::new();
    while !rep.is_ready() {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let p = rep.poll(&mut dom);
        assert!(p.closed.is_none(), "{:?}", p.closed);
    }
    println!(
        "joined; live terrain grid: {:?}",
        grid(&dom).map(|g| g.len())
    );
    let bytes = rbx_cloud::Client::new(rbx_cloud::ApiKey::from_env_or_config())
        .download_place_as(&cookie, place)
        .unwrap();
    let (saved, _) = rbx_binary::deserialize_with_names(&bytes).unwrap();
    let raw = grid(&saved);
    println!("saved terrain grid: {:?}", raw.as_ref().map(|g| g.len()));
    if let Some(raw) = raw {
        let g = rbx_terrain::smooth_grid::decode(&raw).unwrap();
        println!(
            "saved bounds {:?}; floor {:?}; mud ball {:?}; air ball {:?}",
            g.bounds(),
            g.get([0, -1, 0]).material,
            g.get([100, 7, 100]).material,
            g.get([-100, 1, -100]).material
        );
        rep.seed_terrain(&mut dom, &raw);
        println!("after seed: {:?}", grid(&dom).map(|g| g.len()));
    }
}
