//! Several real clients in one sandbox Play, Studio's Server & Clients on
//! the real Roblox client: Test › Players picks how many.
//!
//! Roblox ends the first session when one account joins a second time
//! (error 273), so the second client plays as another account signed in
//! under Settings › Account. The first plays as whoever its app is signed
//! in as, like a lone Play. Sober runs one copy at a time, so the second
//! client opens in Roséline (`Launcher::beside`). Once its probe says which
//! server it is in (`Hello`'s JobId) and who it is (`Joined`), each other
//! client gets a join ticket for its account (`authentication_ticket`) and
//! opens `ticket_join_uri` pinned to that JobId, so all of them land in the
//! same server. They embed in the same place as the first, one shown at a
//! time: Test › Players switches which.
//!
//! The view switch swaps the shown client's window into `Session`, so
//! everything that follows the embedded window (its rect, popups' holes,
//! keyboard focus, the MCP input tools) follows the shown client.

use gpui_kit::*;
use rbx_play::launch::ClientProcess;

use super::session::rbx_play_rect::Rect;
use super::PLAY_SOURCE;
use crate::command_bar::Feedback;
use crate::key_store::accounts::Account;
use crate::shell::Shell;

mod launch;

/// The most clients a sandbox Play starts: Sober and Roséline, one copy
/// each. A client on a baseplate took 0.8 of a core and 0.95 GB here, so
/// the machine has room for more; the clients are the limit.
pub(crate) const MAX_CLIENTS: usize = 2;

/// One client after the first.
pub(in crate::shell) struct ExtraClient {
    /// Its number in Output and in the switcher, from 2.
    pub(super) number: u8,
    pub(super) account: Account,
    client: ClientProcess,
    #[cfg(any(target_os = "linux", windows))]
    view: View,
}

/// An embedded client window and what follows it.
#[cfg(any(target_os = "linux", windows))]
#[derive(Default)]
struct View {
    embedded: Option<rbx_play::embed::Embedded>,
    last_rect: Option<Rect>,
}

/// The clients of the running Play beyond the first.
#[derive(Default)]
pub(in crate::shell) struct Clients {
    /// How many clients this Play starts, the first included.
    pub(in crate::shell) wanted: usize,
    pub(super) extra: Vec<ExtraClient>,
    /// The client on show, from 1 (the first).
    pub(in crate::shell) shown: u8,
    /// The other clients were started (or found unable to).
    launched: bool,
    /// Bumped on every Play, so a launch from an earlier one notices.
    generation: u64,
}

impl Clients {
    /// Number `client` (from 1) of this Play for a message from `user_id`,
    /// once several clients play; `None` for a lone client and for players
    /// Play didn't start.
    pub(super) fn number(&self, user_id: Option<u64>, first: Option<u64>) -> Option<u8> {
        if self.wanted < 2 {
            return None;
        }
        let user_id = user_id?;
        if first == Some(user_id) {
            return Some(1);
        }
        self.extra
            .iter()
            .find(|extra| extra.account.user_id == user_id)
            .map(|extra| extra.number)
    }

    /// The switcher's entries: number and label, the first client first.
    pub(in crate::shell) fn entries(&self, first: Option<String>) -> Vec<(u8, String)> {
        let mut entries = vec![(1, first.unwrap_or_default())];
        entries.extend(
            self.extra
                .iter()
                .map(|extra| (extra.number, extra.account.label())),
        );
        entries
    }
}

/// The accounts the clients after the first play as: `count` signed-in
/// accounts, each a different user, none the first client's.
pub(super) fn pick_accounts(
    accounts: &[Account],
    first: Option<u64>,
    count: usize,
) -> Vec<Account> {
    let mut picked: Vec<Account> = Vec::new();
    for account in accounts {
        if picked.len() == count {
            break;
        }
        if Some(account.user_id) != first && picked.iter().all(|p| p.user_id != account.user_id) {
            picked.push(account.clone());
        }
    }
    picked
}

impl Shell {
    /// A Play is starting: how many clients it runs.
    pub(super) fn play_clients_begin(&mut self) {
        let generation = self.play.clients.generation + 1;
        self.play.clients = Clients {
            wanted: self.play.live.local.players.clamp(1, MAX_CLIENTS),
            shown: 1,
            generation,
            ..Clients::default()
        };
    }

    /// Whether this Play may open clients in a second app (Roséline beside
    /// Sober), so a copy of it already running matters: more than one
    /// client asked for and an account signed in to play them as.
    pub(super) fn play_opens_extra_clients(&self) -> bool {
        self.play.live.local.players.min(MAX_CLIENTS) > 1
            && !crate::key_store::accounts().accounts.is_empty()
    }

