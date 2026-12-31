//! The `export` command, the same in `rbxplayer` and in the editor. The
//! editor's is signed in, so it can find out by itself which of the assets
//! belong to whom the game does ([`Host::owned`]).

use std::path::{Path, PathBuf};

use crate::body::Body;
use crate::export::{self, Format, Play, Request, Stores, Target};
use crate::policy::Claims;
use crate::together::{Login, Mode};
use rbx_sim::own::Style;

/// What `export` takes, for a usage text.
pub const OPTIONS: &str = "      --target <linux|windows|macos|android|ios>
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
                                       update signed with another one. An aab
                                       takes your upload key, an RSA one
      --format <apk|aab>               for Android: an app to put on a phone
                                       (default), or a bundle for Google Play
      --version-name <1.2.0>           the version players see (default: 1.0)
      --version-code <n>               the number stores compare: one more for
                                       every upload (default: 1)
      --products <products.toml>       what the game sells through the phone's
                                       store: docs/shop-and-ads.md says how to
                                       write it
      --test-store                     sells it in a made-up store, where nothing
                                       is paid, to try the game out
      --ads <ads.toml>                 ads on phones, or \"test\" for Google's test
                                       ads
      --for-kids                       the game is made for children: no ads in it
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
      --login <google,apple,discord>   the logins players of a server's game are
                                       offered; none if you don't say. For iOS,
                                       Apple's always comes with the others
      --not-a-key <mark>               something that looked like a key and isn't:
                                       the mark is what the export said in [ ]
      --mine <id>=<file>               the file of asset <id>. Give it only for
                                       what you made or may give away: it goes
                                       in the game on your word
      --mine-dir <folder>              the same for a folder of files named by
                                       their asset id (123456.png)
      --replace                        put it in place of an earlier export
      --style <rbxnative|classic>      the menu, hotbar and health of the game:
                                       ours, or one closer to Roblox's
                                       (default: rbxnative)
      --body <r15|r15classic|r6>       the players' body: R15, R15 that looks
                                       like R6, or R6 (default: what the place
                                       is set to)
      --universe <id>                  the experience the place belongs to, when
                                       the export can ask Roblox whose the
                                       assets are
      --offline                        don't ask: only what --mine names goes in
      --report <file>                  what is in and what isn't, as JSON
      --check                          only say it, write no app
      --strict                         fail if the place needs something that is
                                       left out with nothing in its place";

/// Finds the assets of a place that may go along: the place's bytes, the
/// experience it belongs to if it was said, and where to put them.
pub type Owned<'a> = dyn FnMut(&[u8], Option<u64>, &mut Claims) -> Result<(), String> + 'a;

