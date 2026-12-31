//! Which assets show, and in what order: the folder, the search field's
//! words and filters, and the sort.
//!
//! The search takes plain words plus `t:sound`, `by:me`, `used:0` (or
//! `used:>5`) and `is:large`. A value with a space goes in quotes.

use std::cmp::Ordering;
use std::collections::HashMap;

use rbx_assets::beside;
use rbx_cloud::Owner;

use super::collect::{Asset, Kind};
use super::facts::{Facts, Rights};

/// What the tree on the left has selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Folder {
    #[default]
    All,
    Kind(Kind),
    /// Ids that only scripts write.
    Scripts,
    /// Files kept beside the place, that Roblox doesn't have.
    Local,
    NotYours,
    Idle,
    Missing,
    Large,
    /// The signed-in user's inventory, or a group's uploads.
    Inventory,
    Group(u64),
    Places,
}

impl Folder {
    pub(super) const SMART: [Folder; 4] = [
        Folder::NotYours,
        Folder::Idle,
        Folder::Missing,
        Folder::Large,
    ];

    /// Whether it shows what this place uses.
    pub(super) fn is_place(self) -> bool {
        !matches!(self, Folder::Inventory | Folder::Group(_) | Folder::Places)
    }

    pub(super) fn holds(self, asset: &Asset, facts: &Facts) -> bool {
        match self {
            Folder::Kind(kind) => facts.kind(asset) == kind,
            Folder::Scripts => asset.users.is_empty(),
            Folder::Local => beside::name_of(&asset.key).is_some(),
            Folder::NotYours => is_not_yours(facts.rights(&asset.key)),
            Folder::Idle => asset.idle,
            Folder::Missing => facts.is_missing(&asset.key) || facts.is_refused(&asset.key),
            Folder::Large => facts.is_large(&asset.key),
            Folder::All | Folder::Inventory | Folder::Group(_) | Folder::Places => true,
        }
    }
}

fn is_not_yours(rights: Rights) -> bool {
    matches!(rights, Rights::Somebody | Rights::Roblox)
}

