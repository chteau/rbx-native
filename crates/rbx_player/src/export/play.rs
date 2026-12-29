//! Exporting a game to be played with others: what the players' copy leaves
//! out, and the server's folder.

use std::path::Path;

use rbx_assets::AssetRef;
use rbx_multiplayer::{Identity, Ticket};
use sha2::{Digest, Sha256};

use super::{save, save_program, ExportError, Target, SIDECAR};
use crate::bundle::{self, Bundle, BundleError, Meta};
use crate::together::{Login, Mode, Server, Together, MOST_SEATS};

/// The server's own key, in its folder. Its players' copies know it by the
/// other half: a server without it isn't the one they look for.
pub const SERVER_KEY: &str = "server.key";

/// How the game is to be played with others.
pub struct Play<'a> {
    pub mode: Mode,
    /// Players at once, 1 to [`MOST_SEATS`].
    pub seats: u16,
    /// For [`Mode::Server`], the servers in the players' menu, each
    /// `address:port` or `name=address:port`. One with a key of its own is
    /// written `key@address:port`, as it says when it starts.
    pub servers: &'a [String],
    /// `https://` addresses of the developer's relays.
    pub relays: &'a [String],
    /// `rbxserver` for the machine the server runs on, to put in its
    /// folder.
    pub program: Option<&'a Path>,
    /// Where the server's key is kept between exports, made if needed.
    pub key: &'a Path,
    /// For [`Mode::Server`], the logins players are offered. The server's
    /// own settings have to have them too.
    pub logins: &'a [Login],
}

/// The game files of one export.
pub(super) struct Bundles {
    /// The players'.
    pub game: Vec<u8>,
    /// The server's, for a game played on one.
    pub server: Option<Vec<u8>>,
}

/// Writes the players' game file, and the server's when there is one: then
/// the players' has nothing only a server may have.
pub(super) fn bundles(
    meta: &Meta,
    place: &[u8],
    assets: &[(AssetRef, Vec<u8>)],
) -> Result<Bundles, ExportError> {
    let whole = bundle::write(meta, place, assets)?;
    if meta.together.mode != Mode::Server {
        return Ok(Bundles {
            game: whole,
            server: None,
        });
    }
    let mut dom = rbx_sim::load::parse_place(place).map_err(ExportError::Place)?;
    rbx_sim::keep_for_clients(&mut dom);
    let place = rbx_binary::serialize(&dom).map_err(|err| ExportError::Place(err.to_string()))?;
    Ok(Bundles {
        game: bundle::write(meta, &place, assets)?,
        server: Some(whole),
    })
}

impl Play<'_> {
    /// The logins of a copy for `target`. Where Apple decides what is let
    /// in, theirs has to be beside any other (App Review Guidelines, 4.8).
    pub fn logins_on(&self, target: Target) -> Vec<Login> {
        if self.mode != Mode::Server || self.logins.is_empty() {
            return Vec::new();
        }
        let offered = |login: &Login| {
            self.logins.contains(login) || (target == Target::Ios && *login == Login::Apple)
        };
        Login::ALL.into_iter().filter(offered).collect()
    }

    pub(super) fn together(
        &self,
        id: &str,
        place: &[u8],
        target: Target,
    ) -> Result<Together, ExportError> {
        if self.mode == Mode::Solo {
            return Ok(Together::default());
        }
        let wrong = |why: String| Err(ExportError::Play(why));
        if !(1..=MOST_SEATS).contains(&self.seats) {
            return wrong(format!("it takes 1 to {MOST_SEATS} players"));
        }
        if self.mode != Mode::Server && !self.logins.is_empty() {
            return wrong("players only log in to games on your server".to_owned());
        }
        if let Some(url) = self.relays.iter().find(|url| !url.starts_with("https://")) {
            return wrong(format!("{url} isn't a relay's https:// address"));
        }
        let mut servers = Vec::new();
        if self.mode == Mode::Server {
            let own = self.identity()?.key();
            for given in self.servers {
                servers.push(server(given, &own)?);
            }
        }
        Ok(Together {
            mode: self.mode,
            seats: self.seats,
            id: id.to_owned(),
            build: Sha256::digest(place).into(),
            servers,
            relays: self.relays.to_vec(),
            logins: self.logins_on(target),
        })
    }

    fn identity(&self) -> Result<Identity, ExportError> {
        Identity::at(self.key).map_err(|source| ExportError::Read {
            path: self.key.to_owned(),
            source,
        })
    }

    pub(super) fn save_server(&self, folder: &Path, game: &[u8]) -> Result<(), ExportError> {
        let read = |path: &Path| {
            std::fs::read(path).map_err(|source| ExportError::Read {
                path: path.to_owned(),
                source,
            })
        };
        save(&folder.join(SIDECAR), game)?;
        self.identity()?;
        let key = folder.join(SERVER_KEY);
        save(&key, &read(self.key)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Whoever reads it can pass for the server.
            let _ = std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600));
        }
        if let Some(program) = self.program {
            let name = program.file_name().unwrap_or("rbxserver".as_ref());
            save_program(&folder.join(name), &read(program)?)?;
        }
        Ok(())
    }
}

/// A server as it was typed; `own` is the key of the one exported here.
fn server(given: &str, own: &str) -> Result<Server, ExportError> {
    let (name, place) = match given.split_once('=') {
        Some((name, place)) => (name.trim(), place.trim()),
        None => ("", given.trim()),
    };
    let ticket: Option<Ticket> = match place.contains(['@', ':']) {
        true if place.contains('@') => place.parse().ok(),
        true => format!("{own}@{place}").parse().ok(),
        // An invite as the server printed it.
        false => place.parse().ok(),
    };
    let ticket = ticket.ok_or_else(|| {
        ExportError::Play(format!(
            "{given} isn't a server: write address:port, like play.example.com:7777"
        ))
    })?;
    Ok(Server {
        name: match name {
            "" => "Server".to_owned(),
            name => bundle::clean_title(name),
        },
        ticket,
    })
}

/// The server's game file in `folder`, or why there is none to run.
pub fn server_bundle(folder: &Path) -> Result<Bundle, BundleError> {
    Bundle::open(&folder.join(SIDECAR))
}
