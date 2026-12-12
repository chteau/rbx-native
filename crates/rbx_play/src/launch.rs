//! Opening the published sandbox in the Roblox client.

use std::io;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};

use crate::sober_config::SoberConfigOverlay;

mod client_log;
mod handoff;
mod ticket;
mod update;
pub use client_log::{fatal_treatment, ClientWatch};
pub use ticket::ticket_join_uri;

/// Everything outside `A-Z a-z 0-9 - _ . ~` is escaped.
const LAUNCH_DATA_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// `roblox://placeId=<id>&launchData=<percent-encoded data>`; `launchData`
/// is omitted when empty. Encodes everything outside `A-Z a-z 0-9 - _ . ~`.
pub fn join_uri(place_id: u64, launch_data: &str) -> String {
    if launch_data.is_empty() {
        return format!("roblox://placeId={place_id}");
    }
    let encoded = utf8_percent_encode(launch_data, LAUNCH_DATA_SET);
    format!("roblox://placeId={place_id}&launchData={encoded}")
}

/// `roblox://experiences/start?placeId=<id>&gameInstanceId=<job id>`: joins
/// that exact server, for a collaborator. `job_id` is percent-encoded.
pub fn join_server_uri(place_id: u64, job_id: &str) -> String {
    let encoded = utf8_percent_encode(job_id, LAUNCH_DATA_SET);
    format!("roblox://experiences/start?placeId={place_id}&gameInstanceId={encoded}")
}

/// Which program opens the URI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launcher {
    /// Linux: `flatpak run org.vinegarhq.Sober <uri>`.
    Sober,
    /// Linux: `flatpak run net.buwryy.Roseline <uri>`, Roblox's macOS
    /// client under Rosemary. Used when Sober isn't installed, or can't
    /// join games right now ([`Launcher::fallback`]).
    Roseline,
    /// Linux fallback: `xdg-open <uri>`.
    XdgOpen,
    /// Windows: `cmd /C start "" <uri>`.
    WindowsShell,
    /// macOS: `open <uri>`.
    MacOpen,
}

