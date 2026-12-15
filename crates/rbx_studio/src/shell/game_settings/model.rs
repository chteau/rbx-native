//! The window's edits, kept apart from what they edit until Save: the
//! cloud half against the settings Roblox last returned, the local half
//! against the place file's properties when the window read them. Both
//! forget an edit that puts a value back, so "dirty" means a real change.

use std::collections::BTreeMap;

use rbx_cloud::{
    ExperienceSettings, ExperienceUpdate, PlaceSettings, PlaceUpdate, ServerFill, Visibility,
};
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::catalog::{CloudField, LocalField, LocalKind, LOCAL_FIELDS};

#[cfg(test)]
mod tests;

/// What Roblox returned for the linked experience.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Remote {
    pub(super) experience: ExperienceSettings,
    /// The root place, whose name and description are the experience's.
    pub(super) root_place: PlaceSettings,
    /// The linked place; equal to `root_place` when it is the root.
    pub(super) place: PlaceSettings,
    pub(super) place_id: u64,
}

/// One cloud field's value, shaped for its control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CloudValue {
    Text(String),
    Bool(bool),
    Count(u32),
    /// Private servers and paid access: `None` is off, `Some` the price in
    /// Robux.
    Price(Option<u32>),
    Fill(ServerFill),
    /// The experience's Avatar Settings, as the JSON text Roblox keeps.
    Avatar(String),
    /// A read-only field, as words ("Public", "13+").
    Fixed(String),
}

/// The updates a save sends; each `None`/empty one is skipped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Updates {
    pub(super) experience: ExperienceUpdate,
    /// For the root place (Basic Info's name and description).
    pub(super) root_place: PlaceUpdate,
    /// For the linked place when it is not the root (Places tab). When the
    /// linked place is the root, the Places tab's edits are merged into
    /// `root_place` instead, Basic Info's winning where both set a field.
    pub(super) place: PlaceUpdate,
}

#[derive(Debug, Clone, Default)]
pub(super) struct CloudDraft {
    pub(super) remote: Option<Remote>,
    edits: BTreeMap<CloudField, CloudValue>,
}

impl CloudDraft {
    /// Starts over from what Roblox now holds, dropping every edit.
    pub(super) fn reset(&mut self, remote: Remote) {
        self.remote = Some(remote);
        self.edits.clear();
    }

    /// Takes `remote` as the new baseline and keeps only the edits that
    /// still differ from it: what a save landed stops being pending, while
    /// edits made since the request went out survive.
    pub(super) fn rebase(&mut self, remote: Remote) {
        let edits = std::mem::take(&mut self.edits);
        self.remote = Some(remote);
        for (field, value) in edits {
            self.set(field, value);
        }
    }

