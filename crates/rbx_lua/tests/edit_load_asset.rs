//! `InsertService:LoadAsset` from the command bar refuses the models a
//! running game's does (`rbx_sim/tests/model_permissions.rs`), in the same
//! words. In a file of its own: the editor's asset source and owners are the
//! whole process's.

use std::sync::Arc;

use rbx_dom::WeakDom;
use rbx_lua::server::{AssetOwners, AssetSource, Creators};
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

const OWNER: u64 = 77;
/// Someone else's model, in the user's inventory.
const TAKEN: u64 = 104;

/// Has every model but 105, a mesh, and 106, which doesn't exist.
#[derive(Debug)]
struct Source;

impl AssetSource for Source {
    fn fetch(&self, id: u64) -> Result<Vec<u8>, String> {
        match id {
            105 => Ok(b"version 4.01\n\xff\xfe".to_vec()),
            106 => Err("HTTP 404 (Not Found)".to_owned()),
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

#[test]
fn load_asset_in_edit_refuses_other_peoples_models() {
    let cache = std::env::temp_dir().join(format!("rbx_lua_models_{}", std::process::id()));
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
    rbx_lua::set_asset_source(Arc::new(Source));
    rbx_lua::set_asset_owners(Arc::new(Owners), Some(cache.clone()));
    rbx_lua::set_model_reader(Arc::new(|bytes| {
        rbx_binary::deserialize(bytes).map_err(|e| e.to_string())
    }));

    rbx_net::set_forced(true);
    let mut runtime = Runtime::new(WeakDom::new(), ReflectionDatabase::embedded()).unwrap();
    let output = runtime.run(
        r#"
        local insert = game:GetService("InsertService")
        for id = 101, 107 do
            local ok, got = pcall(insert.LoadAsset, insert, id)
            print(id, ok, if ok then got:GetChildren()[1].Name else got)
        end
        "#,
    );
    rbx_net::set_forced(false);
    let _ = std::fs::remove_dir_all(&cache);

    assert_eq!(
        output.unwrap().lines(),
        [
            "101 true Loaded",
            "102 true Loaded",
            "103 false Requester does not have permission for Asset.",
            "104 true Loaded",
            "105 false Asset is not trusted for this place",
            "106 false Request asset was not found",
            "107 true Loaded",
        ]
    );
}
