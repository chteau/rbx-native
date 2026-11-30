//! The parts of `rbxstudio`'s command line that answer before a window, a GPU
//! or a place file are ever needed, `--help`, a usage error, and a `--run`
//! script that isn't there.
//!
//! Unit tests cover the parser itself (`src/cli/tests.rs`); what they cannot
//! reach is `main`'s side of the contract, which is what a CI job or a wrapper
//! script actually depends on: which stream each of these lands on, and which
//! exit code comes back. Everything past that point opens a window, so it has
//! no place in a headless test suite.

use std::process::{Command, Output};

/// Runs the binary against an empty config directory: a launch that got
/// as far as `key_store::restore` would otherwise move the developer's own
/// `api_key` file into their keyring and delete it (it happened once).
fn rbxstudio(arguments: &[&str]) -> Output {
    let config = std::env::temp_dir().join(format!("rbx_studio_cli_test_{}", std::process::id()));
    Command::new(env!("CARGO_BIN_EXE_rbxstudio"))
        .args(arguments)
        .env("XDG_CONFIG_HOME", &config)
        .env("APPDATA", &config)
        .env_remove("RBX_API_KEY")
        .env("RBX_NATIVE_KEYRING", "none")
        .output()
        .expect("rbxstudio is built alongside this test")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn help_prints_the_usage_text_on_stdout_and_succeeds() {
    let output = rbxstudio(&["--help"]);

    assert_eq!(output.status.code(), Some(0));
    let printed = stdout(&output);
    assert!(
        printed.starts_with("usage: rbxnative"),
        "unexpected --help output: {printed}"
    );
    // A caller piping `--help` into a pager should not have to merge streams
    // to read it.
    assert!(stderr(&output).is_empty());
}

#[test]
fn a_usage_error_prints_on_stderr_and_exits_two() {
    // A bare launch is not one: it opens the setup wizard or Home.
    for arguments in [
        &["one.rbxl", "two.rbxl"][..],
        &["--bogus", "place.rbxl"][..],
    ] {
        let output = rbxstudio(arguments);

        assert_eq!(output.status.code(), Some(2), "for {arguments:?}");
        assert!(
            stderr(&output).contains("usage: rbxnative"),
            "for {arguments:?}: {}",
            stderr(&output)
        );
    }
}

// The place file below does not exist either: this has to fail on the script
// first, before anything tries to open a window to draw the place in.
#[test]
fn a_run_script_that_cannot_be_read_stops_before_the_place_is_opened() {
    let output = rbxstudio(&["--run", "no/such/script.luau", "no/such/place.rbxl"]);

    assert_eq!(output.status.code(), Some(1));
    let reported = stderr(&output);
    assert!(
        reported.contains("no/such/script.luau"),
        "the failure should name the script: {reported}"
    );
    assert!(
        !reported.contains("no/such/place.rbxl"),
        "the place should not have been reached yet: {reported}"
    );
}

/// A terminal closed after the launch leaves stdout a pipe nobody reads:
/// printing to it fails, and that must not be a panic (on Windows it was
/// one inside a window procedure, which aborts the editor).
#[test]
fn printing_to_a_closed_stdout_is_not_a_crash() {
    let config = std::env::temp_dir().join(format!("rbx_studio_cli_closed_{}", std::process::id()));
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_rbxstudio"))
        .arg("--help")
        .env("XDG_CONFIG_HOME", &config)
        .env("APPDATA", &config)
        .env_remove("RBX_API_KEY")
        .env("RBX_NATIVE_KEYRING", "none")
        .stdout(writer)
        .stderr(std::process::Stdio::piped())
        .output()
        .expect("rbxstudio is built alongside this test");

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(!stderr(&output).contains("panicked"), "{}", stderr(&output));
}