    /// The remote value, as Roblox has it; `None` before the first load.
    /// Visibility reads "Public"/"Private" (or Roblox's own word), age
    /// rating "All ages"/"9+"/"13+"/"17+" or "Not rated".
    pub(super) fn remote_value(&self, field: CloudField) -> Option<CloudValue> {
        let remote = self.remote.as_ref()?;
        let exp = &remote.experience;
        Some(match field {
            CloudField::Name => CloudValue::Text(remote.root_place.display_name.clone()),
            CloudField::Description => CloudValue::Text(remote.root_place.description.clone()),
            CloudField::PlaceName => CloudValue::Text(remote.place.display_name.clone()),
            CloudField::PlaceDescription => CloudValue::Text(remote.place.description.clone()),
            CloudField::ServerSize => CloudValue::Count(remote.place.server_size),
            CloudField::ServerFill => CloudValue::Fill(remote.place.server_fill),
            CloudField::AllowCopying => CloudValue::Bool(remote.place.allow_copying),
            CloudField::Desktop => CloudValue::Bool(exp.desktop_enabled),
            CloudField::Mobile => CloudValue::Bool(exp.mobile_enabled),
            CloudField::Tablet => CloudValue::Bool(exp.tablet_enabled),
            CloudField::Console => CloudValue::Bool(exp.console_enabled),
            CloudField::Vr => CloudValue::Bool(exp.vr_enabled),
            CloudField::VoiceChat => CloudValue::Bool(exp.voice_chat_enabled),
            CloudField::Camera => CloudValue::Bool(exp.camera_enabled),
            CloudField::ChatGroups => CloudValue::Bool(exp.chat_groups_api_enabled),
            CloudField::ThirdPartySales => CloudValue::Bool(exp.third_party_sales),
            CloudField::ThirdPartyTeleports => CloudValue::Bool(exp.third_party_teleports),
            CloudField::PrivateServers => CloudValue::Price(exp.private_server_price_robux),
            CloudField::PaidAccess => CloudValue::Price(exp.paid_access_price_robux),
            CloudField::LiveAvatar => CloudValue::Avatar(exp.avatar_settings.clone()),
            CloudField::Visibility => CloudValue::Fixed(match &exp.visibility {
                Visibility::Public => t!("gamesettings3-public").to_string(),
                Visibility::Private => t!("gamesettings3-private").to_string(),
                Visibility::Other(word) => word.clone(),
            }),
            CloudField::AgeRating => CloudValue::Fixed(
                match exp.age_rating.as_deref() {
                    Some("ALL") => t!("gamesettings3-age-all"),
                    Some("9_PLUS") => "9+",
                    Some("13_PLUS") => "13+",
                    Some("17_PLUS") => "17+",
                    _ => t!("gamesettings3-age-not-rated"),
                }
                .to_string(),
            ),
        })
    }

    /// The edit if there is one, else the remote value.
    pub(super) fn value(&self, field: CloudField) -> Option<CloudValue> {
        self.edits
            .get(&field)
            .cloned()
            .or_else(|| self.remote_value(field))
    }

    /// Records an edit; one equal to the remote value is forgotten instead.
    /// Ignored for read-only fields and before the first load.
    pub(super) fn set(&mut self, field: CloudField, value: CloudValue) {
        if field.read_only() {
            return;
        }
        let Some(remote) = self.remote_value(field) else {
            return;
        };
        if remote == value {
            self.edits.remove(&field);
        } else {
            self.edits.insert(field, value);
        }
    }

    pub(super) fn is_edited(&self, field: CloudField) -> bool {
        self.edits.contains_key(&field)
    }

    pub(super) fn is_dirty(&self) -> bool {
        !self.edits.is_empty()
    }

