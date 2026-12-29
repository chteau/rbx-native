//! `rbxserver`: runs a game exported to be played on a server, from the
//! folder the export made. No window, no graphics card, no sound.

mod accounts;
mod ai;
mod config;
mod hall;
mod keep;
mod log;
mod outside;
mod people;
mod random;
mod rate;
mod room;
mod shop;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use rbx_lua::server::{check_stores, save_stores, Services};
use rbx_multiplayer::{Host, HostSetup, Identity};
use rbx_player::bundle::Bundle;
use rbx_player::export::{server_bundle, SERVER_KEY, SIDECAR};
use rbx_player::together::Mode;
use rbx_sim::own::Own;

use accounts::Accounts;
use ai::Ai;
use config::Config;
use hall::Hall;
use log::Log;
use people::People;
use room::Setup;
use shop::Shop;

const HELP: &str = "\
rbxserver: runs an exported game as a server.

  rbxserver [folder]           the folder with game.rbxgame in it: the one
                               this program is in, if you don't say
  rbxserver [folder] --check   only says whether everything is ready

It makes a server.toml there the first time. Everything else is in that file.
Stop it with Ctrl+C: the game saves first.";

/// How often the door and the rooms are looked at.
const TICK: Duration = Duration::from_millis(5);
/// At least this long between two saves of the DataStores, and longer when
/// they are big: saving takes a twentieth of the time at most.
const SAVE: Duration = Duration::from_secs(2);

static STOP: AtomicBool = AtomicBool::new(false);

