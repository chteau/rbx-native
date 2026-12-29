//! Making an app out of a place: a player for the target system, with the
//! place and the assets it may carry.
//!
//! On Linux and Windows the bundle is appended to the player, one file to
//! hand out. A Mach-O's signature covers the whole file, so on macOS the
//! bundle goes in the app's `Resources` and the player stays as it was
//! signed. A phone's app is a zip around the player and the bundle: [`apk`] on
//! Android, `apple::ipa` on iOS.

use std::path::{Path, PathBuf};

mod aab;
pub mod apk;
mod apple;
mod icons;
mod jar;
mod keys;
mod play;
mod proto;
mod stores;
mod template;
mod zip;

pub use keys::Leak;
pub use play::{server_bundle, Play, SERVER_KEY};
pub use stores::{Format, Stores, Version, TEST_ADS};

use crate::body::{self, Body};
use crate::bundle::{self, BundleError, Meta};
use crate::policy::{self, Claims};
use crate::report::Report;
use crate::together::Mode;
use rbx_own as replace;
use rbx_sim::own::Style;
use template::{Flavor, Template};

/// What the developer's upload key is called where no place is given for it.
pub const UPLOAD_KEY: &str = "android-upload-key.pem";
/// The bundle's file name when it isn't inside the player.
pub const SIDECAR: &str = "game.rbxgame";
const LICENCE: &str = include_str!("../../../LICENSE");
/// What the libraries' notices are called, beside a player and in an export.
pub const LIBRARIES: &str = "THIRD-PARTY-LICENSES.html";
/// Our own licence there, which also marks a folder as an export.
/// The notices of Google's libraries, in an Android app with a store or ads.
const GOOGLES: &str = "GOOGLE-LICENSES.txt";
const OWN_LICENCE: &str = "RbxNative-LICENSE.txt";
/// An icon past this is a mistake, and slows every start.
const MAX_ICON_SIDE: u32 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Linux,
    Windows,
    MacOs,
    Android,
    Ios,
}

impl Target {
    /// The system this is running on.
    pub fn here() -> Target {
        if cfg!(windows) {
            Target::Windows
        } else if cfg!(target_os = "macos") {
            Target::MacOs
        } else {
            Target::Linux
        }
    }

    pub fn parse(name: &str) -> Option<Target> {
        Some(match name.to_ascii_lowercase().as_str() {
            "linux" => Target::Linux,
            "windows" => Target::Windows,
            "macos" => Target::MacOs,
            "android" => Target::Android,
            "ios" => Target::Ios,
            _ => return None,
        })
    }

    /// The system as people call it, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Target::Linux => "Linux",
            Target::Windows => "Windows",
            Target::MacOs => "macOS",
            Target::Android => "Android",
            Target::Ios => "iOS",
        }
    }

    /// Whether `program` starts like one of this system's.
    fn runs(self, program: &[u8]) -> bool {
        let magics: &[&[u8]] = match self {
            Target::Android => return apk::abi(program).is_some(),
            // A Linux program; an Android library is one too, but not to run.
            Target::Linux => return program.starts_with(b"\x7fELF"),
            Target::Windows => &[b"MZ"],
            Target::MacOs => return apple::for_macos(program),
            Target::Ios => return apple::for_ios(program),
        };
        magics.iter().any(|magic| program.starts_with(magic))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("the place can't be read: {0}")]
    Place(String),
    #[error("{path} is not a {system} player", path = .0.display(), system = .1.name())]
    Player(PathBuf, Target),
    #[error("{} already has a game in it; export with a plain player", .0.display())]
    Taken(PathBuf),
    #[error("the app can't be made: {0}")]
    App(String),
    #[error("the icon can't be used: {0}")]
    Icon(String),
    #[error("{0} can't be an app's id: use words of letters and digits with dots between, like com.you.game")]
    Id(String),
    #[error("{} is already there", .0.display())]
    Exists(PathBuf),
    #[error("the game can't be played together: {0}")]
    Play(String),
    #[error(
        "there are keys in the place, and whoever has the game can read them:\n  {}\nTake them \
         out: on a server of yours they belong in its server.toml. For one that is no key, say \
         --not-a-key and what is in its [ ]",
        said(.0)
    )]
    Keys(Vec<Leak>),
    #[error("{0}")]
    Stores(String),
    #[error(transparent)]
    Bundle(#[from] BundleError),
    #[error("could not write {}: {source}", .path.display())]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("could not read {}: {source}", .path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// What to export.
pub struct Request<'a> {
    /// A `.rbxl` or `.rbxlx` file's bytes.
    pub place: &'a [u8],
    /// A built player for `target`; for Android its library, or a folder of
    /// them for different processors.
    pub player: &'a Path,
    pub target: Target,
    /// The folder the app goes in, made if needed.
    pub out: &'a Path,
    pub title: &'a str,
    /// A PNG for the window and the home screen, or empty.
    pub icon: &'a [u8],
    /// What the system knows the app by (`com.you.game`), or `None` for one
    /// made of the title. An update has to have the same.
    pub id: Option<&'a str>,
    /// The file with the key Android apps are signed with, made if needed.
    /// For an app bundle it's the developer's upload key, which has to be
    /// there.
    pub key: &'a Path,
    /// The style the game's interface opens in.
    pub style: Style,
    /// The body its players have; `None` for the one the place is set to.
    pub body: Option<Body>,
    /// Whether an earlier export of the same name makes way for this one.
    pub replace: bool,
    /// The assets the user handed over as theirs.
    pub claims: &'a Claims,
    /// `None` for a game for one player.
    pub play: Option<&'a Play<'a>>,
    /// The marks of what looks like a key and isn't one: [`Leak::mark`].
    pub not_keys: &'a [String],
    /// What it sells and shows, and what the stores want of it.
    pub stores: &'a Stores,
}

