//! The pages that are lists rather than single values, read and saved with
//! the Roblox sign-in like `extras`: Localization's source language,
//! supported languages and automatic translation per language, and
//! Monetization's passes and developer products (edited, never created).
//!
//! Edits wait for Save like every other field. gameinternationalization
//! answers a read made right after a write with the old list for a few
//! seconds, so a save keeps what it sent as the new baseline instead of
//! reading back.

use std::collections::BTreeMap;

use rbx_cloud::{Language, Localization, SaleItem, SaleKind, SaleUpdate};

use super::Loading;

mod net;

pub(super) use net::save;

/// A pass's or product's text box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ItemPart {
    Name,
    Description,
    Price,
}

/// The longest name and description the Creator Hub takes, and the price
/// range Roblox allows for a pass or a product.
pub(super) const NAME_MAX: usize = 50;
pub(super) const DESCRIPTION_MAX: usize = 1000;
pub(super) const PRICE_RANGE: std::ops::RangeInclusive<u32> = 1..=1_000_000_000;

/// A pass's or product's box, read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ItemText {
    Name(String),
    Description(String),
    Price(u32),
}

/// Checks a pass's or product's box the way the Creator Hub does.
pub(super) fn parse_item_text(part: ItemPart, text: &str) -> Result<ItemText, String> {
    match part {
        ItemPart::Name => {
            let name = text.trim();
            if name.is_empty() || name.chars().count() > NAME_MAX {
                Err(t!("gamesettings5-item-name-invalid", max = NAME_MAX))
            } else {
                Ok(ItemText::Name(name.to_owned()))
            }
        }
        ItemPart::Description => {
            if text.chars().count() > DESCRIPTION_MAX {
                Err(t!(
                    "gamesettings5-item-description-invalid",
                    max = DESCRIPTION_MAX
                ))
            } else {
                Ok(ItemText::Description(text.to_owned()))
            }
        }
        ItemPart::Price => text
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|p| PRICE_RANGE.contains(p))
            .map(ItemText::Price)
            .ok_or_else(|| t!("gamesettings5-item-price-invalid").to_string()),
    }
}

/// Which language list is open under its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Picker {
    Source,
    Add,
}

/// What Roblox holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ListsRemote {
    pub(super) localization: Localization,
    pub(super) items: Vec<SaleItem>,
}

#[derive(Default)]
pub(super) struct Lists {
    pub(super) loading: Loading,
    /// Bumped by every read and save, so a reply that lost the race is dropped.
    pub(super) generation: u64,
    pub(super) remote: Option<ListsRemote>,
    /// Every language a creator may pick, for the pickers.
    pub(super) choices: Vec<Language>,
    pub(super) picker: Option<Picker>,
    source: Option<String>,
    added: Vec<String>,
    removed: Vec<String>,
    translation: BTreeMap<String, bool>,
    items: BTreeMap<(SaleKind, u64), SaleUpdate>,
}

impl Lists {
    /// Starts over from `remote`, dropping every edit.
    pub(super) fn reset(&mut self, remote: Option<ListsRemote>) {
        let choices = std::mem::take(&mut self.choices);
        *self = Lists {
            loading: Loading::Idle,
            generation: self.generation,
            remote,
            choices,
            ..Lists::default()
        };
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.source.is_some()
            || !self.added.is_empty()
            || !self.removed.is_empty()
            || !self.translation.is_empty()
            || !self.items.is_empty()
    }

    pub(super) fn revert(&mut self) {
        let remote = self.remote.take();
        self.reset(remote);
    }

    /// The source language's code, edited or not.
    pub(super) fn source(&self) -> Option<&str> {
        self.source
            .as_deref()
            .or(self.remote.as_ref()?.localization.source.as_deref())
    }

    pub(super) fn source_edited(&self) -> bool {
        self.source.is_some()
    }

    pub(super) fn set_source(&mut self, code: &str) {
        let remote = self
            .remote
            .as_ref()
            .and_then(|r| r.localization.source.as_deref());
        self.source = (remote != Some(code)).then(|| code.to_owned());
    }

    /// The supported languages as they'd be after Save, each with whether
    /// it is only added so far.
    pub(super) fn languages(&self) -> Vec<(Language, bool)> {
        let Some(remote) = &self.remote else {
            return Vec::new();
        };
        let kept = remote
            .localization
            .supported
            .iter()
            .filter(|s| !self.removed.contains(&s.language.code))
            .map(|s| (s.language.clone(), false));
        let added = self.added.iter().map(|code| (self.language(code), true));
        kept.chain(added).collect()
    }

