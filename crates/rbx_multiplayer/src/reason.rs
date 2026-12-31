//! Why a connection didn't happen, or stopped.

use std::fmt;

/// Sent as a code (and [`Reason::Kicked`]'s message) when a connection
/// closes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Left on purpose.
    Left,
    HostLeft,
    Full,
    /// Another version of the player app.
    AnotherVersion,
    /// The same app, another build of the game.
    AnotherGame,
    Kicked(String),
    /// The same player came in again, from another window or machine.
    Elsewhere,
    Banned,
    /// What the other end sent made no sense.
    BadMessage,
    TooMuch,
    TooSlow,
    TimedOut,
    Unreachable,
    BadInvite,
    /// Not the end: the server wants the player in another of its rooms.
    /// Join again with this [`crate::Pass::room`].
    Moved(String),
    /// The room asked for isn't there.
    NoRoom,
    /// This game was exported for one player.
    NotAllowed,
    /// The socket didn't open.
    NoNetwork,
}

/// The longest kick message that travels.
const LONGEST: usize = 200;

impl Reason {
    pub(crate) fn code(&self) -> u32 {
        match self {
            Reason::Left => 0,
            Reason::HostLeft => 1,
            Reason::Full => 2,
            Reason::AnotherVersion => 3,
            Reason::AnotherGame => 4,
            Reason::Kicked(_) => 5,
            Reason::Elsewhere => 6,
            Reason::Banned => 7,
            Reason::BadMessage => 8,
            Reason::TooMuch => 9,
            Reason::TooSlow => 10,
            Reason::TimedOut => 11,
            Reason::Unreachable => 12,
            Reason::BadInvite => 13,
            Reason::NotAllowed => 14,
            Reason::NoNetwork => 15,
            Reason::Moved(_) => 16,
            Reason::NoRoom => 17,
        }
    }

    /// What goes with the code.
    pub(crate) fn message(&self) -> String {
        match self {
            Reason::Kicked(text) | Reason::Moved(text) => text.chars().take(LONGEST).collect(),
            _ => String::new(),
        }
    }

    pub(crate) fn from_wire(code: u64, message: &[u8]) -> Reason {
        let text = || {
            let text = String::from_utf8_lossy(message);
            let plain = text.chars().filter(|c| !c.is_control());
            plain.take(LONGEST).collect()
        };
        match code {
            0 => Reason::Left,
            1 => Reason::HostLeft,
            2 => Reason::Full,
            3 => Reason::AnotherVersion,
            4 => Reason::AnotherGame,
            5 => Reason::Kicked(text()),
            6 => Reason::Elsewhere,
            7 => Reason::Banned,
            9 => Reason::TooMuch,
            10 => Reason::TooSlow,
            11 => Reason::TimedOut,
            16 => Reason::Moved(text()),
            17 => Reason::NoRoom,
            _ => Reason::BadMessage,
        }
    }
}

/// Plain words for the player.
impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Reason::Left => "You left the game",
            Reason::HostLeft => "The host closed the game",
            Reason::Full => "The game is full",
            Reason::AnotherVersion => "You and the host have different versions of the game",
            Reason::AnotherGame => "That invite is for another game or another version of it",
            Reason::Kicked(message) if message.is_empty() => "You were kicked from the game",
            Reason::Kicked(message) => message,
            Reason::Elsewhere => "You joined from somewhere else",
            Reason::Banned => "You can\u{2019}t join this game",
            Reason::BadMessage => "The connection broke",
            Reason::TooMuch => "Your game sent too much at once",
            Reason::TooSlow => "Your connection couldn\u{2019}t keep up",
            Reason::TimedOut => "The connection was lost",
            Reason::Unreachable => "Couldn\u{2019}t reach the host",
            Reason::BadInvite => "That isn\u{2019}t an invite code",
            Reason::Moved(_) => "Moving to another room",
            Reason::NoRoom => "That room is closed",
            Reason::NotAllowed => "This game is for one player",
            Reason::NoNetwork => "No network to play on",
        })
    }
}

impl std::error::Error for Reason {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_travels_comes_back_the_same() {
        for reason in [
            Reason::Left,
            Reason::HostLeft,
            Reason::Full,
            Reason::AnotherVersion,
            Reason::AnotherGame,
            Reason::Kicked("Too loud".into()),
            Reason::Elsewhere,
            Reason::Banned,
            Reason::BadMessage,
            Reason::TooMuch,
            Reason::TooSlow,
            Reason::TimedOut,
            Reason::Moved("lobby".into()),
            Reason::NoRoom,
        ] {
            let back = Reason::from_wire(reason.code().into(), reason.message().as_bytes());
            assert_eq!(back, reason);
            assert!(!reason.to_string().is_empty());
        }
        assert_eq!(Reason::from_wire(900, b"\xff\n"), Reason::BadMessage);
    }
}