fn said(leaks: &[Leak]) -> String {
    let lines: Vec<String> = leaks.iter().map(Leak::to_string).collect();
    lines.join("\n  ")
}

/// Sorts the place's assets without writing anything: what an export would
/// leave out, to show before it happens.
pub fn check(place: &[u8], claims: &Claims) -> Result<Report, ExportError> {
    Ok(sorted(place, claims)?.report)
}

fn sorted(place: &[u8], claims: &Claims) -> Result<policy::Sorted, ExportError> {
    let dom = rbx_sim::load::parse_place(place).map_err(ExportError::Place)?;
    Ok(policy::sort(&dom, claims))
}

/// The keys and passwords somebody left in the place, but for the ones
/// `not_keys` has the marks of. With any, [`export`] refuses.
pub fn leaks(place: &[u8], not_keys: &[String]) -> Result<Vec<Leak>, ExportError> {
    let dom = rbx_sim::load::parse_place(place).map_err(ExportError::Place)?;
    Ok(keys::scan(&dom, not_keys))
}

/// Writes the app and says where it is; a game played on servers gets its
/// server's folder beside it (`<name> server`). What was left out of it is in
/// the report. Nothing already in the folder is overwritten, except an
/// earlier export when [`Request::replace`] says so. A server's saves and
/// settings always stay.
pub fn export(request: &Request) -> Result<(PathBuf, Report), ExportError> {
    let sorted = sorted(request.place, request.claims)?;
    let leaks = leaks(request.place, request.not_keys)?;
    if !leaks.is_empty() {
        return Err(ExportError::Keys(leaks));
    }
    let stores = request.stores;
    let mode = request.play.map_or(Mode::Solo, |play| play.mode);
    stores
        .check(request.target, mode)
        .map_err(ExportError::Stores)?;
    if !request.icon.is_empty() {
        read_icon(request.icon).map_err(ExportError::Icon)?;
    }
    let mut players = players(request)?;
    let title = bundle::clean_title(request.title);
    let name = file_name(&title);
    let id = match request.id {
        Some(id) if is_app_id(id) => id.to_owned(),
        Some(id) => return Err(ExportError::Id(id.to_owned())),
        None => app_id(&title),
    };
    let together = match request.play {
        Some(play) => play.together(&id, request.place, request.target)?,
        None => Default::default(),
    };
    let network = together.mode != Mode::Solo;
    let server =
        (together.mode == Mode::Server).then(|| request.out.join(format!("{name} server")));
    let meta = Meta {
        title: title.clone(),
        icon: request.icon.to_vec(),
        style: request.style,
        together,
        shop: stores.shop.clone(),
        ads: stores.ads.clone(),
        kids: stores.kids,
    };
    let dressed = (request.body)
        .map(|body| body::put(request.place, body))
        .transpose()
        .map_err(ExportError::Place)?;
    let place = dressed.as_deref().unwrap_or(request.place);
    let bundles = play::bundles(&meta, place, &sorted.packed)?;
    let game = bundles.game;
    let app = match request.target {
        Target::Android => {
            let ending = stores.format.ending();
            request.out.join(&name).join(format!("{name}.{ending}"))
        }
        Target::Linux => request.out.join(&name).join(&name),
        Target::Windows => request.out.join(&name).join(format!("{name}.exe")),
        Target::MacOs => request.out.join(format!("{name}.app")),
        Target::Ios => request.out.join(&name).join(format!("{name}.ipa")),
    };
    let folder = match request.target {
        Target::MacOs => app.as_path(),
        _ => app.parent().unwrap_or(request.out),
    };
    if folder.exists() && !request.replace {
        return Err(ExportError::Exists(folder.to_owned()));
    }
    if let Some(server) = server.as_ref().filter(|server| server.exists()) {
        if !request.replace || !server.join(SIDECAR).is_file() {
            return Err(ExportError::Exists(server.clone()));
        }
    }
    let mut texts = vec![(OWN_LICENCE, LICENCE)];
    texts.extend(replace::FONT_LICENCES);
    let libraries = libraries(request.player);
    texts.extend(libraries.as_deref().map(|text| (LIBRARIES, text)));
    let google = match request.target {
        Target::Android => {
            let flavor = stores.flavor(Target::Android);
            template::licences(stores::folder(request.player), flavor).map_err(ExportError::App)?
        }
        _ => None,
    };
    texts.extend(google.as_deref().map(|text| (GOOGLES, text)));
    let admob = stores.admob(request.target);
    let names = apple::Names {
        title: &title,
        file: &name,
        id: &id,
        network,
        version: &stores.version,
        admob: &admob,
        store: stores.flavor(request.target) != Flavor::Plain,
    };
    // Whatever may still be wrong is found before an earlier one goes.
    let packed = match request.target {
        Target::Android => {
            let packed = apk::App {
                id: &id,
                title: &title,
                icon: request.icon,
                players: &players,
                game: &game,
                // Google's own code asks its servers.
                network: network || stores.flavor(request.target) != Flavor::Plain,
                version: &stores.version.name,
                code: stores.version.code,
                licences: &texts,
            };
            Some(android(request, &packed).map_err(ExportError::App)?)
        }
        _ => None,
    };
    let frameworks = frameworks(request)?;
    clear_earlier(folder, &app)?;
    let licences = match request.target {
        Target::Android => {
            save(&app, &packed.unwrap_or_default())?;
            folder.join("licenses")
        }
        Target::MacOs => {
            let contents = app.join("Contents");
            let list = apple::mac_plist(&names);
            save(&contents.join("Info.plist"), list.as_bytes())?;
            save_program(&contents.join("MacOS").join(&name), &players[0])?;
            save(&contents.join("Resources").join(SIDECAR), &game)?;
            contents.join("Resources/licenses")
        }
        Target::Ios => {
            let packed = apple::ipa(
                &names,
                &players[0],
                &game,
                request.icon,
                &texts,
                &frameworks,
            );
            save(&app, &packed.map_err(ExportError::App)?)?;
            if !request.icon.is_empty() {
                let files = icons::catalog(request.icon).map_err(ExportError::Icon)?;
                for (name, bytes) in files {
                    save(&folder.join(icons::CATALOG).join(name), &bytes)?;
                }
            }
            folder.join("licenses")
        }
        target => {
            let player = &mut players[0];
            if target == Target::Windows {
                hide_console(player);
            }
            player.extend_from_slice(&game);
            save_program(&app, player)?;
            folder.join("licenses")
        }
    };
    for (file, text) in texts {
        save(&licences.join(file), text.as_bytes())?;
    }
    if request.target == Target::MacOs {
        apple::seal(&app);
    }
    if let (Some(folder), Some(game), Some(play)) = (server, bundles.server, request.play) {
        play.save_server(&folder, &game)?;
    }
    Ok((app, sorted.report))
}

