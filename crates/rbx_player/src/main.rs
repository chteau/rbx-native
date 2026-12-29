//! `rbxplayer`: plays the game it carries, or makes one with `export`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rbx_player::bundle::{self, Bundle};
use rbx_player::export::{self, Play, Request, Target, SIDECAR};
use rbx_player::policy::Claims;
use rbx_player::together::Mode;
use rbx_sim::own::Together;

const USAGE: &str = "\
Plays an exported game, or exports a place as one.

  rbxplayer --game <file>
      Plays a game file. Any game made for more than one player also takes

      --host                           lets friends in from the start
      --join <invite or address>       goes to that game from the start

  rbxplayer export <place> --out <folder> [options]
      Makes an app of a .rbxl or .rbxlx file.

      --target <linux|windows|macos|android|ios>
                                       what it runs on (default: this system)
      --player <file>                  a player built for that system
                                       (default: this program). For Android the
                                       library, or a folder of them
      --title <text>                   the window's title (default: the file's name)
      --icon <png>                     the window's icon
      --id <com.you.game>              what the system knows the app by; keep it
                                       the same for updates
      --key <file>                     the key Android apps are signed with, made
                                       if missing. Keep it: phones refuse an
                                       update signed with another one
      --play <solo|friends|server>     alone (default), with friends in one
                                       player's own game, or on your servers
      --seats <n>                      players at once (default: 8)
      --server <[name=]address:port>   a server in the players' menu; again for
                                       more
      --server-program <file>          rbxserver, to put with the server's files
      --server-key <file>              the server's key, made if missing. Keep it:
                                       players' copies look for that one
      --relay <https://address>        a relay of yours, for players who can't
                                       be reached straight away
      --mine <id>=<file>               the file of asset <id>. Give it only for
                                       what you made or may give away: it goes
                                       in the game on your word
      --mine-dir <folder>              the same for a folder of files named by
                                       their asset id (123456.png)
      --report <file>                  what is in and what isn't, as JSON
      --check                          only say it, write no app
      --strict                         fail if the place needs something that is
                                       left out with nothing in its place";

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
        return play(&game, std::env::args().skip(1));
    }
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--game") => {
            let game = args.next().ok_or(USAGE)?;
            play(Path::new(&game), args)
        }
        Some("export") => export(Options::parse(args)?, &program),
        Some("--help" | "-h") => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.to_owned()),
    }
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

#[derive(Default)]
struct Options {
    place: PathBuf,
    out: Option<PathBuf>,
    target: Option<Target>,
    player: Option<PathBuf>,
    title: Option<String>,
    icon: Option<PathBuf>,
    id: Option<String>,
    key: Option<PathBuf>,
    play: Mode,
    seats: Option<u16>,
    servers: Vec<String>,
    relays: Vec<String>,
    server_program: Option<PathBuf>,
    server_key: Option<PathBuf>,
    mine: Vec<(u64, PathBuf)>,
    report: Option<PathBuf>,
    check: bool,
    strict: bool,
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
        let mut options = Options::default();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
            match arg.as_str() {
                "--out" => options.out = Some(value()?.into()),
                "--target" => {
                    let name = value()?;
                    let target = Target::parse(&name);
                    options.target = Some(target.ok_or(format!("no such target: {name}"))?);
                }
                "--player" => options.player = Some(value()?.into()),
                "--title" => options.title = Some(value()?),
                "--id" => options.id = Some(value()?),
                "--key" => options.key = Some(value()?.into()),
                "--play" => {
                    let name = value()?;
                    options.play = Mode::parse(&name).ok_or(format!("no such way: {name}"))?;
                }
                "--seats" => {
                    let seats = value()?.parse();
                    options.seats = Some(seats.map_err(|_| "--seats takes a number")?);
                }
                "--server" => options.servers.push(value()?),
                "--relay" => options.relays.push(value()?),
                "--server-program" => options.server_program = Some(value()?.into()),
                "--server-key" => options.server_key = Some(value()?.into()),
                "--icon" => options.icon = Some(value()?.into()),
                "--mine" => {
                    let given = value()?;
                    let (id, file) = given
                        .split_once('=')
                        .and_then(|(id, file)| Some((id.trim().parse().ok()?, file)))
                        .ok_or("--mine takes <id>=<file>")?;
                    options.mine.push((id, file.into()));
                }
                "--mine-dir" => options.mine.extend(files_by_id(Path::new(&value()?))?),
                "--report" => options.report = Some(value()?.into()),
                "--check" => options.check = true,
                "--strict" => options.strict = true,
                flag if flag.starts_with("--") => return Err(format!("no such option: {flag}")),
                place if options.place.as_os_str().is_empty() => options.place = place.into(),
                extra => return Err(format!("one place at a time: {extra}")),
            }
        }
        if options.place.as_os_str().is_empty() {
            return Err(USAGE.to_owned());
        }
        Ok(options)
    }
}

