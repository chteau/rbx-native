//! Who made each asset, asked for in the background, fifty at a time, and
//! kept for the session. Signed out, everything stays "unknown" and the
//! dock says how to change that.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::*;
use rbx_assets::{beside, AssetCache, AssetRef};
use rbx_cloud::{is_roblox, AssetPresence, Client, CloudError, ExportRights, Group, Made, Owner};

use super::facts::{Account, Size};
use super::filter::Folder;
use super::{AssetManager, Shell};

/// How many assets one round asks about.
const ROUND: usize = 50;

#[derive(Default)]
pub(super) struct Asking {
    busy: bool,
    /// Counts refreshes, so an answer from before one is dropped.
    generation: u64,
    /// Whose uploads an export may carry; `Some(None)` when the game is
    /// somebody else's.
    rights: Option<Option<Arc<ExportRights>>>,
    /// The groups whose uploads the user can look at.
    pub(super) groups: Vec<Group>,
    /// Ids whose presence got no answer; not asked again until a refresh.
    silent: HashSet<u64>,
}

/// What one round learned.
enum Answer {
    Made {
        rights: Option<Arc<ExportRights>>,
        groups: Option<Vec<Group>>,
        made: HashMap<u64, Option<Made>>,
        covers: Vec<(Owner, bool)>,
        makers: Vec<(Owner, String)>,
    },
    Presence(Vec<(u64, Option<AssetPresence>)>),
    SignedOut,
    Failed(String),
}

/// What the next round is about.
#[derive(Debug, PartialEq, Eq)]
enum Round {
    Makers(Vec<u64>),
    Presence(Vec<u64>),
}

impl Asking {
    /// Whom the experience belongs to, once that is known.
    pub(super) fn owner(&self) -> Option<Owner> {
        Some(self.rights.as_ref()?.as_ref()?.owner())
    }
}

impl AssetManager {
    /// The next thing to ask, if anything is left.
    fn next_round(&self) -> Option<Round> {
        let place = self.index.iter().filter_map(|asset| asset.id());
        let facts = &self.facts;
        let signed_out = facts.account == Account::SignedOut;
        if !signed_out {
            let shelves = self
                .shelves
                .values()
                .flat_map(|shelf| shelf.assets.iter().filter_map(|asset| asset.id()));
            let unasked: Vec<u64> = place
                .clone()
                .chain(shelves)
                .filter(|id| !facts.made.contains_key(id))
                .take(ROUND)
                .collect();
            if !unasked.is_empty() {
                return Some(Round::Makers(unasked));
            }
        }
        // Nobody answers for an asset that is gone, nor for one that is
        // private: a second question tells which. Signed out there was no
        // first one, so every id would need it, and that waits until the
        // folder it is for is open.
        let doubtful = place
            .filter(|id| match signed_out {
                true => self.folder == Folder::Missing,
                false => facts.made.get(id) == Some(&None),
            })
            .filter(|id| !facts.presence.contains_key(id) && !self.makers.silent.contains(id));
        let doubtful: Vec<u64> = doubtful.take(ROUND).collect();
        (!doubtful.is_empty()).then_some(Round::Presence(doubtful))
    }

    /// How many of the place's ids were checked for the Missing folder, and
    /// out of how many, while that is still going on.
    pub(super) fn checking(&self) -> Option<(usize, usize)> {
        if !self.makers.busy {
            return None;
        }
        let ids = || self.index.iter().filter_map(|asset| asset.id());
        let known = ids()
            .filter(|id| {
                self.facts.presence.contains_key(id)
                    || self.makers.silent.contains(id)
                    || matches!(self.facts.made.get(id), Some(Some(_)))
            })
            .count();
        Some((known, ids().count()))
    }

    fn learn(&mut self, answer: Answer) {
        let facts = &mut self.facts;
        match answer {
            Answer::Made {
                rights,
                groups,
                made,
                covers,
                makers,
            } => {
                facts.account = match rights {
                    Some(_) => Account::Ready,
                    None => Account::NotTheirs,
                };
                self.makers.rights = Some(rights);
                self.makers.groups = groups.unwrap_or(std::mem::take(&mut self.makers.groups));
                facts.made.extend(made);
                facts.covers.extend(covers);
                facts.makers.extend(makers);
            }
            Answer::Presence(answers) => {
                for (id, presence) in answers {
                    match presence {
                        Some(presence) => {
                            facts.presence.insert(id, presence);
                        }
                        None => {
                            self.makers.silent.insert(id);
                        }
                    }
                }
            }
            Answer::SignedOut => facts.account = Account::SignedOut,
            Answer::Failed(why) => facts.account = Account::Failed(why),
        }
        facts.changed();
    }
}