/// An Android app or app bundle. Without anything of Google's in it an app
/// needs no template.
fn android(request: &Request, app: &apk::App) -> Result<Vec<u8>, String> {
    let stores = request.stores;
    let flavor = stores.flavor(request.target);
    let admob = stores.admob(request.target);
    let template = || {
        let folder = stores::folder(request.player);
        Template::open(folder, flavor, stores.format.ending())
    };
    match (stores.format, flavor) {
        (Format::Aab, _) => {
            let key = jar::UploadKey::open(request.key)?;
            aab::write(template()?, app, &admob, &key)
        }
        (Format::Apk, Flavor::Plain) => apk::write(app, &apk::Key::open(request.key)?),
        (Format::Apk, _) => {
            let template = template()?;
            apk::write_from(template, app, &admob, &apk::Key::open(request.key)?)
        }
    }
}

/// Google's frameworks for an iPhone app with ads: names and contents.
fn frameworks(request: &Request) -> Result<Vec<(String, Vec<u8>)>, ExportError> {
    let ads = request.stores.flavor(request.target) == Flavor::Ads;
    if request.target != Target::Ios || !ads {
        return Ok(Vec::new());
    }
    let folder = stores::folder(request.player).join(apple::FRAMEWORKS);
    let fail = |path: &Path| {
        let path = path.to_owned();
        move |source| ExportError::Read { path, source }
    };
    let files = stores::files_under(&folder).map_err(fail(&folder))?;
    let read = |(name, path): (String, PathBuf)| -> Result<(String, Vec<u8>), ExportError> {
        let bytes = std::fs::read(&path).map_err(fail(&path))?;
        Ok((name, bytes))
    };
    files.into_iter().map(read).collect()
}

