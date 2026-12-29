//! Which login is which player, on disk. A company's name and its id for
//! the player are all there is of a login: no name, no email, no token.
//!
//! A device is known by its whole public key. The `UserId` made from one is
//! 52 bits, few enough that somebody with a lot of time could find another
//! key with the same: so the number alone never opens an account.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

use rbx_player::together::Login;
use serde::{Deserialize, Serialize};

use crate::random;

pub const FILE: &str = "accounts.json";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// `google:1234` → the player.
    logins: BTreeMap<String, i64>,
    /// A device's key → the player it is, where that isn't the one the key
    /// makes, or has a login.
    devices: BTreeMap<String, i64>,
    /// Players whose progress was left for the account's, by the account.
    /// It goes when the account does.
    behind: BTreeMap<i64, BTreeSet<i64>>,
    /// Players whose saves the game's scripts still have to delete.
    deleting: BTreeSet<i64>,
}

impl Kept {
    fn has_login(&self, user: i64) -> bool {
        self.logins.values().any(|id| *id == user)
    }

    /// Whether `user` is somebody already, so no other key may be them.
    fn taken(&self, user: i64) -> bool {
        self.has_login(user)
            || self.devices.values().any(|id| *id == user)
            || self.behind.values().any(|ids| ids.contains(&user))
            || self.deleting.contains(&user)
    }

    fn fresh(&self) -> i64 {
        loop {
            let id = random::user_id();
            if !self.taken(id) {
                return id;
            }
        }
    }

    /// Puts what `from` left behind, and `from` itself, behind `to`.
    fn leave_behind(&mut self, from: i64, to: i64) {
        let mut ids = self.behind.remove(&from).unwrap_or_default();
        ids.insert(from);
        ids.remove(&to);
        self.behind.entry(to).or_default().extend(ids);
    }
}

pub struct Book {
    file: PathBuf,
    kept: Kept,
}

fn name(login: Login, subject: &str) -> String {
    format!("{}:{subject}", login.name().to_lowercase())
}

