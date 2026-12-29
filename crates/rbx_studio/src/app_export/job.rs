//! What the export window does off the screen's thread: finds the assets
//! that may go along, then makes the app.

use std::path::PathBuf;

use rbx_cloud::Client;
use rbx_player::bundle::clean_title;
use rbx_player::export::{self, ExportError, Request, Target};
use rbx_player::policy::Claims;
use rbx_player::report::Report;
use rbx_sim::own::Style;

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
    /// The app to make; `None` only looks at the assets.
    pub(crate) app: Option<App>,
}

pub(crate) struct App {
    pub(crate) target: Target,
    pub(crate) title: String,
    pub(crate) id: Option<String>,
    pub(crate) icon: Option<PathBuf>,
    pub(crate) style: Style,
    pub(crate) out: PathBuf,
    pub(crate) replace: bool,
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
}

pub(crate) enum Problem {
    /// An earlier export is where this one goes.
    Exists(PathBuf),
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
    /// Where the app is, if one was asked for.
    pub(crate) app: Result<Option<PathBuf>, Problem>,
}

pub(crate) fn run(job: Job, mut said: impl FnMut(Doing)) -> Outcome {
    let Job {
        place,
        beside,
        universe,
        mut claims,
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
    let made = match app {
        Some(app) => make(&place, &claims, &app, &mut said).map(Some),
        None => Ok(None),
    };
    let report = export::check(&place, &claims).unwrap_or_default();
    Outcome {
        found: Some(Found {
            claims,
            report,
            failed,
            asked,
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
    app: &App,
    said: &mut impl FnMut(Doing),
) -> Result<PathBuf, Problem> {
    let icon = match &app.icon {
        Some(path) => std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?,
        None => Vec::new(),
    };
    let key = crate::settings::default_config_dir()
        .ok_or(t!("appexport-player-no-folder").to_owned())?
        .join("android-signing-key.pem");
    said(Doing::Player);
    let player = players::fetch(app.target)?;
    said(Doing::Writing);
    let made = export::export(&Request {
        place,
        player: &player,
        target: app.target,
        out: &app.out,
        title: &clean_title(&app.title),
        icon: &icon,
        id: app.id.as_deref(),
        key: &key,
        style: app.style,
        replace: app.replace,
        claims,
    });
    match made {
        Ok((path, _)) => Ok(path),
        Err(ExportError::Exists(path)) => Err(Problem::Exists(path)),
        Err(err) => Err(Problem::Other(err.to_string())),
    }
}