/// Takes away what an earlier export wrote to `folder`: the app and its
/// licences, nothing else that may be there. A folder no export made is left
/// alone and stops this one.
fn clear_earlier(folder: &Path, app: &Path) -> Result<(), ExportError> {
    if !folder.exists() {
        return Ok(());
    }
    // On macOS the app is the folder.
    let whole = folder == app;
    let licences = match whole {
        true => folder.join("Contents/Resources/licenses"),
        false => folder.join("licenses"),
    };
    if !licences.join(OWN_LICENCE).is_file() {
        return Err(ExportError::Exists(folder.to_owned()));
    }
    let clear = || match whole {
        true => std::fs::remove_dir_all(folder),
        false => {
            if app.exists() {
                std::fs::remove_file(app)?;
            }
            // Only the icon: more may have been put in the catalog since.
            let icon = folder.join(icons::CATALOG).join(icons::ICON_SET);
            if app.extension().is_some_and(|ending| ending == "ipa") && icon.exists() {
                std::fs::remove_dir_all(icon)?;
            }
            std::fs::remove_dir_all(&licences)
        }
    };
    clear().map_err(|source| ExportError::Write {
        path: folder.to_owned(),
        source,
    })
}

/// The notices of the libraries compiled into a player, which come with the
/// player as a file beside it. One built from source has none.
fn libraries(player: &Path) -> Option<String> {
    let folder = match player.is_dir() {
        true => player,
        false => player.parent()?,
    };
    std::fs::read_to_string(folder.join(LIBRARIES)).ok()
}

/// The player, checked to be one for the target and to have no game in it
/// yet; for Android there may be several.
fn players(request: &Request) -> Result<Vec<Vec<u8>>, ExportError> {
    let fail = |path: &Path| {
        let path = path.to_owned();
        move |source| ExportError::Read { path, source }
    };
    let mut files = vec![stores::player(request)];
    if request.target == Target::Android && request.player.is_dir() {
        let found = std::fs::read_dir(request.player).map_err(fail(request.player))?;
        files = found.flatten().map(|file| file.path()).collect();
        files.retain(|file| file.extension().is_some_and(|end| end == "so"));
        files.sort();
    }
    let mut players: Vec<Vec<u8>> = Vec::new();
    for file in &files {
        let player = std::fs::read(file).map_err(fail(file))?;
        let twice = players.iter().any(|p| apk::abi(p) == apk::abi(&player));
        if !request.target.runs(&player) || request.target == Target::Android && twice {
            return Err(ExportError::Player(file.clone(), request.target));
        }
        if bundle::is_in(file) {
            return Err(ExportError::Taken(file.clone()));
        }
        players.push(player);
    }
    match players.is_empty() {
        true => Err(ExportError::Player(
            request.player.to_owned(),
            request.target,
        )),
        false => Ok(players),
    }
}

fn save(path: &Path, bytes: &[u8]) -> Result<(), ExportError> {
    let write = || {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(path, bytes)
    };
    write().map_err(|source| ExportError::Write {
        path: path.to_owned(),
        source,
    })
}

