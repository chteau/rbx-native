//! The player as an Android app: the system loads this library, starts
//! [`android_main`] on a thread of its own, and the game is one of the
//! app's assets.

use std::ffi::CString;
use std::io::Read;

use winit::event_loop::EventLoop;
use winit::platform::android::activity::AndroidApp;
use winit::platform::android::EventLoopBuilderExtAndroid;

use crate::bundle::Bundle;
use crate::export::SIDECAR;

#[no_mangle]
fn android_main(app: AndroidApp) {
    log_output();
    if let Err(why) = play(app) {
        eprintln!("{why}");
    }
}

fn play(app: AndroidApp) -> Result<(), String> {
    let name = CString::new(SIDECAR).map_err(|err| err.to_string())?;
    let mut asset = (app.asset_manager().open(&name)).ok_or("there is no game in this app")?;
    let mut bytes = Vec::with_capacity(asset.length());
    asset
        .read_to_end(&mut bytes)
        .map_err(|err| format!("the game can't be read: {err}"))?;
    let bundle = Bundle::read(bytes).map_err(|err| err.to_string())?;
    if let Some(folder) = app.internal_data_path() {
        // What `dirs` and friends go by; Android sets neither.
        std::env::set_var("HOME", &folder);
        std::env::set_var("XDG_DATA_HOME", &folder);
    }
    let events = EventLoop::builder()
        .with_android_app(app)
        .build()
        .map_err(|err| format!("could not open a window: {err}"))?;
    crate::desktop::play_on(events, bundle)
}

/// Sends what the game and the engine print to the system's log: an app's
/// own output goes nowhere.
fn log_output() {
    let mut ends = [0; 2];
    // SAFETY: `ends` has room for the two descriptors; each is used by one
    // side only from here on.
    unsafe {
        if libc::pipe(ends.as_mut_ptr()) != 0 {
            return;
        }
        libc::dup2(ends[1], libc::STDOUT_FILENO);
        libc::dup2(ends[1], libc::STDERR_FILENO);
        libc::close(ends[1]);
    }
    // SAFETY: the reading end is this thread's alone.
    let pipe = unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(ends[0]) };
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::BufReader::new(pipe).split(b'\n') {
            let Ok(Ok(line)) = line.map(CString::new) else {
                continue;
            };
            // SAFETY: both strings end in a zero.
            unsafe {
                __android_log_write(4, c"game".as_ptr(), line.as_ptr());
            }
        }
    });
}

#[link(name = "log")]
extern "C" {
    fn __android_log_write(
        priority: i32,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> i32;
}