/// Asks who made `ids`; blocking. `rights` is what an earlier round found.
fn ask_makers(
    ids: &[u64],
    universe: u64,
    rights: Option<Option<Arc<ExportRights>>>,
    known: &HashSet<Owner>,
) -> Answer {
    let client = Client::signed_in();
    if !client.is_signed_in() {
        return Answer::SignedOut;
    }
    let first = rights.is_none();
    let rights = match rights {
        Some(rights) => rights,
        None => match client.export_rights(universe) {
            Ok(rights) => Some(Arc::new(rights)),
            // Its word for a game that belongs to somebody else.
            Err(CloudError::UnexpectedShape(_)) => None,
            Err(err) => return Answer::Failed(err.to_string()),
        },
    };
    let found = match client.assets_made(ids) {
        Ok(found) => found,
        Err(err) => return Answer::Failed(err.to_string()),
    };
    let owners: HashSet<Owner> = found
        .values()
        .map(|made| made.by)
        .filter(|by| !is_roblox(*by) && !known.contains(by))
        .collect();
    let covers = rights.as_ref().map_or(Vec::new(), |rights| {
        owners
            .iter()
            .filter_map(|&by| Some((by, rights.cover(&client, by).ok()?)))
            .collect()
    });
    let makers = owners
        .iter()
        .filter_map(|&by| {
            let name = match by {
                Owner::User(id) => client.user_names(id).map(|(name, _)| name),
                Owner::Group(id) => client.group_name(id),
            };
            Some((by, name.ok()?))
        })
        .collect();
    let mut made: HashMap<u64, Option<Made>> = ids.iter().map(|&id| (id, None)).collect();
    made.extend(found.into_iter().map(|(id, found)| (id, Some(found))));
    Answer::Made {
        rights,
        groups: first.then(|| client.manageable_groups().unwrap_or_default()),
        made,
        covers,
        makers,
    }
}

fn ask_presence(ids: Vec<u64>) -> Answer {
    // Anonymous, so it answers signed out too.
    let answers = Client::signed_in().asset_presences(&ids);
    Answer::Presence(ids.into_iter().zip(answers).collect())
}

impl Shell {
    /// Asks the next round of questions, and the one after it, until there
    /// are none left.
    pub(super) fn ask_makers(&mut self, cx: &mut Context<Self>) {
        let universe = crate::home::link_of(&self.path).map_or(0, |link| link.universe_id);
        let manager = &mut self.asset_manager;
        if manager.makers.busy || matches!(manager.facts.account, Account::Failed(_)) {
            return;
        }
        if crate::offline::blocked() {
            if manager.facts.account == Account::Unasked {
                manager.facts.account = Account::Offline;
                manager.facts.changed();
            }
            return;
        }
        let Some(round) = manager.next_round() else {
            return;
        };
        manager.makers.busy = true;
        let generation = manager.makers.generation;
        let rights = manager.makers.rights.clone();
        let known: HashSet<Owner> = manager.facts.makers.keys().copied().collect();
        cx.spawn(async move |this, cx| {
            let answer = cx
                .background_spawn(async move {
                    match round {
                        Round::Makers(ids) => ask_makers(&ids, universe, rights, &known),
                        Round::Presence(ids) => ask_presence(ids),
                    }
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let manager = &mut shell.asset_manager;
                manager.makers.busy = false;
                if manager.makers.generation == generation {
                    manager.learn(answer);
                }
                shell.ask_makers(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Refresh: forgets the answers that may have changed. Names and makers
    /// that are known stay, so the list doesn't blink.
    pub(super) fn forget_makers(&mut self) {
        let manager = &mut self.asset_manager;
        let facts = &mut manager.facts;
        facts.account = Account::Unasked;
        facts.presence.clear();
        let covers = &facts.covers;
        facts.made.retain(|_, made| {
            made.as_ref()
                .is_some_and(|made| is_roblox(made.by) || covers.contains_key(&made.by))
        });
        // A maker whose rights got no answer is asked about again.
        facts.makers.retain(|by, _| covers.contains_key(by));
        facts.changed();
        manager.makers.generation += 1;
        manager.makers.rights = None;
        manager.makers.silent.clear();
    }

    /// Reads the size of every asset that is already on disk.
    pub(super) fn measure_assets(&mut self, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        let gone: HashSet<AssetRef> = (manager.index.iter())
            .map(|asset| &asset.key)
            .filter(|key| beside::name_of(key).is_some() && measure(key).is_none())
            .cloned()
            .collect();
        if manager.facts.local_gone != gone {
            manager.facts.local_gone = gone;
            manager.facts.changed();
        }
        let unmeasured: Vec<AssetRef> = manager
            .index
            .iter()
            .map(|asset| &asset.key)
            .filter(|key| !manager.facts.sizes.contains_key(key))
            .cloned()
            .collect();
        if unmeasured.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let sizes = cx
                .background_spawn(async move {
                    let mut sizes = Vec::new();
                    for key in unmeasured {
                        if let Some(size) = measure(&key) {
                            sizes.push((key, size));
                        }
                    }
                    sizes
                })
                .await;
            if sizes.is_empty() {
                return;
            }
            let _ = this.update(cx, |shell, cx| {
                let facts = &mut shell.asset_manager.facts;
                facts.sizes.extend(sizes);
                facts.changed();
                cx.notify();
            });
        })
        .detach();
    }
}

/// `key`'s file in the asset cache, measured; `None` when it was never
/// downloaded.
pub(super) fn measure(key: &AssetRef) -> Option<Size> {
    if let Some(name) = beside::name_of(key) {
        return Size::read(&beside::open_folder()?.join(name));
    }
    let root = rbx_assets::cache_root()?.join("assets");
    let entry = AssetCache::new(Some(root.clone())).ok()?.entry_of(key)?;
    Size::read(&root.join(entry))
}

#[cfg(test)]
#[path = "tests/makers.rs"]
mod tests;