/// [`save`] for a program, which has to be allowed to run. Windows has no
/// such mark, so a Linux or macOS app exported there gets it where it lands.
fn save_program(path: &Path, bytes: &[u8]) -> Result<(), ExportError> {
    save(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(path, mode).map_err(|source| ExportError::Write {
            path: path.to_owned(),
            source,
        })?;
    }
    Ok(())
}

/// Marks a Windows program as one with a window, so no console opens beside
/// the game. The player itself is a console program, for its `export`
/// command. One laid out in a way this doesn't know is left alone.
fn hide_console(program: &mut [u8]) {
    const CONSOLE: [u8; 2] = 3u16.to_le_bytes();
    const WINDOW: [u8; 2] = 2u16.to_le_bytes();
    let Some(header) = program
        .get(0x3c..0x40)
        .and_then(|at| at.try_into().ok())
        .map(|at| u32::from_le_bytes(at) as usize)
    else {
        return;
    };
    if program.get(header..header.saturating_add(4)) != Some(b"PE\0\0".as_slice()) {
        return;
    }
    // Signature and file header, then `Subsystem` in the optional header.
    let at = header + 24 + 68;
    if let Some(subsystem) = program.get_mut(at..at + 2) {
        if subsystem == CONSOLE {
            subsystem.copy_from_slice(&WINDOW);
        }
    }
}

/// `title` as a file name every system takes.
pub fn file_name(title: &str) -> String {
    const TAKEN: [&str; 4] = ["con", "prn", "aux", "nul"];
    let kept: String = title
        .chars()
        .map(|c| match c {
            c if c.is_alphanumeric() || " -_".contains(c) => c,
            _ => '_',
        })
        .take(60)
        .collect();
    let kept = kept.trim();
    let lower = kept.to_ascii_lowercase();
    let port = (lower.starts_with("com") || lower.starts_with("lpt")) && lower.len() == 4;
    if kept.is_empty() || port || TAKEN.contains(&lower.as_str()) {
        return format!("Game {kept}").trim().to_owned();
    }
    kept.to_owned()
}

/// Whether both Android and Apple's systems take `id`: two or more words of
/// ASCII letters and digits, none starting with a digit.
fn is_app_id(id: &str) -> bool {
    let word = |word: &str| {
        word.starts_with(|c: char| c.is_ascii_alphabetic())
            && word.chars().all(|c| c.is_ascii_alphanumeric())
    };
    id.len() <= 150 && id.contains('.') && id.split('.').all(word)
}

fn app_id(title: &str) -> String {
    let word: String = title
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    let odd = title.chars().any(|c| c.is_alphanumeric() && !c.is_ascii());
    let sum = match odd || word.is_empty() {
        // Titles in other scripts would all come out the same.
        true => format!("{:08x}", crc32fast::hash(title.as_bytes())),
        false => String::new(),
    };
    let start = match word.starts_with(|c: char| c.is_ascii_alphabetic()) {
        true => "",
        false => "g",
    };
    format!("game.rbxnative.{start}{word}{sum}")
}

/// An icon's RGBA pixels, width and height.
pub fn read_icon(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    // Palettes, greys and 16-bit channels all come out as 8-bit ones.
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .map_err(|err| format!("it isn't a PNG ({err})"))?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width > MAX_ICON_SIDE || height > MAX_ICON_SIDE {
        return Err(format!(
            "it is {width} by {height}, more than {MAX_ICON_SIDE} pixels a side"
        ));
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "it is too big".to_owned())?;
    let mut pixels = vec![0; size];
    let shape = reader
        .next_frame(&mut pixels)
        .map_err(|err| err.to_string())?;
    pixels.truncate(shape.buffer_size());
    let rgba = match shape.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => widen::<3>(&pixels, |[r, g, b]| [r, g, b, 255]),
        png::ColorType::Grayscale => widen::<1>(&pixels, |[v]| [v, v, v, 255]),
        png::ColorType::GrayscaleAlpha => widen::<2>(&pixels, |[v, a]| [v, v, v, a]),
        png::ColorType::Indexed => return Err("its colours can't be read".into()),
    };
    Ok((rgba, width, height))
}

fn widen<const N: usize>(pixels: &[u8], rgba: impl Fn([u8; N]) -> [u8; 4]) -> Vec<u8> {
    pixels
        .as_chunks::<N>()
        .0
        .iter()
        .flat_map(|pixel| rgba(*pixel))
        .collect()
}

#[cfg(test)]
mod tests;