    /// `code` named the way Roblox names it, or by its code when unknown.
    pub(super) fn language(&self, code: &str) -> Language {
        let known = self.choices.iter().chain(
            self.remote
                .iter()
                .flat_map(|r| r.localization.supported.iter().map(|s| &s.language)),
        );
        known
            .clone()
            .find(|l| l.code == code)
            .cloned()
            .unwrap_or_else(|| Language {
                code: code.to_owned(),
                name: code.to_owned(),
            })
    }

    pub(super) fn add_language(&mut self, code: &str) {
        if self.removed.iter().any(|c| c == code) {
            self.removed.retain(|c| c != code);
        } else if !self.supported_remotely(code) && !self.added.iter().any(|c| c == code) {
            self.added.push(code.to_owned());
        }
    }

    pub(super) fn remove_language(&mut self, code: &str) {
        if self.added.iter().any(|c| c == code) {
            self.added.retain(|c| c != code);
        } else if self.supported_remotely(code) && !self.removed.iter().any(|c| c == code) {
            self.removed.push(code.to_owned());
        }
        self.translation.remove(code);
    }

    fn supported_remotely(&self, code: &str) -> bool {
        self.remote.as_ref().is_some_and(|r| {
            r.localization
                .supported
                .iter()
                .any(|s| s.language.code == code)
        })
    }

    /// Automatic translation for `code`, edited or not.
    pub(super) fn translation(&self, code: &str) -> bool {
        self.translation.get(code).copied().unwrap_or_else(|| {
            self.remote.as_ref().is_some_and(|r| {
                r.localization
                    .supported
                    .iter()
                    .any(|s| s.language.code == code && s.automatic_translation)
            })
        })
    }

    pub(super) fn translation_edited(&self, code: &str) -> bool {
        self.translation.contains_key(code)
    }

    pub(super) fn set_translation(&mut self, code: &str, on: bool) {
        let remote = self.remote.as_ref().is_some_and(|r| {
            r.localization
                .supported
                .iter()
                .any(|s| s.language.code == code && s.automatic_translation)
        });
        if on == remote {
            self.translation.remove(code);
        } else {
            self.translation.insert(code.to_owned(), on);
        }
    }

    /// The passes, then the products, as Roblox holds them.
    pub(super) fn items(&self) -> &[SaleItem] {
        self.remote.as_ref().map_or(&[], |r| &r.items)
    }

    pub(super) fn item_edits(&self, kind: SaleKind, id: u64) -> Option<&SaleUpdate> {
        self.items.get(&(kind, id))
    }

    /// Records an edit of one item; a value put back is forgotten.
    pub(super) fn edit_item(
        &mut self,
        kind: SaleKind,
        id: u64,
        edit: impl FnOnce(&mut SaleUpdate),
    ) {
        let Some(item) = self.items().iter().find(|i| i.kind == kind && i.id == id) else {
            return;
        };
        let item = item.clone();
        let update = self.items.entry((kind, id)).or_default();
        edit(update);
        if update.name.as_deref() == Some(item.name.as_str()) {
            update.name = None;
        }
        if update.description.as_deref() == Some(item.description.as_str()) {
            update.description = None;
        }
        if update.for_sale == Some(item.for_sale) {
            update.for_sale = None;
        }
        if update.price_robux.is_some() && update.price_robux == item.price_robux {
            update.price_robux = None;
        }
        if update.is_empty() {
            self.items.remove(&(kind, id));
        }
    }

    /// An item with its edits applied.
    pub(super) fn item_value(&self, item: &SaleItem) -> SaleItem {
        let mut item = item.clone();
        if let Some(edit) = self.items.get(&(item.kind, item.id)) {
            apply_item(&mut item, edit);
        }
        item
    }
}

pub(super) fn apply_item(item: &mut SaleItem, edit: &SaleUpdate) {
    if let Some(name) = &edit.name {
        item.name = name.clone();
    }
    if let Some(description) = &edit.description {
        item.description = description.clone();
    }
    if let Some(on) = edit.for_sale {
        item.for_sale = on;
    }
    if let Some(price) = edit.price_robux {
        item.price_robux = Some(price);
    }
}

#[cfg(test)]
mod tests;
