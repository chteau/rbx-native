//! The Roblox accounts this editor has signed in to, switched without
//! signing in again (Settings › Account).
//!
//! Each account's session lives in the OS credential store under its own
//! entry ([`slot_url`]); the main session entry holds a copy of the active
//! one. This index is the only plaintext part (`<config>/roblox_accounts.json`):
//! user ids and names, never a secret.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// One signed-in account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Account {
    /// Never reused within one index.
    pub(crate) id: u32,
    pub(crate) user_id: u64,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) display_name: String,
}

impl Account {
    pub(crate) fn label(&self) -> String {
        label(&self.name, &self.display_name)
    }
}

/// "Display (@name)", or the one name when they match.
pub(crate) fn label(name: &str, display_name: &str) -> String {
    if name.is_empty() || name == display_name {
        display_name.to_owned()
    } else {
        format!("{display_name} (@{name})")
    }
}

/// The index. Pure; `key_store` does the credential-store half.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Accounts {
    #[serde(default)]
    pub(crate) accounts: Vec<Account>,
    #[serde(default)]
    pub(crate) active: Option<u32>,
    /// The next id to hand out.
    #[serde(default)]
    pub(crate) next_id: u32,
}

impl Accounts {
    /// Malformed text is an empty index; an `active` naming no account is
    /// dropped.
    pub(crate) fn from_json(text: &str) -> Accounts {
        match serde_json::from_str::<Accounts>(text) {
            Ok(mut accounts) => {
                accounts.normalize();
                accounts
            }
            Err(_) => Accounts::default(),
        }
    }

    pub(crate) fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub(crate) fn load(path: &Path) -> Accounts {
        std::fs::read_to_string(path)
            .map(|text| Accounts::from_json(&text))
            .unwrap_or_default()
    }

    /// Temp file then rename, creating the directory.
    pub(crate) fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, self.to_json())?;
        std::fs::rename(&temp, path)
    }

    pub(crate) fn get(&self, id: u32) -> Option<&Account> {
        self.accounts.iter().find(|account| account.id == id)
    }

    pub(crate) fn active_account(&self) -> Option<&Account> {
        self.get(self.active?)
    }

    /// The account of `who`, added if new, renamed to `who`'s current names
    /// and made active. Returns its id.
    pub(crate) fn add_active(&mut self, who: &rbx_cloud::Account) -> u32 {
        let id = match self.accounts.iter_mut().find(|a| a.user_id == who.id) {
            Some(account) => {
                account.name = who.name.clone();
                account.display_name = who.display_name.clone();
                account.id
            }
            None => {
                let id = self.next_id;
                self.next_id = id.saturating_add(1);
                self.accounts.push(Account {
                    id,
                    user_id: who.id,
                    name: who.name.clone(),
                    display_name: who.display_name.clone(),
                });
                id
            }
        };
        self.active = Some(id);
        id
    }

    /// Removes it; removing the active one leaves none active.
    pub(crate) fn remove(&mut self, id: u32) -> Option<Account> {
        let position = self.accounts.iter().position(|account| account.id == id)?;
        let removed = self.accounts.remove(position);
        if self.active == Some(id) {
            self.active = None;
        }
        Some(removed)
    }

    /// Restores the invariants a hand-edited or older file may break: ids
    /// are never handed out twice, and `active` names a stored account.
    fn normalize(&mut self) {
        let highest_next = self
            .accounts
            .iter()
            .map(|account| account.id.saturating_add(1))
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(highest_next);
        if self.active.is_some_and(|id| self.get(id).is_none()) {
            self.active = None;
        }
    }
}

/// The credential-store entry an account's session lives under.
pub(crate) fn slot_url(id: u32) -> String {
    format!("https://www.roblox.com/rbx-native/accounts/{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(id: u64, name: &str) -> rbx_cloud::Account {
        rbx_cloud::Account {
            id,
            name: name.to_owned(),
            display_name: name.to_uppercase(),
        }
    }

    #[test]
    fn signing_in_twice_as_one_user_keeps_one_account_with_fresh_names() {
        let mut index = Accounts::default();
        let first = index.add_active(&who(7, "chee"));
        let other = index.add_active(&who(8, "alt"));
        assert_ne!(first, other);
        assert_eq!(index.add_active(&who(7, "renamed")), first);
        assert_eq!(index.accounts.len(), 2);
        assert_eq!(index.active_account().unwrap().name, "renamed");
    }

    #[test]
    fn removing_the_active_account_leaves_none_and_ids_are_not_reused() {
        let mut index = Accounts::default();
        let id = index.add_active(&who(7, "chee"));
        assert!(index.remove(id).is_some());
        assert_eq!(index.active, None);
        assert!(index.add_active(&who(9, "new")) > id);
    }

    #[test]
    fn a_damaged_file_is_an_empty_index_and_a_dangling_active_is_dropped() {
        assert_eq!(Accounts::from_json("{"), Accounts::default());
        let index = Accounts::from_json(r#"{"accounts":[{"id":4,"user_id":1}],"active":9}"#);
        assert_eq!(index.active, None);
        assert_eq!(index.next_id, 5);
    }

    #[test]
    fn the_index_holds_no_secret() {
        let mut index = Accounts::default();
        index.add_active(&who(7, "chee"));
        let json = index.to_json();
        assert!(!json.to_lowercase().contains("roblosecurity"));
        assert_eq!(Accounts::from_json(&json), index);
    }

    #[test]
    fn labels_name_both_names_only_when_they_differ() {
        let account = |name: &str, display: &str| Account {
            id: 0,
            user_id: 1,
            name: name.into(),
            display_name: display.into(),
        };
        assert_eq!(account("chee", "Chee").label(), "Chee (@chee)");
        assert_eq!(account("Chee", "Chee").label(), "Chee");
    }
}