impl Book {
    /// The one in `file`, empty when there is none. One that can't be read
    /// is an error: starting over would lose everybody's account.
    pub fn open(file: PathBuf) -> Result<Book, String> {
        let kept = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|why| why.to_string()),
            Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(Kept::default()),
            Err(why) => Err(why.to_string()),
        };
        match kept {
            Ok(kept) => Ok(Book { file, kept }),
            Err(why) => Err(format!(
                "{} can't be read ({why}). Put a backup in its place, or move it away to start \
                 with no accounts",
                file.display()
            )),
        }
    }

    /// Changes it on disk first: what players are told is so stays so.
    fn change<T>(&mut self, with: impl FnOnce(&mut Kept) -> T) -> io::Result<T> {
        let mut kept = self.kept.clone();
        let out = with(&mut kept);
        let bytes = serde_json::to_vec_pretty(&kept)?;
        crate::keep::whole(&self.file, &bytes)?;
        self.kept = kept;
        Ok(out)
    }

    /// Which player the device with `key` is; `native` is the one the key
    /// makes.
    pub fn who(&mut self, key: &str, native: i64) -> io::Result<i64> {
        if let Some(user) = self.kept.devices.get(key) {
            return Ok(*user);
        }
        if !self.kept.taken(native) {
            return Ok(native);
        }
        self.change(|kept| {
            let id = kept.fresh();
            kept.devices.insert(key.to_owned(), id);
            id
        })
    }

    pub fn logins(&self, user: i64) -> Vec<Login> {
        let theirs = |login: &Login| {
            let start = name(*login, "");
            let mut all = self.kept.logins.iter();
            all.any(|(name, id)| *id == user && name.starts_with(&start))
        };
        Login::ALL.into_iter().filter(theirs).collect()
    }

    pub fn owner(&self, login: Login, subject: &str) -> Option<i64> {
        self.kept.logins.get(&name(login, subject)).copied()
    }

    /// The login nobody has is `user`'s from now on, who is on the device
    /// with `key`.
    pub fn link(&mut self, key: &str, user: i64, login: Login, subject: &str) -> io::Result<()> {
        self.change(|kept| {
            kept.logins.insert(name(login, subject), user);
            kept.devices.insert(key.to_owned(), user);
        })
    }

    /// The device with `key` is `account` now. `user`, who it was, stays
    /// behind if nothing else leads to them.
    pub fn enter(&mut self, key: &str, user: i64, account: i64) -> io::Result<()> {
        self.change(|kept| {
            kept.devices.insert(key.to_owned(), account);
            let elsewhere = kept.has_login(user) || kept.devices.values().any(|id| *id == user);
            if !elsewhere {
                kept.leave_behind(user, account);
            }
        })
    }

    /// `account`'s logins and devices are `user`'s now, who is on the device
    /// with `key`.
    pub fn replace(&mut self, key: &str, user: i64, account: i64) -> io::Result<()> {
        self.change(|kept| {
            let ids = kept.logins.values_mut().chain(kept.devices.values_mut());
            ids.filter(|id| **id == account).for_each(|id| *id = user);
            kept.devices.insert(key.to_owned(), user);
            kept.leave_behind(account, user);
        })
    }

    /// The device with `key` is a guest again: the one it was before, or a
    /// new one.
    pub fn leave(&mut self, key: &str, native: i64) -> io::Result<i64> {
        self.change(|kept| {
            if let Some(account) = kept.devices.remove(key) {
                if let Some(behind) = kept.behind.get_mut(&account) {
                    behind.remove(&native);
                }
            }
            kept.behind.retain(|_, ids| !ids.is_empty());
            if !kept.taken(native) {
                return native;
            }
            let id = kept.fresh();
            kept.devices.insert(key.to_owned(), id);
            id
        })
    }

    /// `user`'s account is gone: its logins, and everybody it left behind.
    /// Every device it was on is a new guest. The saves are the game's own
    /// scripts' to delete: see [`Book::deleting`].
    pub fn delete(&mut self, user: i64) -> io::Result<()> {
        self.change(|kept| {
            kept.logins.retain(|_, id| *id != user);
            kept.deleting.insert(user);
            let behind = kept.behind.remove(&user).unwrap_or_default();
            kept.deleting.extend(behind);
            let theirs = |(key, id): (&String, &i64)| (*id == user).then(|| key.clone());
            let keys: Vec<String> = kept.devices.iter().filter_map(theirs).collect();
            for key in keys {
                let id = kept.fresh();
                kept.devices.insert(key, id);
            }
        })
    }

    pub fn deleting(&self) -> impl Iterator<Item = i64> + '_ {
        self.kept.deleting.iter().copied()
    }

    /// The scripts deleted what they had of `user`.
    pub fn deleted(&mut self, user: i64) -> io::Result<()> {
        if !self.kept.deleting.contains(&user) {
            return Ok(());
        }
        self.change(|kept| {
            kept.deleting.remove(&user);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOGLE: Login = Login::Google;

    fn book() -> (tempfile::TempDir, Book) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::open(dir.path().join(FILE)).unwrap();
        (dir, book)
    }

    #[test]
    fn the_same_login_is_the_same_player_on_every_device_and_after_a_restart() {
        let (dir, mut book) = book();
        assert_eq!(book.who("phone", 1).unwrap(), 1);
        book.link("phone", 1, GOOGLE, "ann").unwrap();
        assert_eq!(book.logins(1), [GOOGLE]);
        // Another device, with nothing worth keeping.
        book.enter("laptop", 2, 1).unwrap();
        let mut book = Book::open(dir.path().join(FILE)).unwrap();
        assert_eq!(book.who("phone", 1).unwrap(), 1);
        assert_eq!(book.who("laptop", 2).unwrap(), 1);
        assert_eq!(book.owner(GOOGLE, "ann"), Some(1));
        assert_eq!(book.owner(GOOGLE, "bob"), None);
        assert_eq!(book.owner(Login::Discord, "ann"), None);
    }

    #[test]
    fn a_key_that_makes_somebodys_number_isnt_them() {
        let (_dir, mut book) = book();
        book.link("phone", 1, GOOGLE, "ann").unwrap();
        let other = book.who("forged", 1).unwrap();
        assert_ne!(other, 1);
        assert_eq!(book.who("forged", 1).unwrap(), other, "and stays who it is");
    }

    #[test]
    fn logging_out_brings_the_guest_back() {
        let (_dir, mut book) = book();
        book.link("phone", 1, GOOGLE, "ann").unwrap();
        book.enter("laptop", 2, 1).unwrap();
        assert_eq!(book.leave("laptop", 2).unwrap(), 2);
        assert_eq!(book.who("laptop", 2).unwrap(), 2);
        // The phone's first guest became the account, so it's a new one.
        let guest = book.leave("phone", 1).unwrap();
        assert_ne!(guest, 1);
        assert_eq!(book.who("phone", 1).unwrap(), guest);
        assert_eq!(book.owner(GOOGLE, "ann"), Some(1), "to come back to");
    }

    #[test]
    fn keeping_this_devices_progress_moves_the_login_to_it() {
        let (_dir, mut book) = book();
        book.link("phone", 1, GOOGLE, "ann").unwrap();
        book.replace("laptop", 2, 1).unwrap();
        assert_eq!(book.who("phone", 1).unwrap(), 2);
        assert_eq!(book.who("laptop", 2).unwrap(), 2);
        assert_eq!(book.owner(GOOGLE, "ann"), Some(2));
    }

    #[test]
    fn deleting_takes_the_login_and_all_that_was_left_behind() {
        let (dir, mut book) = book();
        book.link("phone", 1, GOOGLE, "ann").unwrap();
        book.enter("laptop", 2, 1).unwrap();
        book.delete(1).unwrap();
        assert_eq!(book.owner(GOOGLE, "ann"), None);
        let mut book = Book::open(dir.path().join(FILE)).unwrap();
        assert_eq!(book.deleting().collect::<Vec<_>>(), [1, 2]);
        let phone = book.who("phone", 1).unwrap();
        assert!(phone != 1 && phone != 2);
        assert_ne!(phone, book.who("laptop", 2).unwrap());
        book.deleted(1).unwrap();
        assert_eq!(book.deleting().collect::<Vec<_>>(), [2]);
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(!text.contains("ann"), "{text}");
    }

    #[test]
    fn a_damaged_file_isnt_started_over() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        std::fs::write(&file, "{\"logins\":").unwrap();
        assert!(Book::open(file).err().unwrap().contains("backup"));
    }
}
