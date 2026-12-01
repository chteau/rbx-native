//! Which Open Cloud permissions the editor asks an API key for, and which of
//! them a given key actually holds, what the setup wizard shows as a
//! pass/fail list.
//!
//! Scope strings are the `x-roblox-scopes` names in `Roblox/creator-docs`'
//! `reference/cloud/openapi.json`, not guessed. Introspection reports them
//! split in two (`universe-places:write` comes back as name
//! `universe-places`, operation `write`), which [`check`] undoes.

use crate::introspect::KeyInfo;
use crate::universes::Owner;

/// Where a key is created: the Creator Dashboard's API Keys tab.
pub const DASHBOARD_API_KEYS_URL: &str =
    "https://create.roblox.com/dashboard/credentials?activeTab=ApiKeysTab";

/// One permission the editor can use, and what for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permission {
    /// `name:operation`, exactly as the Dashboard's operation picker and the
    /// OpenAPI spec spell it.
    pub scope: &'static str,
    /// The editor feature that stops working without it, the wizard's row
    /// label.
    pub feature: &'static str,
    /// Whether the editor's core loop (open a place from Roblox, save it
    /// back) needs it. Everything else only switches one feature off.
    pub required: bool,
}

const fn required(scope: &'static str, feature: &'static str) -> Permission {
    Permission {
        scope,
        feature,
        required: true,
    }
}

const fn optional(scope: &'static str, feature: &'static str) -> Permission {
    Permission {
        scope,
        feature,
        required: false,
    }
}

/// Everything the editor can use, required first.
pub const PERMISSIONS: &[Permission] = &[
    required("universe-places:write", "Save and publish places"),
    // The keyed asset-delivery endpoint (`apis.roblox.com/asset-delivery-api`)
    // `Client::asset` falls back to for a private place, or for an avatar's
    // clothing and heads that the anonymous route refuses. Roblox's public
    // reference does not list that route; the scope name is the one the
    // key dashboard offers for it.
    required(
        "legacy-asset:manage",
        "Open private places; download avatar clothing and heads",
    ),
    // The Inventory API's CREATED_PLACE listing: the one way an unrestricted
    // key reaches the owner's private experiences, so without it My Games
    // silently misses them. Required, unlike the optional scopes below,
    // each of which only switches one feature on (Version History) or
    // one this editor doesn't have yet.
    required(
        "user.inventory-item:read",
        "List private experiences on Home",
    ),
    optional("universe.place:read", "Version history"),
    optional("universe.place:write", "Place settings and version notes"),
    optional("universe:write", "Game settings"),
    optional("universe.thumbnail:read", "Game settings thumbnails"),
    optional("legacy-group:manage", "Group experiences on Home"),
    optional("legacy-universe:manage", "Update planning: swap the icon"),
    optional("game-pass:read", "View game passes"),
    optional("game-pass:write", "Edit game passes"),
    optional("developer-product:read", "View developer products"),
    optional("developer-product:write", "Edit developer products"),
    optional("universe-datastores.control:list", "List data stores"),
    optional("universe-datastores.objects:list", "Browse data store keys"),
    optional(
        "universe-datastores.objects:read",
        "Read data store entries",
    ),
    optional(
        "universe-datastores.objects:create",
        "Create data store entries",
    ),
    optional(
        "universe-datastores.objects:update",
        "Update data store entries",
    ),
    optional(
        "universe-datastores.objects:delete",
        "Delete data store entries",
    ),
    optional(
        "universe.ordered-data-store.scope.entry:read",
        "Read ordered data stores",
    ),
    optional(
        "universe.ordered-data-store.scope.entry:write",
        "Edit ordered data stores",
    ),
    optional(
        "universe-datastores.versions:list",
        "Data store version history",
    ),
    optional(
        "memory-store.sorted-map:read",
        "Read memory store sorted maps",
    ),
    optional(
        "memory-store.sorted-map:write",
        "Edit memory store sorted maps",
    ),
    optional("memory-store.queue:add", "Add to memory store queues"),
    optional("memory-store.queue:dequeue", "Read memory store queues"),
    optional(
        "memory-store.queue:discard",
        "Discard memory store queue items",
    ),
    optional(
        "universe.place.luau-execution-session:read",
        "Read cloud Luau results",
    ),
    optional(
        "universe.place.luau-execution-session:write",
        "Run Luau in the cloud",
    ),
    optional("asset:read", "Read uploaded meshes and images"),
    optional("asset:write", "Upload meshes and images"),
    optional(
        "universe-messaging-service:publish",
        "Publish to MessagingService",
    ),
];

/// Whether a key holds one [`Permission`], and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grant {
    Missing,
    /// Every experience the key's owner can edit, including future ones.
    Everywhere,
    /// Restricted to these universes only.
    Universes(Vec<u64>),
}

