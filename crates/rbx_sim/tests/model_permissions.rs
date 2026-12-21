//! `InsertService:LoadAsset` refuses the models Studio refuses, in its
//! words: ones made by someone who isn't the place's owner nor Roblox and
//! that aren't in the user's inventory, however public they are. One test:
//! the offline switch is the whole process's.

use std::sync::Arc;

use rbx_assets::FetchError;
use rbx_dom::{Variant, WeakDom};
use rbx_lua::server::{AssetOwners, Creators, Services};
use rbx_sim::{conformance, Session};

const OWNER: u64 = 77;
/// Someone else's model, in the user's inventory.
const TAKEN: u64 = 104;

/// Has every model but 105, a mesh, and 106, which doesn't exist.
struct Fetcher;

impl rbx_assets::AssetFetcher for Fetcher {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, FetchError> {
        match id {
            105 => Ok(b"version 4.01\n\xff\xfe".to_vec()),
            106 => Err(FetchError::NotFound(id)),
            _ => {
                let mut dom = WeakDom::new();
                dom.new_instance("Part", "Loaded", None);
                Ok(rbx_binary::serialize(&dom).unwrap())
            }
        }
    }
}

#[derive(Debug)]
struct Owners;

impl AssetOwners for Owners {
    fn owners(&self, _universe: u64) -> Result<Creators, String> {
        Ok(Creators {
            users: vec![OWNER],
            groups: vec![9],
        })
    }

    fn owns(&self, id: u64) -> Option<bool> {
        Some(id == TAKEN)
    }
}

const SCRIPT: &str = r#"
local insert = game:GetService("InsertService")
for id = 101, 107 do
	local ok, got = pcall(insert.LoadAsset, insert, id)
	print(id, ok, if ok then got:GetChildren()[1].Name else got)
end
print("done")
"#;

#[test]
fn load_asset_refuses_other_peoples_models() {
    let cache = std::env::temp_dir().join(format!("rbx_sim_models_{}", std::process::id()));
    std::env::set_var("XDG_CACHE_HOME", cache.join("assets"));
    let info = cache.join("product-info");
    std::fs::create_dir_all(&info).unwrap();
    for (id, creator, kind) in [
        (101, OWNER, "User"),
        (102, 1, "User"),
        (103, 5, "User"),
        (TAKEN, 5, "User"),
        (105, 1, "User"),
        (106, 1, "User"),
        (107, 9, "Group"),
    ] {
        let answer =
            format!(r#"{{"Creator":{{"CreatorTargetId":{creator},"CreatorType":"{kind}"}}}}"#);
        std::fs::write(info.join(format!("Asset-{id}.json")), answer).unwrap();
    }
    let mut dom = conformance::bare_place();
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(SCRIPT.into()));
    dom.take_changes();

    rbx_net::set_forced(true);
    let mut session = Session::new(dom).unwrap();
    session.set_fetcher(Arc::new(Fetcher));
    session.set_services(Services {
        cache_dir: Some(cache.clone()),
        asset_owners: Some(Arc::new(Owners)),
        ..Default::default()
    });
    session.start();
    let mut lines = Vec::new();
    // The downloads run on worker threads: wait on what's printed, not on a
    // number of frames.
    for _ in 0..20_000 {
        session.step();
        for (_, output) in session.take_output() {
            lines.extend(output.lines().to_vec());
        }
        if lines.iter().any(|l| l == "done") {
            break;
        }
    }
    rbx_net::set_forced(false);
    let _ = std::fs::remove_dir_all(&cache);

    assert_eq!(
        lines,
        [
            "101 true Loaded",
            "102 true Loaded",
            "103 false Requester does not have permission for Asset.",
            "104 true Loaded",
            "105 false Asset is not trusted for this place",
            "106 false Request asset was not found",
            "107 true Loaded",
            "done",
        ]
    );
}
