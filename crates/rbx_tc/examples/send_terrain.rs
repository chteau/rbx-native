//! `send_terrain <universe>`: joins, adds a 20-voxel block of grass to the Terrain, pushes it (CLEAR=1 empties the terrain instead).
use rbx_dom::{Variant, WeakDom};
use rbx_tc::replica::Replica;
use rbx_terrain::{Cell, Material, VoxelGrid};

fn main() {
    let u: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let cookie = rbx_cloud::keyring::stored_session().expect("sign-in");
    let place = rbx_cloud::universe_root_place(&cookie, u).unwrap();
    let mut rep = Replica::connect(
        cookie.clone(),
        place,
        rbx_tc::builds::Builds::compiled().attempts(None),
    );
    let mut dom = WeakDom::new();
    while !rep.is_ready() {
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(rep.poll(&mut dom).closed.is_none());
    }
    let (mut st, mut me, mut tr) = (dom.root_refs().to_vec(), None, None);
    while let Some(r) = st.pop() {
        let i = dom.get(r).unwrap();
        if i.class() == "Player"
            && matches!(
                i.properties().get("UserId"),
                Some(Variant::Int64(925308243)) | Some(Variant::Int32(925308243))
            )
        {
            me = Some(r)
        }
        if i.class() == "Terrain" {
            tr = Some(r)
        }
        st.extend_from_slice(i.children());
    }
    rep.set_focus(me.expect("no own Player"), tr.unwrap());
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        rep.poll(&mut dom);
    }
    let mut stack = dom.root_refs().to_vec();
    let mut terrain = None;
    while let Some(r) = stack.pop() {
        let i = dom.get(r).unwrap();
        if i.class() == "Terrain" {
            terrain = Some(r);
            break;
        }
        stack.extend_from_slice(i.children());
    }
    let mut grid = VoxelGrid::new();
    let clear = std::env::var_os("CLEAR").is_some();
    for x in 0..if clear { 0 } else { 20 } {
        for y in -8..0 {
            for z in 0..20 {
                grid.set([x, y, z], Cell::new(Material::Grass, rbx_terrain::FULL, 0))
            }
        }
    }
    let raw = rbx_terrain::smooth_grid::encode(&grid);
    dom.set_property(
        terrain.expect("no Terrain"),
        "SmoothGrid",
        Variant::Unknown {
            type_id: 1,
            raw: raw.into(),
        },
    )
    .unwrap();
    println!("notes {:?}", rep.push(&dom));
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let p = rep.poll(&mut dom);
        if let Some(c) = p.closed {
            println!("closed {c}");
            return;
        }
    }
    println!("sent; still connected");
}