    /// Each poll: starts the other clients once the first is in, and drops
    /// the ones that closed.
    pub(super) fn play_clients_tick(&mut self, cx: &mut Context<Self>) {
        let first = self.play.session.as_ref().and_then(|s| s.presence.own_user);
        let clients = &self.play.clients;
        if !clients.launched && clients.wanted > 1 && first.is_some() && self.play.job_id.is_some()
        {
            self.play.clients.launched = true;
            self.play_launch_clients(first, cx);
        }
        let gone: Vec<u8> = self
            .play
            .clients
            .extra
            .iter()
            .filter(|extra| extra.closed())
            .map(|extra| extra.number)
            .collect();
        for number in gone {
            if self.play.clients.shown == number {
                self.play_show_client(1, cx);
            }
            let Some(at) = self
                .play
                .clients
                .extra
                .iter()
                .position(|e| e.number == number)
            else {
                continue;
            };
            let extra = self.play.clients.extra.remove(at);
            self.output.push(
                PLAY_SOURCE,
                Feedback::Output(t!(
                    "play-client-left",
                    n = number,
                    name = extra.account.label()
                )),
            );
            cx.notify();
        }
    }

    /// Shows client `number` (from 1) in the 3D view's place, hiding the
    /// one on show.
    pub(in crate::shell) fn play_show_client(&mut self, number: u8, cx: &mut Context<Self>) {
        let shown = self.play.clients.shown;
        if number == shown {
            return;
        }
        if number != 1 && !self.play.clients.extra.iter().any(|e| e.number == number) {
            return;
        }
        #[cfg(any(target_os = "linux", windows))]
        {
            // Back to the first client, then over to the one asked for: the
            // session always holds the shown window.
            if shown != 1 {
                self.play_swap_view(shown);
            }
            if number != 1 {
                self.play_swap_view(number);
            }
        }
        self.play.clients.shown = number;
        cx.notify();
    }

    /// Trades the session's window for client `number`'s: the one coming
    /// in shows at the next poll, the one going out hides, and the keyboard
    /// follows the shown one.
    #[cfg(any(target_os = "linux", windows))]
    fn play_swap_view(&mut self, number: u8) {
        let editor = self.play.main_window;
        let Some(running) = self.play.session.as_mut() else {
            return;
        };
        let Some(extra) = self
            .play
            .clients
            .extra
            .iter_mut()
            .find(|e| e.number == number)
        else {
            return;
        };
        std::mem::swap(&mut running.embedded, &mut extra.view.embedded);
        std::mem::swap(&mut running.last_rect, &mut extra.view.last_rect);
        if let Some(out) = &extra.view.embedded {
            out.hide();
        }
        running.focus = None;
        running.pointer_inside = None;
        running.hidden = true;
        if let (Some(editor), Some(embedded)) = (editor, &running.embedded) {
            running.focus = rbx_play::embed::FocusFollow::start(editor, embedded.window()).ok();
        }
    }

    /// Play is stopping: every other client closes with it.
    pub(super) fn play_clients_end(&mut self) {
        #[cfg(any(target_os = "linux", windows))]
        if self.play.clients.shown != 1 {
            let shown = self.play.clients.shown;
            self.play_swap_view(shown);
        }
        for extra in self.play.clients.extra.drain(..) {
            #[cfg(any(target_os = "linux", windows))]
            if let Some(embedded) = &extra.view.embedded {
                embedded.hide();
            }
            drop(extra);
        }
        self.play.clients.shown = 1;
        self.play.clients.generation += 1;
    }

    /// The first client's account, for the switcher.
    pub(in crate::shell) fn play_first_client_label(&self) -> Option<String> {
        let own = self.play.session.as_ref()?.presence.own_user?;
        crate::key_store::accounts()
            .accounts
            .iter()
            .find(|account| account.user_id == own)
            .map(Account::label)
    }
}

impl ExtraClient {
    /// The client quit, or its embedded window went away.
    fn closed(&self) -> bool {
        #[cfg(any(target_os = "linux", windows))]
        if self.view.embedded.as_ref().is_some_and(|e| !e.alive()) {
            return true;
        }
        self.client.exited()
    }
}

#[cfg(test)]
mod tests {
    use super::{pick_accounts, Account, Clients};

    fn account(id: u32, user_id: u64) -> Account {
        Account {
            id,
            user_id,
            name: format!("user{user_id}"),
            display_name: String::new(),
        }
    }

    #[test]
    fn other_clients_play_as_other_users_than_the_first() {
        let accounts = [
            account(0, 10),
            account(1, 20),
            account(2, 20),
            account(3, 30),
        ];
        let picked = pick_accounts(&accounts, Some(10), 3);
        let users: Vec<u64> = picked.iter().map(|a| a.user_id).collect();
        assert_eq!(users, [20, 30]);
        assert_eq!(pick_accounts(&accounts, Some(10), 1)[0].id, 1);
        assert!(pick_accounts(&accounts, None, 0).is_empty());
    }

    #[test]
    fn a_lone_client_is_not_numbered() {
        let clients = Clients {
            wanted: 1,
            ..Clients::default()
        };
        assert_eq!(clients.number(Some(10), Some(10)), None);
    }

    #[test]
    fn numbers_follow_the_first_client_and_the_accounts() {
        let clients = Clients {
            wanted: 3,
            ..Clients::default()
        };
        assert_eq!(clients.number(Some(10), Some(10)), Some(1));
        assert_eq!(clients.number(Some(99), Some(10)), None);
        assert_eq!(clients.number(None, Some(10)), None);
    }
}
