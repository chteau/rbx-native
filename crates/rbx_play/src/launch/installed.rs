//! Whether there is a Roblox client to open at all, asked before Play
//! publishes anything for it.

use std::process::Stdio;

use super::{command_for, Launcher};

impl Launcher {
    /// Whether something would take the `roblox://` link this launcher
    /// opens. [`Launcher::detect`] already asked `flatpak` for Sober and
    /// Roséline; the others ask the OS who handles the scheme. Blocking
    /// (runs a program on Linux and Windows).
    pub fn installed(self) -> bool {
        match self {
            Launcher::Sober | Launcher::Roseline => true,
            // Inside the sandbox only the portal knows the host's handlers.
            Launcher::XdgOpen if crate::sandbox::is_flatpak() => printed(
                "gdbus",
                &[
                    "call",
                    "--session",
                    "--dest=org.freedesktop.portal.Desktop",
                    "--object-path=/org/freedesktop/portal/desktop",
                    "--method=org.freedesktop.portal.OpenURI.SchemeSupported",
                    "roblox",
                    "{}",
                ],
            )
            .is_some_and(|answer| answer.contains("true")),
            Launcher::XdgOpen => {
                printed("xdg-mime", &["query", "default", "x-scheme-handler/roblox"])
                    .is_some_and(|handler| !handler.trim().is_empty())
            }
            Launcher::WindowsShell => printed("reg", &["query", r"HKCR\roblox"]).is_some(),
            #[cfg(target_os = "macos")]
            Launcher::MacOpen => crate::mac_client::installed(),
            #[cfg(not(target_os = "macos"))]
            Launcher::MacOpen => false,
        }
    }
}

/// What `program` printed, when it ran and exited 0.
fn printed(program: &str, args: &[&str]) -> Option<String> {
    let out = command_for(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flatpak_client_was_found_by_detect() {
        assert!(Launcher::Sober.installed());
        assert!(Launcher::Roseline.installed());
    }

    #[test]
    fn a_program_that_is_missing_or_fails_says_nothing() {
        assert_eq!(printed("rbx-native-no-such-program", &[]), None);
        assert_eq!(printed("cargo", &["no-such-subcommand"]), None);
    }
}
