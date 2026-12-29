//! Making an app out of a place: a player for the target system, with the
//! place and the assets it may carry.
//!
//! On Linux and Windows the bundle is appended to the player, one file to
//! hand out. A Mach-O's signature covers the whole file, so on macOS the
//! bundle goes in the app's `Resources` and the player stays as it was
//! signed.

use std::path::{Path, PathBuf};

use crate::bundle::{self, BundleError, Meta};
use crate::policy::{self, Claims};
use crate::replace;
use crate::report::Report;

/// The bundle's file name when it isn't inside the player.
pub const SIDECAR: &str = "game.rbxgame";
const LICENCE: &str = include_str!("../../../LICENSE");
/// An icon past this is a mistake, and slows every start.
const MAX_ICON_SIDE: u32 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Linux,
    Windows,
    MacOs,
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
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Target::Linux => "Linux",
            Target::Windows => "Windows",
            Target::MacOs => "macOS",
        }
    }

    /// Whether `program` starts like one of this system's.
    fn runs(self, program: &[u8]) -> bool {
        let magics: &[&[u8]] = match self {
            Target::Linux => &[b"\x7fELF"],
            Target::Windows => &[b"MZ"],
            // 64-bit, and a universal binary of several.
            Target::MacOs => &[&[0xcf, 0xfa, 0xed, 0xfe], &[0xca, 0xfe, 0xba, 0xbe]],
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
    #[error("the icon can't be used: {0}")]
    Icon(String),
    #[error("{} is already there", .0.display())]
    Exists(PathBuf),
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
    /// A built player for `target`.
    pub player: &'a Path,
    pub target: Target,
    /// The folder the app goes in, made if needed.
    pub out: &'a Path,
    pub title: &'a str,
    /// A PNG for the window, or empty.
    pub icon: &'a [u8],
    /// The assets the user handed over as theirs.
    pub claims: &'a Claims,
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

/// Writes the app and says where it is. What was left out of it is in the
/// report; nothing already in the folder is overwritten.
pub fn export(request: &Request) -> Result<(PathBuf, Report), ExportError> {
    let sorted = sorted(request.place, request.claims)?;
    if !request.icon.is_empty() {
        read_icon(request.icon).map_err(ExportError::Icon)?;
    }
    let mut player = std::fs::read(request.player).map_err(|source| ExportError::Read {
        path: request.player.to_owned(),
        source,
    })?;
    if !request.target.runs(&player) {
        return Err(ExportError::Player(
            request.player.to_owned(),
            request.target,
        ));
    }
    if bundle::is_in(request.player) {
        return Err(ExportError::Taken(request.player.to_owned()));
    }
    let title = bundle::clean_title(request.title);
    let meta = Meta {
        title: title.clone(),
        icon: request.icon.to_vec(),
        sky: sorted.sky.clone(),
    };
    let game = bundle::write(&meta, request.place, &sorted.packed)?;

    let name = file_name(&title);
    let app = match request.target {
        Target::Linux => request.out.join(&name).join(&name),
        Target::Windows => request.out.join(&name).join(format!("{name}.exe")),
        Target::MacOs => request.out.join(format!("{name}.app")),
    };
    let folder = match request.target {
        Target::MacOs => app.as_path(),
        _ => app.parent().unwrap_or(request.out),
    };
    if folder.exists() {
        return Err(ExportError::Exists(folder.to_owned()));
    }
    let licences = match request.target {
        Target::MacOs => {
            let contents = app.join("Contents");
            save(
                &contents.join("Info.plist"),
                plist(&title, &name).as_bytes(),
            )?;
            save_program(&contents.join("MacOS").join(&name), &player)?;
            save(&contents.join("Resources").join(SIDECAR), &game)?;
            contents.join("Resources/licenses")
        }
        target => {
            if target == Target::Windows {
                hide_console(&mut player);
            }
            player.extend_from_slice(&game);
            save_program(&app, &player)?;
            folder.join("licenses")
        }
    };
    save(&licences.join("RbxNative-LICENSE.txt"), LICENCE.as_bytes())?;
    for (file, text) in replace::FONT_LICENCES {
        save(&licences.join(file), text.as_bytes())?;
    }
    Ok((app, sorted.report))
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

fn plist(title: &str, name: &str) -> String {
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    // An identifier may only hold ASCII letters, digits, dots and hyphens.
    let id: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    let id = match id.is_empty() {
        true => "game".to_owned(),
        false => id,
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>{title}</string>
	<key>CFBundleDisplayName</key><string>{title}</string>
	<key>CFBundleExecutable</key><string>{name}</string>
	<key>CFBundleIdentifier</key><string>game.rbxnative.{id}</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>1.0</string>
	<key>CFBundleVersion</key><string>1</string>
	<key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"#,
        title = escape(title),
        name = escape(name),
    )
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
