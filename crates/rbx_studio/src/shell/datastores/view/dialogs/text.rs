//! The words of the confirm dialog: what each pending write says about
//! itself, kept apart from the drawing so tests can check them.

use rbx_cloud::StoreRef;

use crate::shell::datastores::json_tree;
use crate::shell::datastores::state::{Pending, Universe};

use super::super::common::time_label;

/// What the confirm dialog says about one pending write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::shell::datastores) struct ConfirmText {
    pub(in crate::shell::datastores) title: String,
    pub(in crate::shell::datastores) body: String,
    pub(in crate::shell::datastores) action: String,
    pub(in crate::shell::datastores) danger: bool,
    pub(in crate::shell::datastores) details: Vec<(&'static str, String)>,
}

fn in_store(at: &StoreRef) -> String {
    t!("datastores3-in-store", store = at.store, scope = at.scope)
}

fn save_title(creating: bool, key: &str) -> String {
    if creating {
        t!("datastores3-create-title", key = key)
    } else {
        t!("datastores3-save-title", key = key)
    }
}

fn save_action(creating: bool) -> String {
    if creating {
        t!("datastores3-create").to_string()
    } else {
        t!("datastores3-save").to_string()
    }
}

pub(in crate::shell::datastores) fn confirm_text(
    pending: &Pending,
    universe: &Universe,
) -> ConfirmText {
    let experience = match &universe.name {
        Some(name) => format!("{name} ({})", universe.id),
        None => t!("datastores3-universe-unnamed", id = universe.id),
    };
    let of = match &universe.name {
        Some(name) => t!("datastores3-of-named", name = name, id = universe.id),
        None => t!("datastores3-of-unnamed", id = universe.id),
    };
    let mut details: Vec<(&'static str, String)> =
        vec![(t!("datastores3-label-experience"), experience)];
    let store_rows = |label: &'static str, at: &StoreRef, key: &str| {
        vec![
            (label, at.store.clone()),
            (t!("datastores3-label-scope"), at.scope.clone()),
            (t!("datastores3-label-key"), key.to_string()),
        ]
    };
    let (title, body, action, danger) = match pending {
        Pending::SaveEntry {
            at,
            key,
            write,
            creating,
        } => {
            details.extend(store_rows(t!("datastores3-label-store"), at, key));
            details.push((
                t!("datastores3-label-value"),
                t!(
                    "datastores3-entry-value",
                    size = json_tree::size_label(rbx_cloud::value_bytes(&write.value)),
                    users = tn!(write.users.len(), "datastores3-user-ids"),
                    attributes = tn!(write.attributes.len(), "datastores3-attributes"),
                ),
            ));
            let body = if *creating {
                t!(
                    "datastores3-create-entry-body",
                    key = key,
                    store = in_store(at),
                    of = of
                )
            } else {
                t!(
                    "datastores3-save-entry-body",
                    key = key,
                    store = in_store(at),
                    of = of
                )
            };
            (
                save_title(*creating, key),
                body,
                save_action(*creating),
                false,
            )
        }
        Pending::DeleteEntry { at, key } => {
            details.extend(store_rows(t!("datastores3-label-store"), at, key));
            (
                t!("datastores3-delete-title", key = key),
                t!(
                    "datastores3-delete-entry-body",
                    key = key,
                    store = in_store(at),
                    of = of
                ),
                t!("datastores3-delete").to_string(),
                true,
            )
        }
        Pending::IncrementEntry { at, key, amount } => {
            details.extend(store_rows(t!("datastores3-label-store"), at, key));
            details.push((t!("datastores3-label-value"), format!("{amount:+}")));
            (
                t!("datastores3-increment-title", key = key, amount = amount),
                t!(
                    "datastores3-increment-body",
                    amount = amount,
                    key = key,
                    store = in_store(at),
                    of = of
                ),
                t!("datastores3-increment").to_string(),
                false,
            )
        }
        Pending::Rollback {
            at, key, revision, ..
        } => {
            let when = time_label(revision.revision_create_time.as_deref());
            details.extend(store_rows(t!("datastores3-label-store"), at, key));
            details.push((
                t!("datastores3-label-value"),
                t!("datastores3-version-from", when = when),
            ));
            (
                t!("datastores3-rollback-title", key = key),
                t!(
                    "datastores3-rollback-body",
                    store = in_store(at),
                    of = of,
                    when = when
                ),
                t!("datastores3-rollback").to_string(),
                false,
            )
        }
        Pending::SaveOrdered {
            at,
            key,
            value,
            creating,
        } => {
            details.extend(store_rows(t!("datastores3-label-ordered-store"), at, key));
            details.push((t!("datastores3-label-value"), value.to_string()));
            (
                save_title(*creating, key),
                t!(
                    "datastores3-save-ordered-body",
                    key = key,
                    value = value,
                    store = in_store(at),
                    of = of
                ),
                save_action(*creating),
                false,
            )
        }
        Pending::IncrementOrdered { at, key, amount } => {
            details.extend(store_rows(t!("datastores3-label-ordered-store"), at, key));
            details.push((t!("datastores3-label-value"), format!("{amount:+}")));
            (
                t!("datastores3-increment-title", key = key, amount = amount),
                t!(
                    "datastores3-increment-body",
                    amount = amount,
                    key = key,
                    store = in_store(at),
                    of = of
                ),
                t!("datastores3-increment").to_string(),
                false,
            )
        }
        Pending::DeleteOrdered { at, key } => {
            details.extend(store_rows(t!("datastores3-label-ordered-store"), at, key));
            (
                t!("datastores3-delete-title", key = key),
                t!(
                    "datastores3-delete-ordered-body",
                    key = key,
                    store = in_store(at),
                    of = of
                ),
                t!("datastores3-delete").to_string(),
                true,
            )
        }
        Pending::SaveMapItem {
            map,
            key,
            write,
            creating,
        } => {
            details.push((t!("datastores3-label-map"), map.clone()));
            details.push((t!("datastores3-label-key"), key.clone()));
            details.push((
                t!("datastores3-label-value"),
                json_tree::size_label(rbx_cloud::value_bytes(&write.value)),
            ));
            details.push((
                t!("datastores3-label-expires"),
                t!("datastores3-seconds-short", seconds = write.ttl_seconds),
            ));
            (
                save_title(*creating, key),
                t!("datastores3-save-map-body", key = key, map = map, of = of),
                save_action(*creating),
                false,
            )
        }
        Pending::DeleteMapItem { map, key } => {
            details.push((t!("datastores3-label-map"), map.clone()));
            details.push((t!("datastores3-label-key"), key.clone()));
            (
                t!("datastores3-delete-title", key = key),
                t!("datastores3-delete-map-body", key = key, map = map, of = of),
                t!("datastores3-delete").to_string(),
                true,
            )
        }
        Pending::AddQueueItem {
            queue,
            data,
            priority,
            ttl_seconds,
        } => {
            details.push((t!("datastores3-label-queue"), queue.clone()));
            details.push((
                t!("datastores3-label-value"),
                t!(
                    "datastores3-add-value",
                    size = json_tree::size_label(rbx_cloud::value_bytes(data)),
                    priority = priority,
                    seconds = ttl_seconds
                ),
            ));
            (
                t!("datastores3-add-title", queue = queue),
                t!("datastores3-add-body", queue = queue, of = of),
                t!("datastores3-add").to_string(),
                false,
            )
        }
        Pending::ReadQueue {
            queue,
            count,
            invisibility_seconds,
        } => {
            details.push((t!("datastores3-label-queue"), queue.clone()));
            details.push((
                t!("datastores3-label-value"),
                tn!(
                    *count as usize,
                    "datastores3-read-value",
                    seconds = invisibility_seconds
                ),
            ));
            (
                tn!(*count as usize, "datastores3-read-title", queue = queue),
                t!(
                    "datastores3-read-body",
                    seconds = invisibility_seconds,
                    of = of
                ),
                t!("datastores3-read").to_string(),
                false,
            )
        }
        Pending::DiscardQueue { queue, count, .. } => {
            details.push((t!("datastores3-label-queue"), queue.clone()));
            (
                tn!(*count, "datastores3-discard-title"),
                t!("datastores3-discard-body", queue = queue, of = of),
                t!("datastores3-discard").to_string(),
                true,
            )
        }
    };
    ConfirmText {
        title,
        body,
        action,
        danger,
        details,
    }
}
