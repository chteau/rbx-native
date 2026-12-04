//! The window's text fields: made once, with every change routed to
//! `DataStoresWindow::on_input`, and read or replaced by `Field`.

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;

use super::{DataStoresWindow, Field, Inputs};

impl Inputs {
    /// Replaces `field`'s text.
    pub(super) fn set(&self, field: Field, text: String, window: &mut Window, cx: &mut App) {
        let line = match field {
            Field::Value => Some(&self.value),
            Field::Attributes => Some(&self.attributes),
            Field::MapValue => Some(&self.map_value),
            Field::QueueData => Some(&self.queue_data),
            _ => None,
        };
        if let Some(area) = line {
            area.update(cx, |s, cx| s.set_value(text, window, cx));
            return;
        }
        let input = match field {
            Field::StoreSearch => &self.store_search,
            Field::Scope => &self.scope,
            Field::KeySearch => &self.key_search,
            Field::NewKey => &self.new_key,
            Field::Users => &self.users,
            Field::Increment => &self.increment,
            Field::OrderedStore => &self.ordered_store,
            Field::OrderedScope => &self.ordered_scope,
            Field::OrderedMin => &self.ordered_min,
            Field::OrderedMax => &self.ordered_max,
            Field::OrderedKey => &self.ordered_key,
            Field::OrderedValue => &self.ordered_value,
            Field::MapName => &self.map_name,
            Field::MapAfter => &self.map_after,
            Field::MapKey => &self.map_key,
            Field::MapTtl => &self.map_ttl,
            Field::MapSortKey => &self.map_sort_key,
            Field::QueueName => &self.queue_name,
            Field::QueueCount => &self.queue_count,
            Field::QueueInvisibility => &self.queue_invisibility,
            Field::QueuePriority => &self.queue_priority,
            Field::QueueTtl => &self.queue_ttl,
            Field::Value | Field::Attributes | Field::MapValue | Field::QueueData => return,
        };
        input.update(cx, |s, cx| s.set_value(text, window, cx));
    }

    /// `field`'s current text.
    pub(super) fn get(&self, field: Field, cx: &App) -> String {
        let value = match field {
            Field::Value => self.value.read(cx).value(),
            Field::Attributes => self.attributes.read(cx).value(),
            Field::MapValue => self.map_value.read(cx).value(),
            Field::QueueData => self.queue_data.read(cx).value(),
            Field::StoreSearch => self.store_search.read(cx).value(),
            Field::Scope => self.scope.read(cx).value(),
            Field::KeySearch => self.key_search.read(cx).value(),
            Field::NewKey => self.new_key.read(cx).value(),
            Field::Users => self.users.read(cx).value(),
            Field::Increment => self.increment.read(cx).value(),
            Field::OrderedStore => self.ordered_store.read(cx).value(),
            Field::OrderedScope => self.ordered_scope.read(cx).value(),
            Field::OrderedMin => self.ordered_min.read(cx).value(),
            Field::OrderedMax => self.ordered_max.read(cx).value(),
            Field::OrderedKey => self.ordered_key.read(cx).value(),
            Field::OrderedValue => self.ordered_value.read(cx).value(),
            Field::MapName => self.map_name.read(cx).value(),
            Field::MapAfter => self.map_after.read(cx).value(),
            Field::MapKey => self.map_key.read(cx).value(),
            Field::MapTtl => self.map_ttl.read(cx).value(),
            Field::MapSortKey => self.map_sort_key.read(cx).value(),
            Field::QueueName => self.queue_name.read(cx).value(),
            Field::QueueCount => self.queue_count.read(cx).value(),
            Field::QueueInvisibility => self.queue_invisibility.read(cx).value(),
            Field::QueuePriority => self.queue_priority.read(cx).value(),
            Field::QueueTtl => self.queue_ttl.read(cx).value(),
        };
        value.to_string()
    }

