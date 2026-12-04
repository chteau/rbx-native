//! Runs the confirmed ordered and memory-store writes.

use gpui_kit::*;

use super::super::state::{Load, Pending};
use super::super::{fetch, DataStoresWindow, Field};

impl DataStoresWindow {
    /// Runs the ordered and memory writes; any other pending is handed back.
    pub(in super::super) fn run_pending_more(
        &mut self,
        pending: Pending,
        cx: &mut Context<Self>,
    ) -> Option<Pending> {
        let Some(universe) = self.universe_id() else {
            return match pending {
                Pending::SaveOrdered { .. }
                | Pending::IncrementOrdered { .. }
                | Pending::DeleteOrdered { .. }
                | Pending::SaveMapItem { .. }
                | Pending::DeleteMapItem { .. }
                | Pending::AddQueueItem { .. }
                | Pending::ReadQueue { .. }
                | Pending::DiscardQueue { .. } => None,
                other => Some(other),
            };
        };
        match pending {
            Pending::SaveOrdered {
                at,
                key,
                value,
                creating,
            } => {
                let done = if creating {
                    t!("datastores-created", key = key)
                } else {
                    t!("datastores-saved", key = key)
                };
                let reselect = key.clone();
                self.more_write(
                    done,
                    move || {
                        let client = fetch::client()?;
                        if creating {
                            client.create_ordered(&at, &key, value)
                        } else {
                            client.update_ordered(&at, &key, value)
                        }
                        .map(|_| ())
                        .map_err(|e| fetch::problem(&e))
                    },
                    cx,
                    move |this, (), cx| this.load_ordered_then(false, Some(reselect), cx),
                );
            }
            Pending::IncrementOrdered { at, key, amount } => {
                let done = t!("datastores-incremented-by", key = key, amount = amount);
                let reselect = key.clone();
                self.more_write(
                    done,
                    move || {
                        fetch::client()?
                            .increment_ordered(&at, &key, amount)
                            .map(|_| ())
                            .map_err(|e| fetch::problem(&e))
                    },
                    cx,
                    move |this, (), cx| this.load_ordered_then(false, Some(reselect), cx),
                );
            }
            Pending::DeleteOrdered { at, key } => {
                let done = t!("datastores-deleted", key = key);
                self.more_write(
                    done,
                    move || {
                        fetch::client()?
                            .delete_ordered(&at, &key)
                            .map_err(|e| fetch::problem(&e))
                    },
                    cx,
                    |this, (), cx| {
                        this.ordered.list.selected = None;
                        this.fill(Field::OrderedKey, "");
                        this.fill(Field::OrderedValue, "");
                        this.load_ordered(false, cx);
                    },
                );
            }
            Pending::SaveMapItem {
                map,
                key,
                write,
                creating,
            } => {
                let done = if creating {
                    t!("datastores-created", key = key)
                } else {
                    t!("datastores-saved", key = key)
                };
                self.more_write(
                    done,
                    move || {
                        let client = fetch::client()?;
                        if creating {
                            client.create_map_item(universe, &map, &key, &write)
                        } else {
                            client.update_map_item(universe, &map, &key, &write)
                        }
                        .map(|_| ())
                        .map_err(|e| fetch::problem(&e))
                    },
                    cx,
                    |this, (), cx| {
                        this.map.creating = None;
                        this.load_map(false, cx);
                    },
                );
            }
            Pending::DeleteMapItem { map, key } => {
                let done = t!("datastores-deleted", key = key);
                self.more_write(
                    done,
                    move || {
                        fetch::client()?
                            .delete_map_item(universe, &map, &key)
                            .map_err(|e| fetch::problem(&e))
                    },
                    cx,
                    |this, (), cx| this.load_map(false, cx),
                );
            }
            Pending::AddQueueItem {
                queue,
                data,
                priority,
                ttl_seconds,
            } => {
                let done = t!("datastores-queue-added", queue = queue);
                self.more_write(
                    done,
                    move || {
                        fetch::client()?
                            .add_queue_item(universe, &queue, &data, priority, ttl_seconds)
                            .map(|_| ())
                            .map_err(|e| fetch::problem(&e))
                    },
                    cx,
                    |this, (), cx| {
                        this.queue.adding = false;
                        cx.notify();
                    },
                );
            }
            Pending::ReadQueue {
                queue,
                count,
                invisibility_seconds,
            } => {
                self.queue.load = Load::Busy;
                self.writing += 1;
                cx.notify();
                self.more_request(
                    move || {
                        fetch::client()?
                            .read_queue(universe, &queue, count, invisibility_seconds)
                            .map_err(|e| fetch::problem(&e))
                    },
                    cx,
                    |this, reply, cx| {
                        this.writing = this.writing.saturating_sub(1);
                        match reply {
                            Ok(read) => {
                                let n = read.items.len();
                                let text = tn!(n, "datastores-read");
                                this.more_say(true, text);
                                this.queue.load = Load::Idle;
                                this.queue.read = Some(read);
                                this.debug_step(cx);
                            }
                            Err(problem) => {
                                this.more_say(false, fetch::describe(&problem));
                                this.queue.load = Load::Failed(problem);
                            }
                        }
                        cx.notify();
                    },
                );
            }
            Pending::DiscardQueue {
                queue,
                read_id,
                count,
            } => {
                let done = tn!(count, "datastores-discarded");
                self.more_write(
                    done,
                    move || {
                        fetch::client()?
                            .discard_queue_items(universe, &queue, &read_id)
                            .map_err(|e| fetch::problem(&e))
                    },
                    cx,
                    |this, (), cx| {
                        this.queue.read = None;
                        cx.notify();
                    },
                );
            }
            other => return Some(other),
        }
        None
    }
}
