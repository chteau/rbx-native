//! The first two messages: who is asking, for which game, and yes. A no is
//! the connection closing with a [`Reason`].

use iroh::endpoint::{RecvStream, SendStream};

use crate::Reason;

/// Never changes: what does is in [`Hello`], where a mismatch can be told
/// apart from a broken network.
pub(crate) const ALPN: &[u8] = b"rbxnative/play";

/// The version of this crate's own part.
const VERSION: u16 = 1;

/// The most a first message holds.
const LONGEST: usize = 1024;

/// Which game, and which build of it: both ends must have the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameId {
    /// The export's id or title.
    pub id: String,
    /// Of the parts both a guest's copy and the host's have.
    pub checksum: [u8; 32],
}

/// Who a guest says they are; their key is the connection's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    pub game: GameId,
    pub name: String,
    /// One room of the server by name; empty for whichever it picks.
    pub room: String,
}

/// What a guest came for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Play(Pass),
    /// Who's there, for a server list.
    Look(GameId),
}

const PLAY: u8 = 0;
const LOOK: u8 = 1;

pub(crate) fn text(out: &mut Vec<u8>, text: &str) {
    let text = &text.as_bytes()[..text.len().min(255)];
    out.push(text.len() as u8);
    out.extend(text);
}

fn head(kind: u8, game: &GameId) -> Vec<u8> {
    let mut out = VERSION.to_le_bytes().to_vec();
    out.extend(rbx_sim::WIRE_VERSION.to_le_bytes());
    out.push(kind);
    out.extend(game.checksum);
    text(&mut out, &game.id);
    out
}

impl Asked {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        match self {
            Asked::Play(pass) => {
                let mut out = head(PLAY, &pass.game);
                text(&mut out, &pass.name);
                text(&mut out, &pass.room);
                out
            }
            Asked::Look(game) => head(LOOK, game),
        }
    }

    /// The version comes first, so an old app is told that and not that its
    /// message is bad.
    pub(crate) fn read(bytes: &[u8]) -> Result<Asked, Reason> {
        let mut rest = Rest(bytes);
        let versions = (rest.take(2)?, rest.take(4)?);
        if versions
            != (
                &VERSION.to_le_bytes()[..],
                &rbx_sim::WIRE_VERSION.to_le_bytes()[..],
            )
        {
            return Err(Reason::AnotherVersion);
        }
        let kind = rest.take(1)?[0];
        let mut checksum = [0; 32];
        checksum.copy_from_slice(rest.take(32)?);
        let game = GameId {
            checksum,
            id: rest.text()?,
        };
        match kind {
            PLAY => Ok(Asked::Play(Pass {
                game,
                name: rest.text()?,
                room: rest.text()?,
            })),
            LOOK => Ok(Asked::Look(game)),
            _ => Err(Reason::BadMessage),
        }
    }
}

/// What's left to read.
pub(crate) struct Rest<'a>(pub(crate) &'a [u8]);

impl<'a> Rest<'a> {
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], Reason> {
        let (head, tail) = self.0.split_at_checked(n).ok_or(Reason::BadMessage)?;
        self.0 = tail;
        Ok(head)
    }

    pub(crate) fn number(&mut self) -> Result<u16, Reason> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub(crate) fn text(&mut self) -> Result<String, Reason> {
        let length = self.take(1)?[0];
        Ok(String::from_utf8_lossy(self.take(length.into())?).into_owned())
    }
}

/// One message on the stream: its length, then itself.
pub(crate) async fn write(send: &mut SendStream, bytes: &[u8]) -> Result<(), Reason> {
    let length = u32::try_from(bytes.len()).map_err(|_| Reason::BadMessage)?;
    let gone = |_| Reason::TimedOut;
    send.write_all(&length.to_le_bytes()).await.map_err(gone)?;
    send.write_all(bytes).await.map_err(gone)
}

/// The next message, when it's at most `most` bytes. Memory is only taken
/// as the bytes come.
pub(crate) async fn read(recv: &mut RecvStream, most: usize) -> Result<Vec<u8>, Reason> {
    let mut length = [0; 4];
    recv.read_exact(&mut length)
        .await
        .map_err(|_| Reason::TimedOut)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > most {
        return Err(Reason::BadMessage);
    }
    let mut bytes = Vec::new();
    while bytes.len() < length {
        let at = bytes.len();
        let step = (length - at).min(64 * 1024);
        bytes.resize(at + step, 0);
        (recv.read_exact(&mut bytes[at..]).await).map_err(|_| Reason::TimedOut)?;
    }
    Ok(bytes)
}

pub(crate) async fn read_asked(recv: &mut RecvStream) -> Result<Asked, Reason> {
    Asked::read(&read(recv, LONGEST).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_reads_back_and_a_cut_one_fails() {
        let game = GameId {
            id: "com.example.game".into(),
            checksum: [7; 32],
        };
        let look = Asked::Look(game.clone());
        assert_eq!(Asked::read(&look.bytes()), Ok(look));
        let pass = Asked::Play(Pass {
            game,
            name: "Ana".into(),
            room: "arena".into(),
        });
        let bytes = pass.bytes();
        assert_eq!(Asked::read(&bytes), Ok(pass));
        for n in 0..bytes.len() {
            assert!(Asked::read(&bytes[..n]).is_err());
        }
        let mut old = bytes;
        old[0] ^= 1;
        assert_eq!(Asked::read(&old), Err(Reason::AnotherVersion));
    }
}
