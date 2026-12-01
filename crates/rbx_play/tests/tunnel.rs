use std::path::PathBuf;

use rbx_play::tunnel::{scrape_url, TunnelProvider};

fn cloudflared() -> TunnelProvider {
    TunnelProvider::Cloudflared {
        binary: PathBuf::from("cloudflared"),
    }
}

#[test]
fn scrape_url_finds_cloudflared_url_in_log_line() {
    let line = "2026-10-14T10:00:00Z INF |  https://abc-def.trycloudflare.com  |";
    assert_eq!(
        scrape_url(line, &cloudflared().url_pattern()).as_deref(),
        Some("https://abc-def.trycloudflare.com")
    );
}

#[test]
fn scrape_url_returns_none_without_url() {
    let line = "2026-10-14T10:00:00Z INF Starting tunnel connection";
    assert_eq!(scrape_url(line, &cloudflared().url_pattern()), None);
}

#[test]
fn scrape_url_returns_none_for_invalid_regex() {
    let line = "2026-10-14T10:00:00Z INF |  https://abc-def.trycloudflare.com  |";
    assert_eq!(scrape_url(line, "(["), None);
}

#[test]
fn cloudflared_command_line_points_at_loopback_port() {
    let (program, args) = cloudflared().command_line(4242);
    assert_eq!(program, PathBuf::from("cloudflared"));
    assert_eq!(
        args,
        vec![
            "tunnel".to_owned(),
            "--no-autoupdate".to_owned(),
            "--url".to_owned(),
            "http://127.0.0.1:4242".to_owned(),
        ]
    );
}

#[test]
fn custom_command_line_replaces_every_port_placeholder() {
    let provider = TunnelProvider::Custom {
        program: PathBuf::from("sh"),
        args: vec![
            "-c".to_owned(),
            "echo https://x{port}.example.test; echo {port}".to_owned(),
        ],
        url_pattern: "https://[a-z0-9]+\\.example\\.test".to_owned(),
    };
    let (program, args) = provider.command_line(7);
    assert_eq!(program, PathBuf::from("sh"));
    assert_eq!(
        args,
        vec![
            "-c".to_owned(),
            "echo https://x7.example.test; echo 7".to_owned(),
        ]
    );
}

#[cfg(unix)]
mod unix_start {
    use std::path::PathBuf;
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    use rbx_play::tunnel::{TunnelError, TunnelProvider};

    fn echo_provider(script: &str) -> TunnelProvider {
        TunnelProvider::Custom {
            program: PathBuf::from("sh"),
            args: vec!["-c".to_owned(), script.to_owned()],
            url_pattern: "https://[a-z0-9]+\\.example\\.test".to_owned(),
        }
    }