    /// Every edit as the requests that carry it (see [`Updates`]).
    pub(super) fn updates(&self) -> Updates {
        let mut out = Updates::default();
        let merge = self
            .remote
            .as_ref()
            .is_some_and(|r| r.place_id == r.experience.root_place_id);
        // Basic Info's fields come first in `ALL`, so on a root place they
        // are written before the Places tab's and win.
        for (&field, value) in &self.edits {
            let exp = &mut out.experience;
            match (field, value) {
                (CloudField::Name, CloudValue::Text(t)) => {
                    out.root_place.display_name = Some(t.clone())
                }
                (CloudField::Description, CloudValue::Text(t)) => {
                    out.root_place.description = Some(t.clone())
                }
                (CloudField::Desktop, CloudValue::Bool(b)) => exp.desktop_enabled = Some(*b),
                (CloudField::Mobile, CloudValue::Bool(b)) => exp.mobile_enabled = Some(*b),
                (CloudField::Tablet, CloudValue::Bool(b)) => exp.tablet_enabled = Some(*b),
                (CloudField::Console, CloudValue::Bool(b)) => exp.console_enabled = Some(*b),
                (CloudField::Vr, CloudValue::Bool(b)) => exp.vr_enabled = Some(*b),
                (CloudField::VoiceChat, CloudValue::Bool(b)) => exp.voice_chat_enabled = Some(*b),
                (CloudField::Camera, CloudValue::Bool(b)) => exp.camera_enabled = Some(*b),
                (CloudField::ChatGroups, CloudValue::Bool(b)) => {
                    exp.chat_groups_api_enabled = Some(*b)
                }
                (CloudField::ThirdPartySales, CloudValue::Bool(b)) => {
                    exp.third_party_sales = Some(*b)
                }
                (CloudField::ThirdPartyTeleports, CloudValue::Bool(b)) => {
                    exp.third_party_teleports = Some(*b)
                }
                (CloudField::PrivateServers, CloudValue::Price(p)) => {
                    exp.private_server_price_robux = Some(*p)
                }
                (CloudField::PaidAccess, CloudValue::Price(p)) => {
                    exp.paid_access_price_robux = Some(*p)
                }
                (CloudField::LiveAvatar, CloudValue::Avatar(text)) => {
                    exp.avatar_settings = Some(text.clone())
                }
                _ => {}
            }
        }
        for (&field, value) in &self.edits {
            let target = if merge {
                &mut out.root_place
            } else {
                &mut out.place
            };
            match (field, value) {
                (CloudField::PlaceName, CloudValue::Text(t)) => {
                    target.display_name.get_or_insert_with(|| t.clone());
                }
                (CloudField::PlaceDescription, CloudValue::Text(t)) => {
                    target.description.get_or_insert_with(|| t.clone());
                }
                (CloudField::ServerSize, CloudValue::Count(n)) => target.server_size = Some(*n),
                (CloudField::ServerFill, CloudValue::Fill(f)) => target.server_fill = Some(*f),
                (CloudField::AllowCopying, CloudValue::Bool(b)) => target.allow_copying = Some(*b),
                _ => {}
            }
        }
        out
    }
}

/// The most slots a place may keep free for friends, `size` being its
/// server size: one short of full, and never past 20. Measured on the Play
/// sandbox: Roblox stores 20 when asked for 29 slots of 30, and 9 of 10.
pub(super) fn max_reserved_slots(size: Option<CloudValue>) -> u32 {
    match size {
        Some(CloudValue::Count(n)) => n.saturating_sub(1).min(20),
        _ => 0,
    }
}

/// A switch read and saved with the Roblox sign-in rather than the API key
/// (Team Create, Allow Mesh / Image APIs), so kept beside [`CloudDraft`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct SwitchDraft {
    /// What Roblox last said; `None` before the first read.
    remote: Option<bool>,
    edit: Option<bool>,
}

impl SwitchDraft {
    /// Starts over from what Roblox now holds, dropping the edit.
    pub(super) fn reset(&mut self, on: bool) {
        *self = SwitchDraft {
            remote: Some(on),
            edit: None,
        };
    }

    /// Takes `on` as the new baseline, keeping the edit only if it still
    /// differs from it.
    pub(super) fn rebase(&mut self, on: bool) {
        let edit = self.edit.take();
        self.remote = Some(on);
        if let Some(edit) = edit {
            self.set(edit);
        }
    }

    pub(super) fn value(&self) -> Option<bool> {
        self.edit.or(self.remote)
    }

    /// Records an edit; one equal to the remote value is forgotten instead.
    /// Ignored before the first read.
    pub(super) fn set(&mut self, on: bool) {
        if let Some(remote) = self.remote {
            self.edit = (on != remote).then_some(on);
        }
    }

    pub(super) fn revert(&mut self) {
        self.edit = None;
    }

    /// The value a save should send, if edited.
    pub(super) fn pending(&self) -> Option<bool> {
        self.edit
    }
}

/// The place file's half: one slot per [`LOCAL_FIELDS`] entry, by index.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct LocalDraft {
    /// The value when read: the property if the service sets it, else the
    /// reflection default, also for a service the file doesn't hold (a live
    /// place has every service, so a save leaves out the untouched ones).
    /// `None` only for a property with no known default.
    original: Vec<Option<Variant>>,
    edits: BTreeMap<usize, Variant>,
}

