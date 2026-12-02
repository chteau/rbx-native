//! `perm_test <universe> <user> list|edit|play|remove`
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (u, user): (u64, u64) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let c = rbx_cloud::keyring::stored_session().expect("no sign-in");
    match a[3].as_str() {
        "edit" => rbx_cloud::set_access(&c, u, user, rbx_cloud::Access::Edit).unwrap(),
        "play" => rbx_cloud::set_access(&c, u, user, rbx_cloud::Access::Play).unwrap(),
        "remove" => rbx_cloud::revoke_access(&c, u, user).unwrap(),
        _ => {}
    }
    println!("{:?}", rbx_cloud::collaborators(&c, u).unwrap());
}