/// `Command::new(program)`, without the console window Windows would flash
/// for a console program (`cmd`, `tasklist`, `taskkill`) started from a GUI.
pub(crate) fn command_for(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// `CREATE_NO_WINDOW` from `winbase.h`.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub(crate) const SOBER_APP_ID: &str = "org.vinegarhq.Sober";
pub(crate) const ROSELINE_APP_ID: &str = "net.buwryy.Roseline";

/// `flatpak info <app_id>` exits 0.
fn flatpak_installed(app_id: &str) -> bool {
    command_for("flatpak")
        .args(["info", app_id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The user's own Flatpak installation when `flatpak` would miss it: it
/// looks under `$XDG_DATA_HOME/flatpak`, so a process given a data home of
/// its own (an isolated test setup) finds no Sober or Roséline, user
/// installs. `Some` when `FLATPAK_USER_DIR` is unset, the data home's
/// installation has neither, and `~/.local/share/flatpak` has one; the
/// editor sets it as `FLATPAK_USER_DIR` at start, which every `flatpak` it
/// runs inherits. The clients are checked for, not just the directory: any `flatpak` run
/// with that data home leaves an empty installation behind.
pub fn missed_user_flatpaks() -> Option<std::path::PathBuf> {
    missed_user_installation(
        std::env::var_os("FLATPAK_USER_DIR"),
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME"),
    )
}

fn missed_user_installation(
    user_dir: Option<std::ffi::OsString>,
    data_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<std::path::PathBuf> {
    if user_dir.is_some() {
        return None;
    }
    let sober = |installation: &std::path::Path| {
        [SOBER_APP_ID, ROSELINE_APP_ID]
            .iter()
            .any(|app| installation.join("app").join(app).is_dir())
    };
    let data_home = std::path::PathBuf::from(data_home?);
    if sober(&data_home.join("flatpak")) {
        return None;
    }
    let own = std::path::PathBuf::from(home?).join(".local/share/flatpak");
    sober(&own).then_some(own)
}
const CLIENT_EXE: &str = "RobloxPlayerBeta.exe";

const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const CLOSE_POLL: Duration = Duration::from_millis(200);

impl Launcher {
    /// The launcher for this OS. On Linux: `Sober` when
    /// `flatpak info org.vinegarhq.Sober` exits 0, else `Roseline` when
    /// `flatpak info net.buwryy.Roseline` does, else `XdgOpen`. Inside a
    /// Flatpak sandbox it is always `XdgOpen`: there is no `flatpak` binary
    /// there, `xdg-open` goes through the desktop portal's OpenURI, and
    /// Sober on the host takes the `roblox://` link.
    pub fn detect() -> Self {
        if cfg!(target_os = "windows") {
            Launcher::WindowsShell
        } else if cfg!(target_os = "macos") {
            Launcher::MacOpen
        } else if crate::sandbox::is_flatpak() {
            Launcher::XdgOpen
        } else {
            if flatpak_installed(SOBER_APP_ID) {
                Launcher::Sober
            } else if flatpak_installed(ROSELINE_APP_ID) {
                Launcher::Roseline
            } else {
                Launcher::XdgOpen
            }
        }
    }

    /// The client to try when this one can't join games: Roséline for
    /// Sober, when it is installed. Blocking (runs `flatpak info`).
    pub fn fallback(self) -> Option<Self> {
        (self == Launcher::Sober
            && !crate::sandbox::is_flatpak()
            && flatpak_installed(ROSELINE_APP_ID))
        .then_some(Launcher::Roseline)
    }

    /// The client a second client opens in, beside this one, as another
    /// account ([`ticket_join_uri`]): Roséline beside Sober, when installed.
    /// Sober runs one copy at a time ("An instance of Sober is already
    /// running", measured 2026-12-12), and Roséline signs in with the
    /// ticket the way roblox.com's Play button uses it. `None` anywhere
    /// else: Roblox's own clients run one copy each. Blocking (runs
    /// `flatpak info`).
    pub fn beside(self) -> Option<Self> {
        (self == Launcher::Sober
            && !crate::sandbox::is_flatpak()
            && flatpak_installed(ROSELINE_APP_ID))
        .then_some(Launcher::Roseline)
    }

    /// The Flatpak app id of a client run through `flatpak run`.
    fn app_id(self) -> Option<&'static str> {
        match self {
            Launcher::Sober => Some(SOBER_APP_ID),
            Launcher::Roseline => Some(ROSELINE_APP_ID),
            Launcher::XdgOpen | Launcher::WindowsShell | Launcher::MacOpen => None,
        }
    }

    /// The client's name, as Output shows it.
    pub fn name(self) -> &'static str {
        match self {
            Launcher::Sober => "Sober",
            Launcher::Roseline => "Roséline",
            Launcher::XdgOpen | Launcher::WindowsShell | Launcher::MacOpen => "Roblox",
        }
    }

    /// The command that opens `uri`; not spawned.
    pub fn command(self, uri: &str) -> Command {
        self.command_with(uri, &ClientOptions::default())
    }

    /// [`Launcher::command`] with `options` applied: Sober and Roséline run
    /// under `options.wrapper` with `options.flatpak_args` before their app
    /// id. The other launchers hand the URI to the OS and take no options.
    pub fn command_with(self, uri: &str, options: &ClientOptions) -> Command {
        match self {
            Launcher::Sober | Launcher::Roseline => {
                let mut cmd = match options.wrapper.split_first() {
                    Some((program, args)) => {
                        let mut cmd = command_for(program);
                        cmd.args(args).arg("flatpak");
                        cmd
                    }
                    None => command_for("flatpak"),
                };
                // Host certificate paths mean nothing inside the sandbox,
                // and `cargo run` sets both (openssl-probe): Sober then fails
                // every TLS check and won't start.
                cmd.env_remove("SSL_CERT_FILE")
                    .env_remove("SSL_CERT_DIR")
                    .arg("run")
                    .args(&options.flatpak_args)
                    .args([self.app_id().expect("a flatpak client"), uri]);
                cmd
            }
            Launcher::XdgOpen => {
                let mut cmd = command_for("xdg-open");
                cmd.arg(uri);
                cmd
            }
            Launcher::WindowsShell => {
                let mut cmd = command_for("cmd");
                cmd.args(["/C", "start", "", uri]);
                cmd
            }
            Launcher::MacOpen => {
                let mut cmd = command_for("open");
                cmd.arg(uri);
                cmd
            }
        }
    }

    /// Whether a Roblox client this launcher would start is already running.
    /// Sober and Roséline: `flatpak ps --columns=application` lists its app id.
    /// Windows: `tasklist /FI "IMAGENAME eq RobloxPlayerBeta.exe" /NH` lists it.
    /// Others: false. Errors running the probe count as not running.
    pub fn client_running(self) -> bool {
        let (program, args, needle): (&str, &[&str], &str) = match self {
            Launcher::Sober | Launcher::Roseline => (
                "flatpak",
                &["ps", "--columns=application"],
                self.app_id().expect("a flatpak client"),
            ),
            Launcher::WindowsShell => (
                "tasklist",
                &["/FI", "IMAGENAME eq RobloxPlayerBeta.exe", "/NH"],
                CLIENT_EXE,
            ),
            Launcher::XdgOpen | Launcher::MacOpen => return false,
        };
        command_for(program)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(needle))
    }

    /// Closes that running client so a new one can start (each allows one
    /// instance). Sober and Roséline: `flatpak kill <app id>`. Windows:
    /// `taskkill /IM RobloxPlayerBeta.exe /F`. Then waits up to 5 s for
    /// `client_running` to turn false. Others: Ok without doing anything.
    pub fn close_running_client(self) -> io::Result<()> {
        let mut cmd = match self {
            Launcher::Sober | Launcher::Roseline => {
                let mut cmd = command_for("flatpak");
                cmd.args(["kill", self.app_id().expect("a flatpak client")]);
                cmd
            }
            Launcher::WindowsShell => {
                let mut cmd = command_for("taskkill");
                cmd.args(["/IM", CLIENT_EXE, "/F"]);
                cmd
            }
            Launcher::XdgOpen | Launcher::MacOpen => return Ok(()),
        };
        // Exit status is ignored: the kill tool reports failure when nothing
        // is running, which is the state the caller wants anyway.
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;

        let deadline = Instant::now() + CLOSE_TIMEOUT;
        while self.client_running() {
            if Instant::now() >= deadline {
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            }
            thread::sleep(CLOSE_POLL);
        }
        Ok(())
    }

    /// Whether this launcher's process lives as long as the game client, so
    /// its exit means the client closed. True for `Sober` and `Roseline`
    /// (`flatpak run` waits for the app); false for the others, which hand
    /// off and return.
    pub fn tracks_client(self) -> bool {
        self.app_id().is_some()
    }
}

/// How one Play session's client is started, beyond the URI. Only Sober
/// honours these; see [`Launcher::command_with`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClientOptions {
    /// Keys set in Sober's `config.json` for this session only.
    pub sober_config: Vec<(String, serde_json::Value)>,
    /// `flatpak run` sandbox options, such as `--device=input`.
    pub flatpak_args: Vec<String>,
    /// A program and its arguments that `flatpak` runs under, such as an
    /// `nsenter` into a shaped network namespace.
    pub wrapper: Vec<String>,
}

/// A launched client. The editor polls `exited` (e.g. every 500 ms) and
/// stops the Play session when it returns true; dropping it kills the
/// process when the launcher tracks the client.
pub struct ClientProcess {
    pub launcher: Launcher,
    watch: ClientWatch,
    overlay: Option<SoberConfigOverlay>,
    /// Dropping it kills only the process it started, not every instance
    /// of its app: one of several clients of one app in the same Play.
    instance_only: bool,
}

impl ClientProcess {
    /// Spawns `launcher.command(uri)` with stdin and stdout null; Sober's
    /// stderr is read on a thread of its own ([`ClientWatch::unavailable`]),
    /// anything else's is null.
    pub fn spawn(launcher: Launcher, uri: &str) -> std::io::Result<Self> {
        Self::spawn_with(launcher, uri, &ClientOptions::default())
    }

    /// [`ClientProcess::spawn`] with `options`. Sober's config changes are
    /// written first and put back after the client exits; a failed spawn
    /// puts them back at once.
    pub fn spawn_with(
        launcher: Launcher,
        uri: &str,
        options: &ClientOptions,
    ) -> std::io::Result<Self> {
        let overlay = match (launcher, crate::sober_config::default_path()) {
            (Launcher::Sober, Some(path)) => {
                SoberConfigOverlay::apply(&path, &options.sober_config)?
            }
            _ => None,
        };
        let mut cmd = launcher.command_with(uri, options);
        // Only Sober says on stderr why it can't join; other clients keep
        // the old null.
        let stderr = match launcher {
            Launcher::Sober => Stdio::piped(),
            _ => Stdio::null(),
        };
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr);
        let child = cmd.spawn()?;
        Ok(ClientProcess {
            launcher,
            watch: ClientWatch::new(launcher, child),
            overlay,
            instance_only: false,
        })
    }

    /// [`ClientProcess::spawn`] for one more client beside others of the
    /// same app: dropping it ends only its own `flatpak run` (whose sandbox
    /// dies with it), so the other clients keep playing.
    pub fn spawn_instance(launcher: Launcher, uri: &str) -> std::io::Result<Self> {
        let mut client = Self::spawn(launcher, uri)?;
        client.instance_only = launcher.tracks_client();
        Ok(client)
    }

    /// `try_wait` reports an exit and the launcher tracks the client.
    pub fn exited(&self) -> bool {
        self.watch.exited()
    }

    /// The client logged that it cannot join games ([`fatal_treatment`]).
    pub fn unavailable(&self) -> Option<String> {
        self.watch.unavailable()
    }

    /// A handle another thread can check the client through.
    pub fn watch(&self) -> ClientWatch {
        self.watch.clone()
    }
}