/// Who runs the command.
pub struct Host<'a> {
    /// The player used when none is given.
    pub player: Option<PathBuf>,
    /// Where the Android signing key is kept when no place is given.
    pub keys: Option<PathBuf>,
    pub owned: Option<Box<Owned<'a>>>,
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
    style: Style,
    body: Option<Body>,
    replace: bool,
    universe: Option<u64>,
    /// Only what `--mine` names: nothing is looked up.
    offline: bool,
    logins: Vec<Login>,
    not_keys: Vec<String>,
    products: Option<PathBuf>,
    ads: Option<PathBuf>,
    /// All but what is in those two files.
    stores: Stores,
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
                "--login" => {
                    for name in value()?.split(',') {
                        let login = Login::parse(name.trim());
                        let login = login.ok_or(format!("no such login: {name}"))?;
                        options.logins.push(login);
                    }
                }
                "--not-a-key" => options.not_keys.push(value()?),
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
                "--universe" => {
                    let id = value()?;
                    let id = id
                        .parse()
                        .map_err(|_| format!("not an experience id: {id}"))?;
                    options.universe = Some(id);
                }
                "--style" => {
                    let name = value()?;
                    options.style = Style::parse(&name).ok_or(format!("no such style: {name}"))?;
                }
                "--body" => {
                    let name = value()?;
                    options.body = Some(Body::parse(&name).ok_or(format!("no such body: {name}"))?);
                }
                "--format" => {
                    let name = value()?;
                    let format = Format::parse(&name);
                    options.stores.format = format.ok_or(format!("no such format: {name}"))?;
                }
                "--version-name" => options.stores.version.name = value()?,
                "--version-code" => {
                    let code = value()?.parse();
                    options.stores.version.code =
                        code.map_err(|_| "--version-code takes a number")?;
                }
                "--products" => options.products = Some(value()?.into()),
                "--test-store" => options.stores.shop.test = true,
                "--ads" => options.ads = Some(value()?.into()),
                "--for-kids" => options.stores.kids = true,
                "--replace" => options.replace = true,
                "--offline" => options.offline = true,
                "--check" => options.check = true,
                "--strict" => options.strict = true,
                flag if flag.starts_with("--") => return Err(format!("no such option: {flag}")),
                place if options.place.as_os_str().is_empty() => options.place = place.into(),
                extra => return Err(format!("one place at a time: {extra}")),
            }
        }
        if options.place.as_os_str().is_empty() {
            return Err(format!("say which place\n\n{OPTIONS}"));
        }
        if options.stores.shop.test && options.products.is_none() {
            return Err("--test-store needs something to sell: --products <file>".to_owned());
        }
        Ok(options)
    }

    /// What the game sells and shows, read from the developer's files.
    fn stores(&self) -> Result<Stores, String> {
        let stores = self.stores.clone();
        stores.with_files(self.products.as_deref(), self.ads.as_deref())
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

/// Why nobody knows whose `count` assets are, and what to do about it. It says
/// nothing about who made them: a game whose assets are all its owner's gets
/// it too.
fn not_looked_up(count: usize, offline: bool) -> String {
    let what_now = match offline {
        true => "--offline was given. Without it",
        false => {
            "this program can't sign in. Sign in to RbxNative and run `rbxnative export` with \
             the same options, or use File > Export > Export as App there:"
        }
    };
    format!(
        "Nobody asked Roblox who made {count} assets: {what_now} the ones that are yours or your \
         group's go in. Or hand files over with --mine and --mine-dir."
    )
}

/// Runs `export` with `args`, the ones after the word itself.
pub fn run(args: impl Iterator<Item = String>, host: Host) -> Result<(), String> {
    let options = Options::parse(args)?;
    let stores = options.stores()?;
    let place = read(&options.place)?;
    let mut claims = Claims::default();
    claims.beside(&rbx_assets::beside::folder_of(&options.place));
    for (id, file) in &options.mine {
        claims.confirm(*id, read(file)?);
    }
    if let Some(mut owned) = host.owned.filter(|_| !options.offline) {
        owned(&place, options.universe, &mut claims)?;
    }
    let checked = export::check(&place, &claims).map_err(|err| err.to_string())?;
    print!("{checked}");
    let unknown = checked.unconfirmed().count();
    if unknown > 0 {
        println!("\n{}", not_looked_up(unknown, options.offline));
    }
    if let Some(path) = &options.report {
        std::fs::write(path, format!("{:#}\n", checked.to_json()))
            .map_err(|err| format!("{}: {err}", path.display()))?;
    }
    let leaks = export::leaks(&place, &options.not_keys).map_err(|err| err.to_string())?;
    if options.check && !leaks.is_empty() {
        return Err(format!("\n{}", export::ExportError::Keys(leaks)));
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
    let target = options.target.unwrap_or_else(Target::here);
    let bundle = target == Target::Android && stores.format == Format::Aab;
    let key = match options.key {
        Some(key) => key,
        None => (host.keys.as_ref())
            .ok_or("say where the signing key goes with --key <file>")?
            .join(match bundle {
                true => export::UPLOAD_KEY,
                false => "android-signing-key.pem",
            }),
    };
    let server_key = match options.server_key {
        Some(key) => key,
        None => (host.keys.as_ref())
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
        logins: &options.logins,
    };
    let target = options.target.unwrap_or_else(Target::here);
    if play.logins_on(target).len() > options.logins.len() {
        println!("On iOS, \"Sign in with Apple\" is offered too: Apple asks for it beside others.");
    }
    let player = options.player.or(host.player);
    let (app, _) = export::export(&Request {
        place: &place,
        player: player
            .as_deref()
            .ok_or("say which player to use with --player <file>")?,
        target,
        id: options.id.as_deref(),
        key: &key,
        out: options
            .out
            .as_deref()
            .ok_or("say where with --out <folder>")?,
        title: &title,
        icon: icon.as_deref().unwrap_or_default(),
        style: options.style,
        body: options.body,
        replace: options.replace,
        claims: &claims,
        play: Some(&play),
        not_keys: &options.not_keys,
        stores: &stores,
    })
    .map_err(|err| err.to_string())?;
    println!("\nWrote {}", app.display());
    if target == Target::Android {
        println!("Signed with {}. Keep that file.", key.display());
    }
    if stores.shop.test {
        println!("It has the made-up store: nothing in it is paid. Don't hand it out.");
    }
    if stores.tries_ads(target) {
        println!("Its ads are Google's test ads, which pay nothing. Yours go in a file: --ads.");
    }
    if options.play == Mode::Server {
        println!("The server's files are in a folder beside it. Run rbxserver there.");
        println!("Its key is {}. Keep that file.", server_key.display());
    }
    if !options.logins.is_empty() {
        println!(
            "The logins work once they are in the server's server.toml: docs/accounts-and-ai.md"
        );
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
    fn a_missing_lookup_says_what_to_do_about_it() {
        let text = not_looked_up(127, false);
        assert!(text.contains("127 assets") && text.contains("rbxnative export"));
        let text = not_looked_up(127, true);
        assert!(text.contains("--offline") && !text.contains("rbxnative export"));
    }

    #[test]
    fn logins_come_in_one_go_or_one_by_one() {
        let options = parse(&["p.rbxl", "--login", "google, apple", "--login", "Discord"]);
        assert_eq!(options.unwrap().logins, Login::ALL);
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
        assert!(parse(&["p.rbxl", "--login", "google,friendster"]).is_err());
        assert!(parse(&["p.rbxl", "--format", "zip"]).is_err());
        assert!(parse(&["p.rbxl", "--version-code", "1.0"]).is_err());
        assert!(parse(&["p.rbxl", "--test-store"]).is_err());
    }

    #[test]
    fn a_shop_and_ads_come_from_their_files() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("products.toml");
        std::fs::write(&file, "[[product]]\nproduct = 5\ngoogle = \"coins\"\n").unwrap();
        let file = file.to_str().unwrap();
        let options = parse(&["p.rbxl", "--products", file, "--ads", "test"]).unwrap();
        let stores = options.stores().unwrap();
        assert!(!stores.shop.is_empty() && !stores.shop.test && stores.ads.on);

        std::fs::write(file, "[[product]]\ngoogle = \"coins\"\n").unwrap();
        let why = options.stores().unwrap_err();
        assert!(why.contains("products.toml") && why.contains("game_pass"));
        let options = parse(&["p.rbxl", "--ads", "nowhere.toml", "--format", "aab"]).unwrap();
        assert_eq!(options.stores.format, Format::Aab);
        assert!(options.stores().is_err());
    }
}