/// How many of the place's assets each folder holds.
pub(super) fn counts(assets: &[Asset], facts: &Facts) -> HashMap<Folder, usize> {
    let mut counts = HashMap::new();
    for asset in assets {
        let kind = Folder::Kind(facts.kind(asset));
        let smart = Folder::SMART
            .into_iter()
            .chain([Folder::Scripts, Folder::Local]);
        for folder in smart.filter(|folder| folder.holds(asset, facts)) {
            *counts.entry(folder).or_default() += 1;
        }
        *counts.entry(kind).or_default() += 1;
        *counts.entry(Folder::All).or_default() += 1;
    }
    counts
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SortBy {
    #[default]
    Name,
    Kind,
    Uses,
    Maker,
    Size,
}

impl SortBy {
    pub(super) const ALL: [SortBy; 5] = [
        SortBy::Name,
        SortBy::Kind,
        SortBy::Uses,
        SortBy::Maker,
        SortBy::Size,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            SortBy::Name => t!("assetmanager-column-name"),
            SortBy::Kind => t!("assetmanager-column-kind"),
            SortBy::Uses => t!("assetmanager-column-uses"),
            SortBy::Maker => t!("assetmanager-column-maker"),
            SortBy::Size => t!("assetmanager-column-size"),
        }
    }

    /// Whether the interesting end is the big one, so it comes first.
    pub(super) fn starts_descending(self) -> bool {
        matches!(self, SortBy::Uses | SortBy::Size)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Sort {
    pub(super) by: SortBy,
    pub(super) descending: bool,
}

impl Sort {
    /// The sort after a click on `by`: the other way round when it is
    /// already on, else its usual way.
    pub(super) fn clicked(self, by: SortBy) -> Sort {
        Sort {
            by,
            descending: match self.by == by {
                true => !self.descending,
                false => by.starts_descending(),
            },
        }
    }
}

/// How many places an asset is used from. One nothing really uses has none.
pub(super) fn uses(asset: &Asset) -> usize {
    match asset.idle {
        true => 0,
        false => asset.users.len() + asset.texts.len(),
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Term {
    Word(String),
    Kind(String),
    By(String),
    Used(Ordering, usize),
    Is(Folder),
}

/// What the search field asks for; every term has to hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Query(Vec<Term>);

/// `text` cut at spaces, except inside double quotes, which are dropped.
fn pieces(text: &str) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => pieces.push(String::new()),
            c => pieces.last_mut().expect("never empty").push(c),
        }
    }
    pieces.retain(|piece| !piece.is_empty());
    pieces
}

/// `0`, `>5`, `<3`.
fn amount(text: &str) -> Option<(Ordering, usize)> {
    let (order, digits) = match text.split_at_checked(1)? {
        (">", rest) => (Ordering::Greater, rest),
        ("<", rest) => (Ordering::Less, rest),
        _ => (Ordering::Equal, text),
    };
    Some((order, digits.parse().ok()?))
}

fn state(text: &str) -> Option<Folder> {
    Some(match text {
        "local" => Folder::Local,
        "unused" => Folder::Idle,
        "missing" | "failed" => Folder::Missing,
        "large" | "big" => Folder::Large,
        "script" | "scripts" => Folder::Scripts,
        "notmine" | "notyours" => Folder::NotYours,
        _ => return None,
    })
}

impl Query {
    /// Reads what was typed. A filter that isn't finished (`t:`) asks for
    /// nothing yet, and one that doesn't exist is searched for as text.
    pub(super) fn parse(text: &str) -> Query {
        let terms = pieces(&text.to_lowercase())
            .into_iter()
            .filter_map(|piece| {
                let Some((filter, value)) = piece.split_once(':') else {
                    return Some(Term::Word(piece));
                };
                let known = matches!(filter, "t" | "type" | "by" | "used" | "is");
                if known && value.is_empty() {
                    return None;
                }
                let term = match filter {
                    "t" | "type" => Some(Term::Kind(value.to_owned())),
                    "by" => Some(Term::By(value.to_owned())),
                    "used" => amount(value).map(|(order, count)| Term::Used(order, count)),
                    "is" => state(value).map(Term::Is),
                    _ => None,
                };
                Some(term.unwrap_or(Term::Word(piece)))
            });
        Query(terms.collect())
    }

    pub(super) fn matches(&self, asset: &Asset, facts: &Facts) -> bool {
        self.0.iter().all(|term| match term {
            Term::Word(word) => {
                facts.name(asset).to_lowercase().contains(word)
                    || asset.name.to_lowercase().contains(word)
                    || asset.key.uri().to_lowercase().contains(word)
            }
            Term::Kind(kind) => is_kind(facts.kind(asset), kind),
            Term::By(name) => made_by(asset, facts, name),
            Term::Used(order, count) => uses(asset).cmp(count) == *order,
            Term::Is(folder) => folder.holds(asset, facts),
        })
    }
}

fn is_kind(kind: Kind, text: &str) -> bool {
    let words: &[&str] = match kind {
        Kind::Image => &["image", "decal", "texture", "picture"],
        Kind::Mesh => &["mesh"],
        Kind::Sound => &["sound", "audio", "music"],
        Kind::Animation => &["animation"],
        Kind::Video => &["video"],
        Kind::Font => &["font"],
        Kind::Model => &["model", "package"],
        Kind::Material => &["material", "surface"],
        Kind::Other => &["other", "unknown"],
    };
    words.iter().any(|word| word.starts_with(text)) || kind.label().to_lowercase().starts_with(text)
}

/// `me` is whoever an export would count as the owner, their groups
/// included, which is the question somebody filtering by it has.
fn made_by(asset: &Asset, facts: &Facts, name: &str) -> bool {
    let rights = facts.rights(&asset.key);
    match name {
        "me" => rights == Rights::Goes,
        "others" => is_not_yours(rights),
        "unknown" => rights == Rights::Unknown,
        "group" => matches!(
            facts.made(&asset.key),
            Some(made) if matches!(made.by, Owner::Group(_))
        ),
        name => facts
            .maker(&asset.key)
            .is_some_and(|maker| maker.to_lowercase().contains(name)),
    }
}

/// The places in `assets` that `folder` and `query` keep, sorted.
pub(super) fn order(
    assets: &[Asset],
    facts: &Facts,
    folder: Folder,
    query: &Query,
    sort: Sort,
) -> Vec<usize> {
    struct Row {
        at: usize,
        /// The name breaks every tie, so rows never trade places.
        name: String,
        text: String,
        number: u64,
    }
    let mut rows: Vec<Row> = assets
        .iter()
        .enumerate()
        .filter(|(_, asset)| folder.holds(asset, facts) && query.matches(asset, facts))
        .map(|(at, asset)| Row {
            at,
            name: facts.name(asset).to_lowercase(),
            text: match sort.by {
                SortBy::Kind => facts.kind(asset).label().to_lowercase(),
                SortBy::Maker => facts.maker(&asset.key).unwrap_or_default().to_lowercase(),
                _ => String::new(),
            },
            number: match sort.by {
                SortBy::Uses => uses(asset) as u64,
                SortBy::Size => facts.size(&asset.key).map_or(0, |size| size.bytes),
                _ => 0,
            },
        })
        .collect();
    rows.sort_by(|a, b| {
        // What isn't known goes last, whichever way the rest runs.
        let blank = match sort.by {
            SortBy::Maker => a.text.is_empty().cmp(&b.text.is_empty()),
            _ => Ordering::Equal,
        };
        let wanted = match sort.by {
            SortBy::Name => a.name.cmp(&b.name),
            SortBy::Kind | SortBy::Maker => a.text.cmp(&b.text),
            SortBy::Uses | SortBy::Size => a.number.cmp(&b.number),
        };
        let wanted = match sort.descending {
            true => wanted.reverse(),
            false => wanted,
        };
        blank
            .then(wanted)
            .then_with(|| a.name.cmp(&b.name))
            .then(a.at.cmp(&b.at))
    });
    rows.into_iter().map(|row| row.at).collect()
}

#[cfg(test)]
#[path = "tests/filter.rs"]
mod tests;
