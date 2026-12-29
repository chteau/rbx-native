//! What was paid for and how far each purchase got, in a file written before
//! anything is done about it. A phone may end an app at any moment: whatever
//! line it stopped at, the next start goes on from the last thing written.
//!
//! A purchase is [`Stage::Bought`] before the game hears of it,
//! [`Stage::Given`] once the game's own save holds it, and
//! [`Stage::Finished`] once the store said it knows. The game's save has a
//! mark of its own for each receipt (`marketplace.luau`), so the step from
//! the first to the second is never done twice either.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::products::{Item, Kind};
use super::store::Purchase;

/// Finished purchases remembered: a store may tell of one again for a while.
const REMEMBERED: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Bought,
    Given,
    Finished,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::Bought => "bought",
            Stage::Given => "given",
            Stage::Finished => "finished",
        }
    }

    fn parse(name: &str) -> Option<Stage> {
        [Stage::Bought, Stage::Given, Stage::Finished]
            .into_iter()
            .find(|stage| stage.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub purchase: Purchase,
    pub item: Item,
    pub kind: Kind,
    pub stage: Stage,
    /// When it was written down, in Unix seconds.
    pub at: u64,
}

#[derive(Debug, Default)]
pub struct Journal {
    /// Nowhere to keep it without: then it only holds for this run.
    file: Option<PathBuf>,
    entries: Vec<Entry>,
}

impl Journal {
    /// The one in `file`. One that can't be read is put aside: the store
    /// still knows what isn't finished.
    pub fn open(file: Option<PathBuf>) -> Journal {
        let bytes = file.as_deref().and_then(|file| std::fs::read(file).ok());
        let mut entries = Vec::new();
        if let (Some(file), Some(bytes)) = (&file, bytes) {
            match serde_json::from_slice::<Value>(&bytes) {
                Ok(read) => {
                    let rows = read["purchases"].as_array();
                    entries.extend(rows.into_iter().flatten().filter_map(read_entry));
                }
                Err(_) => {
                    let _ = std::fs::copy(file, file.with_extension("damaged"));
                }
            }
        }
        Journal { file, entries }
    }

    /// Writes down that `purchase` was paid. `false` when it was already.
    pub fn bought(&mut self, purchase: &Purchase, item: &Item, kind: Kind) -> io::Result<bool> {
        if self.stage(&purchase.id).is_some() {
            return Ok(false);
        }
        self.entries.push(Entry {
            purchase: purchase.clone(),
            item: item.clone(),
            kind,
            stage: Stage::Bought,
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs()),
        });
        if let Err(error) = self.write() {
            // As if it never came: the store tells of it again.
            self.entries.pop();
            return Err(error);
        }
        Ok(true)
    }

    /// Writes down that the purchase `id` got to `stage`; one it is past
    /// already stays where it is.
    pub fn advance(&mut self, id: &str, stage: Stage) -> io::Result<()> {
        let entries = &mut self.entries;
        let Some(at) = entries.iter().position(|e| e.purchase.id == id) else {
            return Ok(());
        };
        let before = entries[at].stage;
        if before >= stage {
            return Ok(());
        }
        entries[at].stage = stage;
        self.forget();
        let written = self.write();
        if written.is_err() {
            if let Some(entry) = self.entries.iter_mut().find(|e| e.purchase.id == id) {
                entry.stage = before;
            }
        }
        written
    }

    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.purchase.id == id)
    }

    pub fn stage(&self, id: &str) -> Option<Stage> {
        self.find(id).map(|entry| entry.stage)
    }

    /// Everything that got to `stage` and no further, the oldest first.
    pub fn at(&self, stage: Stage) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(move |e| e.stage == stage)
    }

    /// Lets go of the oldest finished ones. Not of what is kept for good:
    /// the store tells of that at every start.
    fn forget(&mut self) {
        let done = |e: &Entry| e.stage == Stage::Finished && e.kind == Kind::Consumable;
        let count = self.entries.iter().filter(|entry| done(entry)).count();
        let mut over = count.saturating_sub(REMEMBERED);
        self.entries.retain(|entry| {
            let go = over > 0 && done(entry);
            over -= usize::from(go);
            !go
        });
    }

    fn write(&self) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let rows: Vec<Value> = self.entries.iter().map(write_entry).collect();
        write_whole(file, json!({ "purchases": rows }).to_string().as_bytes())
    }
}

fn write_entry(entry: &Entry) -> Value {
    let Entry {
        purchase,
        item,
        kind,
        stage,
        at,
    } = entry;
    json!({
        "id": purchase.id,
        "product": purchase.product,
        // Only a server wants it, and only until it has said yes.
        "proof": if *stage == Stage::Finished { "" } else { &purchase.proof },
        "known": purchase.finished,
        "item": item.key(),
        "kind": kind.name(),
        "stage": stage.name(),
        "at": at,
    })
}

fn read_entry(value: &Value) -> Option<Entry> {
    let text = |name: &str| value[name].as_str().map(str::to_owned);
    Some(Entry {
        purchase: Purchase {
            product: text("product")?,
            id: text("id")?,
            proof: text("proof")?,
            waiting: false,
            finished: value["known"].as_bool().unwrap_or(false),
        },
        item: Item::parse(value["item"].as_str()?)?,
        kind: Kind::parse(value["kind"].as_str()?)?,
        stage: Stage::parse(value["stage"].as_str()?)?,
        at: value["at"].as_u64().unwrap_or(0),
    })
}

/// Writes `file` in one go, and waits for the disk to have it: afterwards it
/// is the old one or the new one, whatever happens in between.
pub(crate) fn write_whole(file: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let partial = file.with_extension("partial");
    let mut out = std::fs::File::create(&partial)?;
    io::Write::write_all(&mut out, bytes)?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&partial, file)
}
