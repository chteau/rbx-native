//! The `rbxstudio` binary: [`rbx_studio::run_desktop`]. The editor itself is
//! the library, which `crates/rbx_android` also builds into the Android app.

// A GUI program on Windows: double-clicking it opens no console window next
// to the editor (closing that window used to kill the editor). The command
// line uses still print: `attach_parent_console` in the library.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    rbx_studio::run_desktop();
}