fn main() -> ExitCode {
    rbx_sim::heap::limit_arenas();
    let mut folder = None;
    let mut check = false;
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("--check") => check = true,
            Some("--help" | "-h") => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            Some(other) if other.starts_with('-') => {
                eprintln!("There is no {other}.\n\n{HELP}");
                return ExitCode::FAILURE;
            }
            _ => folder = Some(PathBuf::from(arg)),
        }
    }
    let result = Ready::read(&folder.unwrap_or_else(here)).and_then(|ready| match check {
        true => {
            for note in ready.config.accounts.notes(&ready.bundle.meta.together) {
                println!("{note}.");
            }
            println!("Everything is ready.");
            Ok(())
        }
        false => serve(ready),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// The program's own folder if the game is there, or where it was started.
fn here() -> PathBuf {
    let program = std::env::current_exe().ok();
    let beside = program.as_deref().and_then(Path::parent);
    match beside.filter(|folder| folder.join(SIDECAR).exists()) {
        Some(folder) => folder.to_owned(),
        None => PathBuf::from("."),
    }
}

/// A server that has everything it needs.
struct Ready {
    folder: PathBuf,
    bundle: Bundle,
    config: Config,
    identity: Identity,
    stores: PathBuf,
}

impl Ready {
    fn read(folder: &Path) -> Result<Ready, String> {
        let bundle = server_bundle(folder)
            .map_err(|why| format!("no game to run in {}: {why}", folder.display()))?;
        let together = &bundle.meta.together;
        if together.mode == Mode::Solo {
            return Err(
                "this game was exported for one player: export it again with --play server"
                    .to_owned(),
            );
        }
        let config = Config::read(folder, &bundle.meta.title)?;
        let mut wrong = config.check(folder, together);
        if let Err(why) = Accounts::check(&folder.join(&config.saves)) {
            wrong.push(why);
        }
        if let Err(why) = rbx_player::game::read_place(bundle.place()) {
            wrong.push(why);
        }
        let stores = folder.join(&config.saves).join("datastores.json");
        // Starting with nothing would write over what players had.
        if let Err(why) = check_stores(&stores) {
            wrong.push(format!(
                "{} can't be read ({why}). Put a backup in its place, or move it away to start \
                 with nothing",
                stores.display()
            ));
        }
        let saves = folder.join(&config.saves);
        wrong.extend(shop::check(&config.shop, folder, &saves));
        let key = folder.join(SERVER_KEY);
        let identity = Identity::at(&key).map_err(|why| format!("{}: {why}", key.display()));
        match identity {
            Ok(identity) if wrong.is_empty() => Ok(Ready {
                folder: folder.to_owned(),
                bundle,
                config,
                identity,
                stores,
            }),
            Ok(_) => Err(wrong.join("\n")),
            Err(why) => {
                wrong.push(why);
                Err(wrong.join("\n"))
            }
        }
    }
}

fn serve(ready: Ready) -> Result<(), String> {
    let Ready {
        folder,
        bundle,
        config,
        identity,
        stores,
    } = ready;
    let log = Log::open(&folder.join(&config.logs))
        .map_err(|why| format!("the log can't be written: {why}"))?;
    let log = Arc::new(log);
    if !rbx_player::store::close_off_assets(&bundle) {
        return Err("another game already ran in this process".to_owned());
    }
    listen_for_stop();
    let together = &bundle.meta.together;
    let name = match config.name.trim() {
        "" => bundle.meta.title.clone(),
        name => name.to_owned(),
    };
    let saves = folder.join(&config.saves);
    let own_log = Arc::clone(&log);
    let accounts = Accounts::open(&config.accounts, &name, &folder, &saves, own_log)?;
    let key = config.ai.key(&config.secrets);
    let ai = Ai::open(&config.ai, key, &saves, Arc::clone(&log))?;
    let shop = Shop::open(
        &bundle.meta.shop,
        &together.id,
        &config.shop,
        &folder,
        &folder.join(&config.saves),
        &log,
    )?
    .map(Arc::new);
    let setup = Arc::new(Setup {
        place: bundle.place().to_vec(),
        seats: config.seats(together),
        services: Services {
            shop: shop.as_ref().map(|shop| shop.front()),
            universe: Some("rooms".to_owned()),
            data_file: Some(stores),
            rooms: true,
            secrets: config.secrets(),
            ..Services::default()
        },
        own: Own {
            title: bundle.meta.title.clone(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            platform: match std::env::consts::OS {
                "windows" => "Windows",
                "macos" => "macOS",
                _ => "Linux",
            }
            .to_owned(),
            exported: true,
            mode: together.mode.name(),
            words: config.chat.words.clone(),
            logins: match &accounts {
                Some(accounts) => (accounts.logins().iter())
                    .map(|login| login.name().to_owned())
                    .collect(),
                None => Vec::new(),
            },
            ai: match &ai {
                Some(ai) => ai.company().to_owned(),
                None => String::new(),
            },
            ..Own::default()
        },
        people: People { accounts, ai },
        shop,
        log,
    });
    let say = |text: &str| setup.log.say("server", text);
    // Open for as long as the server is.
    let _page = match &setup.people.accounts {
        Some(accounts) if !accounts.logins().is_empty() => {
            let page = accounts.serve(&config.accounts, &folder)?;
            say(&format!("the accounts page listens on {}", page.at));
            for note in config.accounts.notes(together) {
                say(&note);
            }
            Some(page)
        }
        _ => None,
    };

    let host = Host::open(HostSetup {
        identity,
        relay: config.relay(together),
        port: config.port,
        game: together.game(),
        lan: config.local_network,
        per_address: usize::from(config.per_address),
        names: config.addresses.clone(),
    })
    .map_err(|why| {
        let port = config.port;
        format!("the server can't open port {port}: {why} Is another server running?")
    })?;
    let mut hall = Hall::new(
        Arc::clone(&setup),
        usize::from(config.rooms),
        &config.banned,
    );
    hall.open(None)?;
    say(&format!("{name} is open on port {} (UDP)", host.port()));

    let (stop_saving, stopped) = mpsc::channel();
    let saving = std::thread::spawn({
        let setup = Arc::clone(&setup);
        move || save_now_and_then(&setup, &stopped)
    });

    let mut invite = String::new();
    let mut second = Instant::now();
    let mut failures = 0;
    while !STOP.load(Ordering::Relaxed) {
        while let Some(player) = host.arrival() {
            hall.arrive(player);
        }
        hall.tend();
        if second.elapsed() >= Duration::from_secs(1) {
            second = Instant::now();
            host.list(hall.listing(&name));
            if let Some(shop) = &setup.shop {
                shop.tend();
            }
            let now = host.ticket().map(|ticket| ticket.to_string());
            if let Some(now) = now.filter(|now| *now != invite) {
                invite = now;
                say(&format!("invite: {invite}"));
            }
            // The last room fell over, or never opened.
            if hall.rooms() == 0 {
                failures += 1;
                if failures > 5 {
                    say("no room stays open: stopping");
                    break;
                }
                hall.open(None)?;
            } else {
                failures = 0;
            }
        }
        std::thread::sleep(TICK);
    }

    say("stopping: the game saves first");
    hall.close();
    drop(stop_saving);
    let _ = saving.join();
    host.close();
    save_stores().map_err(|why| format!("the DataStores can't be written: {why}"))?;
    if let Some(ai) = &setup.people.ai {
        ai.save()
            .map_err(|why| format!("what players said about the AI can't be written: {why}"))?;
    }
    say("stopped");
    Ok(())
}

fn save_now_and_then(setup: &Setup, stopped: &mpsc::Receiver<()>) {
    let log = &setup.log;
    let mut wait = SAVE;
    let mut failed = false;
    while let Err(mpsc::RecvTimeoutError::Timeout) = stopped.recv_timeout(wait) {
        let began = Instant::now();
        let result = save_stores().and_then(|()| match &setup.people.ai {
            Some(ai) => ai.save(),
            None => Ok(()),
        });
        wait = SAVE.max(began.elapsed() * 20);
        match result {
            Err(why) if !failed => {
                log.say(
                    "server",
                    &format!("what is saved can't be written: {why}. Trying again"),
                );
                failed = true;
            }
            Ok(()) if failed => {
                log.say("server", "what is saved is written again");
                failed = false;
            }
            _ => {}
        }
    }
}

/// Ctrl+C, a service manager or a container asking to stop. Asking twice
/// doesn't wait for the game to save.
fn listen_for_stop() {
    std::thread::spawn(|| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let Ok(runtime) = runtime else {
            return;
        };
        runtime.block_on(async {
            while asked().await.is_ok() {
                if STOP.swap(true, Ordering::Relaxed) {
                    std::process::exit(1);
                }
            }
        });
    });
}

#[cfg(unix)]
async fn asked() -> std::io::Result<()> {
    use tokio::signal::unix::{signal, SignalKind};
    let mut ended = signal(SignalKind::terminate())?;
    let mut hung_up = signal(SignalKind::hangup())?;
    tokio::select! {
        key = tokio::signal::ctrl_c() => key,
        _ = ended.recv() => Ok(()),
        _ = hung_up.recv() => Ok(()),
    }
}

#[cfg(windows)]
async fn asked() -> std::io::Result<()> {
    use tokio::signal::windows;
    let mut closed = windows::ctrl_close()?;
    let mut off = windows::ctrl_shutdown()?;
    tokio::select! {
        key = tokio::signal::ctrl_c() => key,
        _ = closed.recv() => Ok(()),
        _ = off.recv() => Ok(()),
    }
}

#[cfg(test)]
mod tests;
