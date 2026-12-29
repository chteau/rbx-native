//! `rbxplayer`: plays the game it carries, or makes one with `export`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rbx_player::bundle::{self, Bundle};
use rbx_player::command::{self, Host, OPTIONS};
use rbx_player::export::SIDECAR;

const USAGE: &str = "\
Plays an exported game, or exports a place as one.

  rbxplayer --game <file>
      Plays a game file.

  rbxplayer export <place> --out <folder> [options]
      Makes an app of a .rbxl or .rbxlx file.

";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|err| err.to_string())?;
    // A program with a game in it is that game, whatever it is run with.
    if let Some(game) = carried(&program) {
        return play(&game);
    }
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--game") => play(Path::new(&args.next().ok_or_else(usage)?)),
        Some("export") => {
            let host = Host {
                player: Some(program),
                keys: rbx_player::desktop::games_folder(),
                owned: None,
            };
            command::run(args, host)
        }
        Some("--help" | "-h") => {
            println!("{USAGE}{OPTIONS}");
            Ok(())
        }
        _ => Err(usage()),
    }
}

fn usage() -> String {
    format!("{USAGE}{OPTIONS}")
}

fn play(game: &Path) -> Result<(), String> {
    let bundle = Bundle::open(game).map_err(|err| err.to_string())?;
    rbx_player::desktop::play(bundle)
}

/// Where the game that came with `program` is: inside it, next to it, or in
/// the resources of the macOS app it is in.
fn carried(program: &Path) -> Option<PathBuf> {
    if bundle::is_in(program) {
        return Some(program.to_owned());
    }
    let folder = program.parent()?;
    [
        folder.join(SIDECAR),
        folder.join("../Resources").join(SIDECAR),
    ]
    .into_iter()
    .find(|file| file.is_file())
}

