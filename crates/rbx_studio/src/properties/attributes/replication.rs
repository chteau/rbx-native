//! What a Server Authority game drops of an instance's own attributes.
//! Creator-docs `projects/server-authority` puts limits on attributes (64,
//! names and string values of at most 50 characters); measured in a live
//! game (the PredictedAttributes golden, `rbx_sim::authored_attributes`),
//! the place's own attributes on every instance lose those with long text,
//! those past 1024 bytes and then all but the last 63. They still work in
//! the editor and in a normal game.

use std::collections::BTreeMap;

use rbx_dom::{Variant, WeakDom};
use rbx_sim::Dropped;

const SERVER: u32 = 0;

/// The note shown under the Attributes section on a Server Authority place.
pub(crate) const LIMITS_HELP: &str = key!("core-attributes-limits-help");

/// Whether the place's `Workspace.AuthorityMode` is `Server`.
pub(crate) fn is_server_authority(dom: &WeakDom) -> bool {
    dom.root_refs()
        .iter()
        .filter_map(|&root| dom.get(root))
        .find(|instance| instance.class() == "Workspace")
        .and_then(|workspace| workspace.properties().get("AuthorityMode"))
        .is_some_and(|mode| *mode == Variant::Enum(SERVER))
}

/// Why each attribute of the instance's `AttributesSerialize` blob is
/// dropped; one that is kept is absent.
pub(crate) fn unreplicated(blob: Option<&Variant>) -> BTreeMap<String, &'static str> {
    blob.and_then(rbx_sim::authored_attributes)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, dropped)| {
            let reason = match dropped? {
                Dropped::Count => t!("properties2-replication-count"),
                Dropped::Payload => t!("properties2-replication-payload"),
                Dropped::Name => t!("properties2-replication-name"),
                Dropped::Value => t!("properties2-replication-value"),
            };
            Some((name, reason))
        })
        .collect()
}

#[cfg(test)]
mod tests;
