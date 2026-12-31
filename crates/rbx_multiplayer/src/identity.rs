//! Who a player is, with no account: a key made on first start and kept
//! beside the saves. The connection proves it, so nobody can come in as
//! somebody else, and each game has its own, so two games can't tell it's
//! the same person.

use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;
use std::sync::Arc;

use iroh::{PublicKey, SecretKey};

/// The first number a key can give. Roblox's own ids are around ten digits;
/// these have sixteen, and stay under 2^53, where a Luau number still tells
/// neighbours apart.
pub const FIRST_ID: i64 = 1 << 52;

/// The longest display name, in characters.
pub const NAME_LENGTH: usize = 20;

/// The key, and the lock that says it's in use.
#[derive(Clone)]
pub struct Identity(pub(crate) SecretKey, Option<Arc<File>>);

/// Windows of one game open at once with a player each.
const WINDOWS: usize = 8;

impl Identity {
    /// This machine's player, kept in `folder`. A second window of the same
    /// game is a second player, always the same one: how a developer tries
    /// their game with themselves.
    pub fn kept(folder: &Path) -> io::Result<Identity> {
        std::fs::create_dir_all(folder)?;
        for n in 1..=WINDOWS {
            let name = match n {
                1 => "player".to_owned(),
                n => format!("player-{n}"),
            };
            let mut options = File::options();
            options.write(true).create(true).truncate(false);
            let lock = options.open(folder.join(format!("{name}.lock")))?;
            let mut identity = match lock.try_lock() {
                Err(TryLockError::WouldBlock) => continue,
                // A file system without locks: one player it is.
                Err(TryLockError::Error(_)) => return Identity::at(&folder.join("player.key")),
                Ok(()) => Identity::at(&folder.join(format!("{name}.key")))?,
            };
            identity.1 = Some(Arc::new(lock));
            return Ok(identity);
        }
        Ok(Identity::fleeting())
    }

    /// The part others may know, as [`crate::Ticket`]s write it.
    pub fn key(&self) -> String {
        crate::ticket::base32(self.0.public().as_bytes())
    }

    /// The key kept at `path`, made and saved if there is none. A file that
    /// isn't one is an error, not a new player: their saves hang on it.
    pub fn at(path: &Path) -> io::Result<Identity> {
        match std::fs::read(path) {
            Ok(bytes) => {
                let bytes: [u8; 32] = (bytes.as_slice().try_into())
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not a player key"))?;
                Ok(Identity(SecretKey::from_bytes(&bytes), None))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let made = Identity::fleeting();
                if let Some(folder) = path.parent() {
                    std::fs::create_dir_all(folder)?;
                }
                keep(path, &made.0.to_bytes())?;
                Ok(made)
            }
            Err(e) => Err(e),
        }
    }

    /// One for this run only.
    pub fn fleeting() -> Identity {
        Identity(SecretKey::generate(), None)
    }

    pub fn user_id(&self) -> i64 {
        user_id(&self.0.public())
    }
}

/// Written whole beside `path` first, for its owner alone.
fn keep(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let part = path.with_extension("part");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&part)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&part, path)
}

/// The `Player.UserId` of whoever holds `key`: the same on every machine.
pub fn user_id(key: &PublicKey) -> i64 {
    let digest = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest.as_ref()[..8]);
    let low = u64::from_le_bytes(first) & ((1 << 52) - 1);
    FIRST_ID + low as i64
}

/// `name` as other players see it: one line, no tricks with invisible or
/// direction-changing characters, at most [`NAME_LENGTH`]. "Player" when
/// nothing is left.
pub fn clean_name(name: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c as u32,
                0x00AD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x3164 | 0xFEFF
                | 0xFFA0 | 0x180B..=0x180F | 0x200B..=0x200F | 0x2028..=0x202E
                | 0x2060..=0x206F | 0xFFF0..=0xFFFB | 0xE0000..=0xE0FFF)
            // The markup rich text reads.
            || matches!(c, '<' | '>')
    };
    // A line break still parts two words.
    let shown: String = (name.chars())
        .filter(|c| c.is_whitespace() || !hidden(*c))
        .collect();
    let words: Vec<&str> = shown.split_whitespace().collect();
    let cut: String = words.join(" ").chars().take(NAME_LENGTH).collect();
    match cut.trim() {
        "" => "Player".to_owned(),
        name => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_gives_one_id_no_roblox_player_has_and_luau_counts_exactly() {
        for _ in 0..200 {
            let id = Identity::fleeting().user_id();
            assert!((FIRST_ID..1 << 53).contains(&id));
            assert_eq!(id as f64 as i64, id);
        }
        let who = Identity::fleeting();
        assert_eq!(who.user_id(), who.clone().user_id());
    }

    #[test]
    fn a_key_is_kept_and_a_broken_one_isnt_replaced() {
        let folder = std::env::temp_dir().join(format!("rbx-identity-{}", std::process::id()));
        let first = Identity::kept(&folder).unwrap().user_id();
        let again = Identity::kept(&folder).unwrap();
        assert_eq!(again.user_id(), first);
        // Two windows at once.
        let second = Identity::kept(&folder).unwrap();
        assert_ne!(second.user_id(), first);
        drop((again, second));
        std::fs::write(folder.join("player.key"), b"short").unwrap();
        assert!(Identity::kept(&folder).is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn names_are_one_plain_line() {
        assert_eq!(clean_name("  Ana \n Lee "), "Ana Lee");
        assert_eq!(clean_name("\u{202E}evil\u{200B}"), "evil");
        assert_eq!(clean_name("<b>Bo</b>"), "bBo/b");
        assert_eq!(clean_name("\u{200B}\t"), "Player");
        assert_eq!(clean_name(&"x".repeat(50)).chars().count(), NAME_LENGTH);
        assert_eq!(clean_name("J\u{fc}rgen"), "J\u{fc}rgen");
    }
}