    fn process_alive(pid: u32) -> bool {
        Command::new("kill")
            .arg("-0")
            .arg(pid.to_string())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    #[test]
    fn start_returns_scraped_public_url() {
        let provider = TunnelProvider::Custom {
            program: PathBuf::from("sh"),
            args: vec![
                "-c".to_owned(),
                "echo starting; echo url=https://x{port}.example.test >&2; sleep 30".to_owned(),
            ],
            url_pattern: "https://[a-z0-9]+\\.example\\.test".to_owned(),
        };
        let tunnel = provider
            .start(7, Duration::from_secs(5))
            .expect("tunnel should start");
        assert_eq!(tunnel.public_url, "https://x7.example.test");
    }

    #[test]
    fn start_times_out_when_no_url_is_printed() {
        let provider = echo_provider("echo nothing to see; sleep 30");
        let result = provider.start(7, Duration::from_millis(300));
        assert!(
            matches!(result, Err(TunnelError::Timeout)),
            "expected Timeout, got {:?}",
            result.err()
        );
    }

    #[test]
    fn start_reports_exit_with_last_output() {
        let provider = echo_provider("echo oops; exit 3");
        match provider.start(7, Duration::from_secs(5)) {
            Err(TunnelError::Exited(text)) => {
                assert!(text.contains("oops"), "exit text was {text:?}");
            }
            other => panic!("expected Exited, got {:?}", other.err()),
        }
    }

    #[test]
    fn start_reports_spawn_error_for_missing_program() {
        let provider = TunnelProvider::Custom {
            program: PathBuf::from("/nonexistent/rbx-play-no-such-tunnel-binary"),
            args: Vec::new(),
            url_pattern: "https://[a-z0-9]+\\.example\\.test".to_owned(),
        };
        assert!(matches!(
            provider.start(7, Duration::from_secs(5)),
            Err(TunnelError::Spawn(_))
        ));
    }

    #[test]
    fn dropping_tunnel_kills_child() {
        let provider = echo_provider("echo https://x7.example.test; sleep 30");
        let tunnel = provider
            .start(7, Duration::from_secs(5))
            .expect("tunnel should start");
        let pid = tunnel.child.id();
        assert!(process_alive(pid), "child should be running before drop");

        drop(tunnel);

        let deadline = Instant::now() + Duration::from_secs(2);
        while process_alive(pid) {
            assert!(
                Instant::now() < deadline,
                "child {pid} still alive 2 s after drop"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn tunnel_survives_logging_after_the_url() {
        // cloudflared keeps logging once its URL is out; a closed pipe
        // would kill it with SIGPIPE on the next line.
        let mut tunnel = echo_provider(
            "echo https://abc.example.test; sleep 0.2; i=0; \
             while [ $i -lt 30 ]; do echo log line $i >&2 || exit 9; sleep 0.02; i=$((i+1)); done; sleep 30",
        )
        .start(1, Duration::from_secs(5))
        .expect("tunnel starts");
        thread::sleep(Duration::from_millis(800));
        // try_wait, not kill -0: an unreaped dead child is a zombie kill -0 still finds.
        assert!(
            matches!(tunnel.child.try_wait(), Ok(None)),
            "tunnel died after its URL"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn tunnel_ends_when_its_spawning_thread_dies() {
        // A killed or crashed editor never runs `Tunnel`'s Drop; the kernel's
        // parent-death signal ends the tunnel instead. It follows the thread
        // that spawned the child, which is what this test ends.
        let (pid_tx, pid_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let tunnel = echo_provider("echo https://abc.example.test; sleep 30")
                .start(1, Duration::from_secs(5))
                .expect("tunnel starts");
            pid_tx.send(tunnel.child.id()).expect("send pid");
            // Skip Drop, as a crash would.
            std::mem::forget(tunnel);
        })
        .join()
        .expect("spawning thread");
        let pid = pid_rx.recv().expect("pid");
        let alive = |pid: u32| {
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .ok()
                .and_then(|stat| {
                    let state = stat
                        .rsplit(')')
                        .next()?
                        .split_whitespace()
                        .next()?
                        .to_owned();
                    Some(state != "Z" && state != "X")
                })
                .unwrap_or(false)
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while alive(pid) && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(
            !alive(pid),
            "the tunnel outlived the thread that started it"
        );
    }
}

mod cooldown {
    use std::time::Duration;

    use rbx_play::tunnel::{Cooldown, TunnelError, TunnelProvider, COOLDOWN_MAX, COOLDOWN_START};

    // The fake tunnels below are tiny shell scripts. Windows has no `sh`
    // unless Git for Windows happens to put one on `PATH` (GitHub's runners
    // do, a stock machine running `check.ps1` doesn't), so there they're
    // the same scripts in Windows PowerShell, which every install ships.
    // `cmd /C` is no use here: its quoting can't survive the escaping
    // `Command` applies to an argument holding a path with spaces.
    #[cfg(not(windows))]
    fn script(body: &str) -> TunnelProvider {
        TunnelProvider::Custom {
            program: "sh".into(),
            args: vec!["-c".to_owned(), body.to_owned()],
            url_pattern: r"https://[a-z0-9]+\.example\.test".to_owned(),
        }
    }

    #[cfg(windows)]
    fn script(body: &str) -> TunnelProvider {
        TunnelProvider::Custom {
            program: "powershell".into(),
            args: vec![
                "-NoProfile".to_owned(),
                "-NonInteractive".to_owned(),
                "-Command".to_owned(),
                body.to_owned(),
            ],
            url_pattern: r"https://[a-z0-9]+\.example\.test".to_owned(),
        }
    }

    /// A script that prints `line` to stderr and exits 1, as cloudflared
    /// does when it gives up.
    fn fails_with(line: &str) -> String {
        if cfg!(windows) {
            format!("[Console]::Error.WriteLine('{line}'); exit 1")
        } else {
            format!("echo '{line}' >&2; exit 1")
        }
    }

    /// A script that creates `path`, proof that it ran at all.
    fn touches(path: &std::path::Path) -> String {
        if cfg!(windows) {
            format!(
                "New-Item -ItemType File -Path '{}' | Out-Null",
                path.display()
            )
        } else {
            format!("touch {}", path.display())
        }
    }

    /// A script that prints `url` to stdout and stays up, as a tunnel does.
    fn serves(url: &str) -> String {
        if cfg!(windows) {
            format!("[Console]::Out.WriteLine('{url}'); [Console]::Out.Flush(); Start-Sleep 30")
        } else {
            format!("echo {url}; sleep 30")
        }
    }

    const REFUSED: &str =
        "ERR failed to request quick Tunnel: quick tunnel provisioning failed with status 429";

    #[test]
    fn a_429_turns_tunnels_off_for_a_while_and_doubles() {
        let dir = tempfile::tempdir().unwrap();
        let cooldown = Cooldown::new(dir.path().join("state/tunnel_cooldown"));
        let refused = script(&fails_with(REFUSED))
            .start_gated(1, Duration::from_secs(10), &cooldown)
            .err()
            .expect("refused");
        assert!(
            matches!(refused, TunnelError::RateLimited { retry_in } if retry_in == COOLDOWN_START)
        );
        assert!(refused.to_string().contains("rate limiting"), "{refused}");
        assert!(refused.to_string().contains("5 min"), "{refused}");

        // Another start (or a relaunch, reading the same file) runs nothing.
        let marker = dir.path().join("ran");
        let again = script(&touches(&marker))
            .start_gated(1, Duration::from_secs(10), &Cooldown::new(cooldown.path()))
            .err()
            .expect("refused");
        assert!(
            matches!(again, TunnelError::RateLimited { retry_in } if retry_in <= COOLDOWN_START)
        );
        assert!(!marker.exists(), "a tunnel was started during the cooldown");

        // The next refusal in a row waits twice as long, up to the cap.
        assert_eq!(cooldown.refused(), COOLDOWN_START * 2);
        for _ in 0..10 {
            cooldown.refused();
        }
        assert_eq!(cooldown.refused(), COOLDOWN_MAX);
    }

    #[test]
    fn other_failures_and_successes_leave_no_cooldown() {
        let dir = tempfile::tempdir().unwrap();
        let cooldown = Cooldown::new(dir.path().join("tunnel_cooldown"));
        let failed = script(&fails_with("some other error"))
            .start_gated(1, Duration::from_secs(10), &cooldown)
            .err()
            .expect("refused");
        assert!(matches!(failed, TunnelError::Exited(_)));
        assert_eq!(cooldown.remaining(), None);

        cooldown.refused();
        std::fs::write(cooldown.path(), "0 600\n").unwrap();
        let tunnel = script(&serves("https://abc.example.test"))
            .start_gated(1, Duration::from_secs(10), &cooldown)
            .unwrap();
        assert_eq!(tunnel.public_url, "https://abc.example.test");
        assert!(!cooldown.path().exists(), "a started tunnel clears it");
    }
}