impl Grant {
    pub fn granted(&self) -> bool {
        !matches!(self, Grant::Missing)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeCheck {
    pub permission: Permission,
    pub grant: Grant,
}

/// The whole report the wizard shows for a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyReport {
    /// `false` for a disabled or expired key: nothing below works then,
    /// whatever it says.
    pub usable: bool,
    pub checks: Vec<ScopeCheck>,
}

impl KeyReport {
    /// Whether every required permission is granted on a usable key.
    pub fn ready(&self) -> bool {
        self.usable
            && self
                .checks
                .iter()
                .all(|c| !c.permission.required || c.grant.granted())
    }
}

/// Checks `info` against every [`PERMISSIONS`] entry.
pub fn check(info: &KeyInfo) -> KeyReport {
    let checks = PERMISSIONS
        .iter()
        .map(|&permission| ScopeCheck {
            permission,
            grant: grant(info, permission.scope),
        })
        .collect();
    KeyReport {
        usable: info.enabled && !info.expired,
        checks,
    }
}

/// How `info` holds `scope` (`name:operation`).
pub fn grant(info: &KeyInfo, scope: &str) -> Grant {
    let (name, operation) = scope.rsplit_once(':').unwrap_or((scope, ""));
    info.scopes
        .iter()
        .find(|s| s.name == name && s.operations.iter().any(|o| o == operation))
        .map_or(Grant::Missing, |s| {
            // `"*"` fails to parse and is dropped by introspect, so an
            // unrestricted scope and a scope that cannot be restricted both
            // arrive with no ids.
            if s.universe_ids.is_empty() {
                Grant::Everywhere
            } else {
                Grant::Universes(s.universe_ids.clone())
            }
        })
}

/// Why Roblox answered 401/403 to a call on `universe_id` that needs
/// `scope`, from the key's introspection and the experience's owner (when
/// it could be read). A key can hold the scope and still be refused: it is
/// limited to other experiences, or the experience is a group's and the
/// key was made on a personal account.
pub fn explain_refusal(
    info: &KeyInfo,
    owner: Option<&Owner>,
    universe_id: u64,
    scope: &str,
) -> String {
    if !info.enabled || info.expired {
        return "This API key is disabled or expired. Turn it back on or make a new one on the \
                Creator Dashboard."
            .to_owned();
    }
    match grant(info, scope) {
        Grant::Missing => format!(
            "This API key doesn't have the {scope} permission. Add it to the key on the Creator \
             Dashboard."
        ),
        Grant::Universes(ids) if !ids.contains(&universe_id) => format!(
            "This API key has {scope}, but only for {} other experience{}, not this one \
             ({universe_id}). On the Creator Dashboard, add this experience to that permission.",
            ids.len(),
            if ids.len() == 1 { "" } else { "s" },
        ),
        _ => match owner {
            Some(Owner::Group(group)) => format!(
                "This API key has {scope} for this experience, but the experience belongs to \
                 group {group}. A key made on your own account can't change a group's \
                 experience: make the key under the group (Creator Dashboard, switch to the \
                 group, API Keys)."
            ),
            _ => format!(
                "This API key has {scope} for this experience, but Roblox still refused. Check \
                 the key's accepted IP addresses, and that your account can edit this \
                 experience."
            ),
        },
    }
}

impl crate::client::Client {
    /// [`explain_refusal`] for this client's key when `err` is a 401/403;
    /// `None` for any other failure, or when the key can't be introspected.
    pub fn refusal_reason(
        &self,
        err: &crate::error::CloudError,
        universe_id: u64,
        scope: &str,
    ) -> Option<String> {
        use crate::error::CloudError::{Http, Refused};
        if !matches!(
            err,
            Http {
                status: 401 | 403,
                ..
            } | Refused {
                status: 401 | 403,
                ..
            }
        ) {
            return None;
        }
        let info = self.introspect().ok()?;
        let owner = self.universe(universe_id).ok().map(|u| u.owner);
        Some(explain_refusal(&info, owner.as_ref(), universe_id, scope))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::introspect::Scope;

    fn info(scopes: Vec<Scope>) -> KeyInfo {
        KeyInfo {
            name: "k".into(),
            authorized_user_id: 1,
            scopes,
            enabled: true,
            expired: false,
            expiration_time_utc: String::new(),
        }
    }

    fn scope(name: &str, ops: &[&str], universes: &[u64]) -> Scope {
        Scope {
            name: name.into(),
            operations: ops.iter().map(|s| s.to_string()).collect(),
            universe_ids: universes.to_vec(),
        }
    }

    fn grant(report: &KeyReport, scope: &str) -> Grant {
        report
            .checks
            .iter()
            .find(|c| c.permission.scope == scope)
            .unwrap()
            .grant
            .clone()
    }

    #[test]
    fn every_scope_is_name_colon_operation_and_listed_once() {
        for (i, p) in PERMISSIONS.iter().enumerate() {
            assert!(p.scope.rsplit_once(':').is_some(), "{}", p.scope);
            assert!(
                !PERMISSIONS[..i].iter().any(|q| q.scope == p.scope),
                "{}",
                p.scope
            );
        }
    }

    #[test]
    fn the_real_test_keys_scopes_pass_and_fail_where_they_should() {
        // The live key's introspection (2026-09-25), `"*"` already dropped.
        let report = check(&info(vec![
            scope("group", &["read"], &[]),
            scope("legacy-asset", &["manage"], &[]),
            scope("universe-places", &["write"], &[]),
            scope("universe.thumbnail", &["read"], &[]),
        ]));
        // Without the Inventory scope, private games can't be listed.
        assert!(!report.ready());
        assert_eq!(grant(&report, "universe-places:write"), Grant::Everywhere);
        assert_eq!(grant(&report, "legacy-asset:manage"), Grant::Everywhere);
        assert_eq!(grant(&report, "universe.thumbnail:read"), Grant::Everywhere);
        assert_eq!(grant(&report, "game-pass:read"), Grant::Missing);
    }

    #[test]
    fn a_restricted_scope_reports_its_universes_and_operations_must_match() {
        let report = check(&info(vec![
            scope("universe-places", &["write"], &[42]),
            scope("game-pass", &["read"], &[]),
        ]));
        assert_eq!(
            grant(&report, "universe-places:write"),
            Grant::Universes(vec![42])
        );
        assert_eq!(grant(&report, "game-pass:write"), Grant::Missing);
        // legacy-asset:manage is required and absent.
        assert!(!report.ready());
    }

    #[test]
    fn datastore_key_reports_versions_granted_and_memory_store_missing() {
        let report = check(&info(vec![
            scope(
                "universe-datastores.objects",
                &["create", "delete", "list", "read", "update"],
                &[],
            ),
            scope("universe-datastores.versions", &["list", "read"], &[]),
        ]));
        assert_eq!(
            grant(&report, "universe-datastores.versions:list"),
            Grant::Everywhere
        );
        assert_eq!(
            grant(&report, "memory-store.sorted-map:read"),
            Grant::Missing
        );
        assert_eq!(grant(&report, "memory-store.queue:add"), Grant::Missing);
    }

    #[test]
    fn a_universe_restricted_datastore_scope_yields_universes() {
        let raw: crate::introspect::ScopeRaw = serde_json::from_str(
            r#"{"name":"universe-datastores.versions","operations":["list"],"universeDatastores":[{"universeId":"9"}]}"#,
        )
        .unwrap();
        let report = check(&info(vec![raw.into()]));
        assert_eq!(
            grant(&report, "universe-datastores.versions:list"),
            Grant::Universes(vec![9])
        );
    }

    #[test]
    fn an_expired_key_is_never_ready() {
        let mut key = info(vec![
            scope("universe-places", &["write"], &[]),
            scope("legacy-asset", &["manage"], &[]),
            scope("user.inventory-item", &["read"], &[]),
        ]);
        assert!(check(&key).ready());
        key.expired = true;
        assert!(!check(&key).ready());
    }

    fn key(scopes: Vec<Scope>) -> KeyInfo {
        KeyInfo {
            name: "k".into(),
            authorized_user_id: 1,
            scopes,
            enabled: true,
            expired: false,
            expiration_time_utc: String::new(),
        }
    }

    fn universe_write(ids: Vec<u64>) -> Scope {
        Scope {
            name: "universe".into(),
            operations: vec!["write".into()],
            universe_ids: ids,
        }
    }

    #[test]
    fn a_refusal_names_what_the_key_is_actually_missing() {
        let say = |info: &KeyInfo, owner| explain_refusal(info, owner, 7, "universe:write");
        assert!(say(&key(vec![]), None).contains("doesn't have the universe:write"));
        let elsewhere = say(&key(vec![universe_write(vec![1, 2])]), None);
        assert!(elsewhere.contains("only for 2 other experiences, not this one (7)"));
        let group = say(&key(vec![universe_write(vec![])]), Some(&Owner::Group(9)));
        assert!(group.contains("belongs to group 9"));
        let here = say(&key(vec![universe_write(vec![7])]), Some(&Owner::User(1)));
        assert!(here.contains("still refused"));
        let mut off = key(vec![universe_write(vec![])]);
        off.expired = true;
        assert!(say(&off, None).contains("disabled or expired"));
    }
}