    /// Puts the translated placeholders back after a language switch.
    pub(super) fn retranslate(&self, window: &mut Window, cx: &mut App) {
        for (input, placeholder) in [
            (&self.store_search, t!("datastores-store-search")),
            (&self.key_search, t!("datastores-key-prefix")),
            (&self.new_key, t!("datastores-new-key")),
            (&self.users, t!("datastores-users")),
            (&self.ordered_store, t!("datastores-ordered-name")),
            (&self.ordered_min, t!("datastores-min")),
            (&self.ordered_max, t!("datastores-max")),
            (&self.ordered_key, t!("datastores-key")),
            (&self.ordered_value, t!("datastores-whole-number")),
            (&self.map_name, t!("datastores-map-name")),
            (&self.map_after, t!("datastores-keys-after")),
            (&self.map_key, t!("datastores-key")),
            (&self.map_ttl, t!("datastores-seconds")),
            (&self.map_sort_key, t!("datastores-sort-key")),
            (&self.queue_name, t!("datastores-queue-name")),
            (&self.queue_ttl, t!("datastores-seconds")),
        ] {
            input.update(cx, |s, cx| s.set_placeholder(placeholder, window, cx));
        }
    }

    pub(super) fn new(
        window: &mut Window,
        subscriptions: &mut Vec<Subscription>,
        cx: &mut Context<DataStoresWindow>,
    ) -> Self {
        let mut line = |field: Field, placeholder: &'static str, value: &'static str| {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            });
            subscriptions.push(
                cx.subscribe(&input, move |this, _, event: &InputEvent, cx| {
                    this.on_input(field, event, cx)
                }),
            );
            input
        };
        let store_search = line(Field::StoreSearch, t!("datastores-store-search"), "");
        let scope = line(Field::Scope, "global", "global");
        let key_search = line(Field::KeySearch, t!("datastores-key-prefix"), "");
        let new_key = line(Field::NewKey, t!("datastores-new-key"), "");
        let users = line(Field::Users, t!("datastores-users"), "");
        let increment = line(Field::Increment, "1", "1");
        let ordered_store = line(Field::OrderedStore, t!("datastores-ordered-name"), "");
        let ordered_scope = line(Field::OrderedScope, "global", "global");
        let ordered_min = line(Field::OrderedMin, t!("datastores-min"), "");
        let ordered_max = line(Field::OrderedMax, t!("datastores-max"), "");
        let ordered_key = line(Field::OrderedKey, t!("datastores-key"), "");
        let ordered_value = line(Field::OrderedValue, t!("datastores-whole-number"), "");
        let map_name = line(Field::MapName, t!("datastores-map-name"), "");
        let map_after = line(Field::MapAfter, t!("datastores-keys-after"), "");
        let map_key = line(Field::MapKey, t!("datastores-key"), "");
        let map_ttl = line(Field::MapTtl, t!("datastores-seconds"), "3600");
        let map_sort_key = line(Field::MapSortKey, t!("datastores-sort-key"), "");
        let queue_name = line(Field::QueueName, t!("datastores-queue-name"), "");
        let queue_count = line(Field::QueueCount, "10", "10");
        let queue_invisibility = line(Field::QueueInvisibility, "30", "30");
        let queue_priority = line(Field::QueuePriority, "0", "0");
        let queue_ttl = line(Field::QueueTtl, t!("datastores-seconds"), "3600");
        let mut area = |field: Field, rows: usize| {
            let input = cx.new(|cx| {
                let mut state = TextareaState::new(window, cx).rows(rows);
                // The field draws its own frame; the editor's current-line
                // band inside it read as a second box.
                let fill = crate::tokens::field_select().into();
                state.set_surface_colors(fill, fill, cx);
                state
            });
            subscriptions.push(
                cx.subscribe(&input, move |this, _, event: &InputEvent, cx| {
                    this.on_input(field, event, cx)
                }),
            );
            input
        };
        Inputs {
            store_search,
            scope,
            key_search,
            new_key,
            value: area(Field::Value, 14),
            users,
            attributes: area(Field::Attributes, 3),
            increment,
            ordered_store,
            ordered_scope,
            ordered_min,
            ordered_max,
            ordered_key,
            ordered_value,
            map_name,
            map_after,
            map_key,
            map_value: area(Field::MapValue, 8),
            map_ttl,
            map_sort_key,
            queue_name,
            queue_count,
            queue_invisibility,
            queue_data: area(Field::QueueData, 4),
            queue_priority,
            queue_ttl,
        }
    }
}
