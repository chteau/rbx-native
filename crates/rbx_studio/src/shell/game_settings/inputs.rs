//! The window's text boxes: made once, wired to their drafts as the user
//! types, and refilled from the drafts when a load or revert replaces them.

use std::collections::BTreeMap;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::catalog::{CloudField, LocalKind, LOCAL_FIELDS};
use super::lists::{self, ItemPart};
use super::model::{self, CloudValue};
use super::{GameSettingsWindow, InputKey};

impl GameSettingsWindow {
    pub(super) fn make_inputs(
        window: &mut Window,
        subscriptions: &mut Vec<Subscription>,
        cx: &mut Context<Self>,
    ) -> BTreeMap<InputKey, Entity<InputState>> {
        let mut keys = vec![
            InputKey::Cloud(CloudField::Name),
            InputKey::Cloud(CloudField::Description),
            InputKey::Cloud(CloudField::PlaceName),
            InputKey::Cloud(CloudField::PlaceDescription),
            InputKey::Cloud(CloudField::ServerSize),
            InputKey::Cloud(CloudField::PrivateServers),
            InputKey::Cloud(CloudField::PaidAccess),
            InputKey::Cloud(CloudField::ServerFill),
        ];
        for (i, field) in LOCAL_FIELDS.iter().enumerate() {
            if matches!(field.kind, LocalKind::Float { .. }) {
                keys.push(InputKey::Local(i));
            }
        }
        keys.push(InputKey::Share);
        let mut inputs = BTreeMap::new();
        for key in keys {
            inputs.insert(key, Self::make_input(key, window, subscriptions, cx));
        }
        inputs
    }

    fn make_input(
        key: InputKey,
        window: &mut Window,
        subscriptions: &mut Vec<Subscription>,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(
            cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    this.on_input(key, &text, cx);
                }
            }),
        );
        input
    }

    pub(super) fn on_input(&mut self, key: InputKey, text: &str, cx: &mut Context<Self>) {
        let result: Result<(), String> = match key {
            InputKey::Cloud(CloudField::ServerSize) => {
                match text
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=700).contains(n))
                {
                    Some(n) => {
                        self.set_cloud(CloudField::ServerSize, CloudValue::Count(n), cx);
                        Ok(())
                    }
                    None => Err(t!("gamesettings3-server-size-invalid").to_string()),
                }
            }
            InputKey::Cloud(field @ (CloudField::PrivateServers | CloudField::PaidAccess)) => {
                let (range, invalid) = if field == CloudField::PaidAccess {
                    (25..=1000, t!("gamesettings5-paid-invalid"))
                } else {
                    (10..=1_000_000, t!("gamesettings3-price-invalid"))
                };
                let trimmed = text.trim();
                let price = if trimmed.is_empty() {
                    Some(None)
                } else {
                    trimmed
                        .parse::<u32>()
                        .ok()
                        .filter(|n| range.contains(n))
                        .map(Some)
                };
                match price {
                    Some(p) => {
                        self.set_cloud(field, CloudValue::Price(p), cx);
                        Ok(())
                    }
                    None => Err(invalid.to_string()),
                }
            }
            InputKey::Cloud(CloudField::ServerFill) => {
                let max = model::max_reserved_slots(self.cloud.value(CloudField::ServerSize));
                match text.trim().parse::<u32>().ok().filter(|n| *n <= max) {
                    Some(n) => {
                        let fill = CloudValue::Fill(rbx_cloud::ServerFill::Reserve(n));
                        self.set_cloud(CloudField::ServerFill, fill, cx);
                        Ok(())
                    }
                    None => Err(t!("gamesettings5-fill-invalid", max = max)),
                }
            }
            InputKey::Cloud(field) => {
                self.set_cloud(field, CloudValue::Text(text.to_string()), cx);
                Ok(())
            }
            InputKey::Share => {
                self.team_create.share_name = text.trim().to_string();
                Ok(())
            }
            InputKey::Item(kind, id, part) => {
                let parsed = lists::parse_item_text(part, text);
                if let Ok(edit) = &parsed {
                    self.lists.edit_item(kind, id, |update| match edit.clone() {
                        lists::ItemText::Name(name) => update.name = Some(name),
                        lists::ItemText::Description(d) => update.description = Some(d),
                        lists::ItemText::Price(price) => update.price_robux = Some(price),
                    });
                    self.notice = None;
                }
                parsed.map(|_| ())
            }
            InputKey::Local(i) => {
                let parsed =
                    model::parse_local(&LOCAL_FIELDS[i], &self.shell.read(cx).database, text);
                parsed.map(|value| self.set_local(i, value, cx))
            }
        };
        match result {
            Ok(()) => {
                self.invalid.remove(&key);
            }
            Err(why) => {
                self.invalid.insert(key, why);
            }
        }
        cx.notify();
    }

    /// Fills each input with its draft's value; called from render. Setting
    /// a value emits no change, so the refilled inputs' errors are cleared here.
    pub(super) fn reseed_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reseed = false;
        let wanted: Vec<InputKey> = self
            .lists
            .items()
            .iter()
            .flat_map(|item| {
                [ItemPart::Name, ItemPart::Description, ItemPart::Price]
                    .map(|part| InputKey::Item(item.kind, item.id, part))
            })
            .collect();
        let mut subscriptions = Vec::new();
        for key in wanted {
            if let std::collections::btree_map::Entry::Vacant(slot) = self.inputs.entry(key) {
                slot.insert(Self::make_input(key, window, &mut subscriptions, cx));
            }
        }
        self._subscriptions.extend(subscriptions);
        for (key, input) in &self.inputs {
            let text = match *key {
                InputKey::Cloud(field) => match self.cloud.value(field) {
                    Some(CloudValue::Text(t)) | Some(CloudValue::Fixed(t)) => t,
                    Some(CloudValue::Count(n))
                    | Some(CloudValue::Price(Some(n)))
                    | Some(CloudValue::Fill(rbx_cloud::ServerFill::Reserve(n))) => n.to_string(),
                    _ => String::new(),
                },
                InputKey::Share => self.team_create.share_name.clone(),
                InputKey::Item(kind, id, part) => self
                    .lists
                    .items()
                    .iter()
                    .find(|i| i.kind == kind && i.id == id)
                    .map(|item| {
                        let item = self.lists.item_value(item);
                        match part {
                            ItemPart::Name => item.name,
                            ItemPart::Description => item.description,
                            ItemPart::Price => {
                                item.price_robux.map(|p| p.to_string()).unwrap_or_default()
                            }
                        }
                    })
                    .unwrap_or_default(),
                InputKey::Local(i) => match self.local.value(i) {
                    Some(rbx_dom::Variant::Float32(v)) => format!("{v}"),
                    _ => String::new(),
                },
            };
            self.invalid.remove(key);
            input.update(cx, |state, cx| state.set_value(text, window, cx));
        }
    }
}