impl Drop for ClientProcess {
    /// Ends the game client, not only the launcher: `flatpak run` going away
    /// leaves the sandboxed client running, and the Windows shell hand-off
    /// returns at once. The kill is fired without waiting for it, since
    /// this runs on the editor's UI thread.
    fn drop(&mut self) {
        if self.launcher.tracks_client() {
            let mut child = self.watch.child();
            let _ = child.kill();
            let _ = child.wait();
        }
        let kill = match self.launcher {
            _ if self.instance_only => None,
            Launcher::Sober | Launcher::Roseline => Some((
                "flatpak",
                vec!["kill", self.launcher.app_id().expect("a flatpak client")],
            )),
            Launcher::WindowsShell => Some(("taskkill", vec!["/IM", "RobloxPlayerBeta.exe", "/F"])),
            Launcher::XdgOpen | Launcher::MacOpen => None,
        };
        if let Some((program, args)) = kill {
            let _ = command_for(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        if let Some(overlay) = self.overlay.take() {
            overlay.restore_after_exit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{missed_user_installation, SOBER_APP_ID};

    #[test]
    fn an_isolated_data_home_still_finds_the_users_flatpaks() {
        let root = std::env::temp_dir().join(format!("rbx_play_flatpak_{}", std::process::id()));
        let home = root.join("home");
        let isolated = root.join("isolated");
        std::fs::create_dir_all(home.join(".local/share/flatpak/app").join(SOBER_APP_ID)).unwrap();
        // What any `flatpak` run with this data home leaves: an empty
        // installation, which still has no Sober.
        std::fs::create_dir_all(isolated.join("flatpak/repo")).unwrap();
        let find = |user_dir: Option<&str>, data_home: &std::path::Path| {
            missed_user_installation(
                user_dir.map(Into::into),
                Some(data_home.into()),
                Some(home.clone().into()),
            )
        };
        assert_eq!(
            find(None, &isolated),
            Some(home.join(".local/share/flatpak"))
        );
        // Flatpak already finds it, or was told where to look.
        assert_eq!(find(None, &home.join(".local/share")), None);
        assert_eq!(find(Some("/elsewhere"), &isolated), None);
        // No data home set: flatpak's own default is the home one.
        assert_eq!(
            missed_user_installation(None, None, Some(home.clone().into())),
            None
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