impl LocalDraft {
    pub(super) fn read(dom: &WeakDom, db: &ReflectionDatabase) -> Self {
        let original = LOCAL_FIELDS
            .iter()
            .map(|f| {
                service(dom, f.class)
                    .and_then(|r| dom.get(r)?.properties().get(f.property).cloned())
                    .or_else(|| db.default_value(f.class, f.property).cloned())
            })
            .collect();
        Self {
            original,
            edits: BTreeMap::new(),
        }
    }

    /// Takes `fresh`'s originals (the place changed under the window, by
    /// undo or the Properties panel) and keeps the edits that still differ
    /// from them. Returns whether any original changed.
    pub(super) fn rebase(&mut self, fresh: LocalDraft) -> bool {
        if self.original == fresh.original {
            return false;
        }
        let edits = std::mem::take(&mut self.edits);
        self.original = fresh.original;
        for (index, value) in edits {
            self.set(index, value);
        }
        true
    }

    pub(super) fn value(&self, index: usize) -> Option<&Variant> {
        self.edits
            .get(&index)
            .or_else(|| self.original.get(index)?.as_ref())
    }

    /// Records an edit; one equal to the original is forgotten instead.
    /// Ignored for a field that couldn't be read.
    pub(super) fn set(&mut self, index: usize, value: Variant) {
        let Some(Some(original)) = self.original.get(index) else {
            return;
        };
        if *original == value {
            self.edits.remove(&index);
        } else {
            self.edits.insert(index, value);
        }
    }

    pub(super) fn is_edited(&self, index: usize) -> bool {
        self.edits.contains_key(&index)
    }

    pub(super) fn is_dirty(&self) -> bool {
        !self.edits.is_empty()
    }

    /// The edited fields with their new values, in index order.
    pub(super) fn writes(&self) -> Vec<(&'static LocalField, Variant)> {
        self.edits
            .iter()
            .map(|(&i, v)| (&LOCAL_FIELDS[i], v.clone()))
            .collect()
    }
}

/// The first root instance of `class`: services sit at the root.
pub(super) fn service(dom: &WeakDom, class: &str) -> Option<Ref> {
    dom.root_refs()
        .iter()
        .copied()
        .find(|&r| dom.get(r).is_some_and(|i| i.class() == class))
}

/// [`service`], made at the root when the place has none yet, as
/// `game:GetService(class)` would.
pub(super) fn ensure_service(dom: &mut WeakDom, class: &str) -> Ref {
    service(dom, class).unwrap_or_else(|| dom.new_instance(class, class, None))
}

/// `text` as `field`'s value, or why it isn't one: a float in the field's
/// range for `Float`, an item name (case-insensitive) for `Enum`.
pub(super) fn parse_local(
    field: &LocalField,
    db: &ReflectionDatabase,
    text: &str,
) -> Result<Variant, String> {
    let text = text.trim();
    match field.kind {
        LocalKind::Bool => match text.to_ascii_lowercase().as_str() {
            "true" => Ok(Variant::Bool(true)),
            "false" => Ok(Variant::Bool(false)),
            _ => Err(t!("gamesettings3-enter-bool").to_string()),
        },
        LocalKind::Float { min, max } => {
            let range = t!("gamesettings3-enter-number", min = min, max = max);
            match text.parse::<f32>() {
                Ok(v) if v.is_finite() && (min..=max).contains(&v) => Ok(Variant::Float32(v)),
                _ => Err(range),
            }
        }
        LocalKind::Enum(name) => {
            let items = db.enum_items(name).unwrap_or(&[]);
            items
                .iter()
                .find(|(item, _)| item.eq_ignore_ascii_case(text))
                .map(|(_, value)| Variant::Enum(*value))
                .ok_or_else(|| {
                    let names: Vec<&str> = items.iter().map(|(n, _)| n.as_str()).collect();
                    t!("gamesettings3-enter-one-of", names = names.join(", "))
                })
        }
    }
}