/// The files in `folder` whose name is an asset id.
fn files_by_id(folder: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
    let files = std::fs::read_dir(folder).map_err(|err| format!("{}: {err}", folder.display()))?;
    let mut found: Vec<(u64, PathBuf)> = files
        .flatten()
        .map(|file| file.path())
        .filter_map(|path| Some((path.file_stem()?.to_str()?.parse().ok()?, path)))
        .collect();
    found.sort();
    Ok(found)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))
}

fn export(options: Options, program: &Path) -> Result<(), String> {
    let place = read(&options.place)?;
    let mut claims = Claims::default();
    for (id, file) in &options.mine {
        claims.confirm(*id, read(file)?);
    }
    let checked = export::check(&place, &claims).map_err(|err| err.to_string())?;
    print!("{checked}");
    if let Some(path) = &options.report {
        std::fs::write(path, format!("{:#}\n", checked.to_json()))
            .map_err(|err| format!("{}: {err}", path.display()))?;
    }
    let gaps = checked.gaps().count();
    if options.strict && gaps > 0 {
        return Err(format!(
            "\n{gaps} assets the place needs are left out with nothing in their place."
        ));
    }
    if options.check {
        return Ok(());
    }
    let title = options.title.unwrap_or_else(|| {
        let name = options.place.file_stem().unwrap_or_default();
        name.to_string_lossy().into_owned()
    });
    let icon = options.icon.as_deref().map(read).transpose()?;
    let key = match options.key {
        Some(key) => key,
        None => rbx_player::desktop::games_folder()
            .ok_or("say where the signing key goes with --key <file>")?
            .join("android-signing-key.pem"),
    };
    let server_key = match options.server_key {
        Some(key) => key,
        None => rbx_player::desktop::games_folder()
            .ok_or("say where the server's key goes with --server-key <file>")?
            .join("servers")
            .join(format!("{}.key", export::file_name(&title))),
    };
    let play = Play {
        mode: options.play,
        seats: options.seats.unwrap_or(8),
        servers: &options.servers,
        relays: &options.relays,
        program: options.server_program.as_deref(),
        key: &server_key,
    };
    let target = options.target.unwrap_or_else(Target::here);
    let (app, _) = export::export(&Request {
        place: &place,
        player: options.player.as_deref().unwrap_or(program),
        target,
        id: options.id.as_deref(),
        key: &key,
        out: options
            .out
            .as_deref()
            .ok_or("say where with --out <folder>")?,
        title: &title,
        icon: icon.as_deref().unwrap_or_default(),
        claims: &claims,
        play: Some(&play),
    })
    .map_err(|err| err.to_string())?;
    println!("\nWrote {}", app.display());
    if target == Target::Android {
        println!("Signed with {}. Keep that file.", key.display());
    }
    if options.play == Mode::Server {
        println!("The server's files are in a folder beside it. Run rbxserver there.");
        println!("Its key is {}. Keep that file.", server_key.display());
    }
    if target == Target::Ios {
        println!("It isn't signed. A phone takes it once you sign it with your Apple account.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn a_file_is_claimed_by_id_and_path_together() {
        let options = parse(&["p.rbxl", "--mine", "12=a=b.png", "--out", "o"]).unwrap();
        assert_eq!(options.mine, [(12, PathBuf::from("a=b.png"))]);
        assert_eq!(options.place, Path::new("p.rbxl"));
        assert!(parse(&["p.rbxl", "--mine", "12"]).is_err());
        assert!(parse(&["p.rbxl", "--mine", "x=a.png"]).is_err());
    }

    #[test]
    fn a_game_can_be_told_where_to_go() {
        let first = |args: &[&str]| first(args.iter().map(|arg| (*arg).to_owned()));
        assert_eq!(first(&["-psn_0_1"]), None);
        assert_eq!(first(&["x", "--host"]), Some(Together::Host));
        assert_eq!(first(&["--join", "a"]), Some(Together::Join("a".into())));
    }

    #[test]
    fn mistakes_are_named() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["p.rbxl", "--out"]).is_err());
        assert!(parse(&["p.rbxl", "--nope"]).is_err());
        assert!(parse(&["p.rbxl", "--target", "amiga"]).is_err());
        assert!(parse(&["p.rbxl", "q.rbxl"]).is_err());
        assert!(parse(&["p.rbxl", "--play", "chess"]).is_err());
        assert!(parse(&["p.rbxl", "--seats", "many"]).is_err());
    }
}
