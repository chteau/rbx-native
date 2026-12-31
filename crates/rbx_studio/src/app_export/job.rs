//! What the export window does off the screen's thread: finds the assets
//! that may go along, then makes the app.

use std::path::PathBuf;

use rbx_cloud::Client;
use rbx_player::body::Body;
use rbx_player::bundle::clean_title;
use rbx_player::export::{self, ExportError, Leak, Play, Request, Target};
use rbx_player::policy::Claims;
use rbx_player::report::Report;
use rbx_player::together::{Login, Mode};
use rbx_sim::own::Style;

use super::stores::Chosen;
use super::{gather, players, Failed, Signed, Step};

pub(crate) struct Job {
    /// The place, as a file's bytes.
    pub(crate) place: Vec<u8>,
    /// Where the files kept beside it are.
    pub(crate) beside: PathBuf,
    /// The experience it is linked to, 0 for none.
    pub(crate) universe: u64,
    /// What earlier runs downloaded, so it isn't downloaded again.
    pub(crate) claims: Claims,
    /// The marks of what looks like a key and isn't one.
    pub(crate) not_keys: Vec<String>,
    /// The app to make; `None` only looks at the assets.
    pub(crate) app: Option<App>,
}

pub(crate) struct App {
    pub(crate) target: Target,
    pub(crate) title: String,
    pub(crate) id: Option<String>,
    pub(crate) icon: Option<PathBuf>,
    pub(crate) style: Style,
    pub(crate) body: Body,
    pub(crate) play: Players,
    pub(crate) out: PathBuf,
    pub(crate) replace: bool,
    pub(crate) stores: Chosen,
}

/// How the app is played with others.
pub(crate) struct Players {
    pub(crate) mode: Mode,
    pub(crate) seats: u16,
    /// The servers in the players' menu, for [`Mode::Server`].
    pub(crate) servers: Vec<String>,
    /// The logins they offer their players.
    pub(crate) logins: Vec<Login>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doing {
    Assets(Step),
    Player,
    Writing,
}

/// What a place's assets come to.
#[derive(Default)]
pub(crate) struct Found {
    pub(crate) claims: Claims,
    pub(crate) report: Report,
    pub(crate) failed: Vec<Failed>,
    /// Whether Roblox could be asked who made what.
    pub(crate) asked: bool,
    /// Keys left in the place: no app is made while there are any.
    pub(crate) leaks: Vec<Leak>,
}

pub(crate) enum Problem {
    /// An earlier export is where this one goes.
    Exists(PathBuf),
    /// There are keys in the place: [`Found::leaks`].
    Keys,
    Other(String),
}

impl From<String> for Problem {
    fn from(why: String) -> Problem {
        Problem::Other(why)
    }
}

pub(crate) struct Outcome {
    /// `None` when even the place couldn't be read.
    pub(crate) found: Option<Found>,
    /// The app, if one was asked for.
    pub(crate) app: Result<Option<Made>, Problem>,
}

pub(crate) struct Made {
    pub(crate) path: PathBuf,
    /// Its ads are Google's test ads: nobody gave ids for that phone.
    pub(crate) tries_ads: bool,
}

pub(crate) fn run(job: Job, mut said: impl FnMut(Doing)) -> Outcome {
    let Job {
        place,
        beside,
        universe,
        mut claims,
        not_keys,
        app,
    } = job;
    claims.beside(&beside);
    let found = look(&place, universe, &mut claims, &mut said);
    let (failed, asked) = match found {
        Ok(found) => found,
        Err(why) => {
            return Outcome {
                found: None,
                app: Err(why.into()),
            }
        }
    };
    // A place that can't be read was already refused above.
    let leaks = export::leaks(&place, &not_keys).unwrap_or_default();
    let made = match app {
        Some(_) if !leaks.is_empty() => Err(Problem::Keys),
        Some(app) => make(&place, &claims, &not_keys, &app, &mut said).map(Some),
        None => Ok(None),
    };
    let report = export::check(&place, &claims).unwrap_or_default();
    Outcome {
        found: Some(Found {
            claims,
            report,
            failed,
            asked,
            leaks,
        }),
        app: made,
    }
}

/// Puts the assets that may go along in `claims`. Signed out it finds none.
fn look(
    place: &[u8],
    universe: u64,
    claims: &mut Claims,
    said: &mut impl FnMut(Doing),
) -> Result<(Vec<Failed>, bool), String> {
    let client = Client::signed_in();
    if !client.is_signed_in() {
        export::check(place, claims).map_err(|err| err.to_string())?;
        return Ok((Vec::new(), false));
    }
    let library = Signed::new(client, universe).map_err(|err| err.to_string())?;
    let failed = gather(place, &library, claims, &mut |step| {
        said(Doing::Assets(step))
    })?;
    Ok((failed, true))
}

fn make(
    place: &[u8],
    claims: &Claims,
    not_keys: &[String],
    app: &App,
    said: &mut impl FnMut(Doing),
) -> Result<Made, Problem> {
    let icon = match &app.icon {
        Some(path) => std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?,
        None => Vec::new(),
    };
    let stores = app.stores.read(app.target)?;
    let keys =
        crate::settings::default_config_dir().ok_or(t!("appexport-player-no-folder").to_owned())?;
    let key = match (app.stores.bundled(app.target), &app.stores.key) {
        (true, Some(key)) => key.clone(),
        (true, None) => keys.join(export::UPLOAD_KEY),
        (false, _) => keys.join("android-signing-key.pem"),
    };
    let title = clean_title(&app.title);
    said(Doing::Player);
    let player = players::fetch(app.target)?;
    let server = match app.play.mode {
        Mode::Server => Some(players::fetch_server(app.target)?),
        Mode::Solo | Mode::Friends => None,
    };
    let server_key = keys
        .join("servers")
        .join(format!("{}.key", export::file_name(&title)));
    let play = Play {
        mode: app.play.mode,
        seats: app.play.seats,
        servers: &app.play.servers,
        relays: &[],
        program: server.as_deref(),
        key: &server_key,
        logins: match app.play.mode {
            Mode::Server => &app.play.logins,
            Mode::Solo | Mode::Friends => &[],
        },
    };
    said(Doing::Writing);
    let made = export::export(&Request {
        place,
        player: &player,
        target: app.target,
        out: &app.out,
        title: &title,
        icon: &icon,
        id: app.id.as_deref(),
        key: &key,
        style: app.style,
        body: Some(app.body),
        replace: app.replace,
        claims,
        play: Some(&play),
        not_keys,
        stores: &stores,
    });
    match made {
        Ok((path, _)) => Ok(Made {
            path,
            tries_ads: stores.tries_ads(app.target),
        }),
        Err(ExportError::Exists(path)) => Err(Problem::Exists(path)),
        Err(ExportError::Keys(_)) => Err(Problem::Keys),
        Err(err) => Err(Problem::Other(err.to_string())),
    }
}
