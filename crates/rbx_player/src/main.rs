//! `rbxplayer`: plays the game it carries, or makes one with `export`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rbx_player::bundle::{self, Bundle};
use rbx_player::command::{self, Host, OPTIONS};
use rbx_player::export::SIDECAR;
use rbx_sim::own::Together;

const USAGE: &str = "\
Plays an exported game, or exports a place as one.

  rbxplayer --game <file>
      Plays a game file. Any game made for more than one player also takes

      --host                           lets friends in from the start
      --join <invite or address>       goes to that game from the start

  rbxplayer export <place> --out <folder> [options]
      Makes an app of a .rbxl or .rbxlx file.

";

fn main() -> ExitCode {
    rbx_sim::heap::limit_arenas();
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
        return play(&game, std::env::args().skip(1));
    }
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--game") => {
            let game = args.next().ok_or_else(usage)?;
            play(Path::new(&game), args)
        }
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

fn play(game: &Path, args: impl Iterator<Item = String>) -> Result<(), String> {
    let bundle = Bundle::open(game).map_err(|err| err.to_string())?;
    rbx_player::desktop::play(bundle, first(args))
}

/// What the game is told to do first. Whatever else is said to it is for
/// nobody: a system may start programs with words of its own.
fn first(mut args: impl Iterator<Item = String>) -> Option<Together> {
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--host" => return Some(Together::Host),
            "--join" => return args.next().map(Together::Join),
            _ => {}
        }
    }
    None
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_can_be_told_where_to_go() {
        let first = |args: &[&str]| first(args.iter().map(|arg| (*arg).to_owned()));
        assert_eq!(first(&["-psn_0_1"]), None);
        assert_eq!(first(&["x", "--host"]), Some(Together::Host));
        assert_eq!(first(&["--join", "a"]), Some(Together::Join("a".into())));
    }
}
