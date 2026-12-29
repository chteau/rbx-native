//! The player as an Android app: the system loads this library, starts
//! [`android_main`] on a thread of its own, and the game is one of the
//! app's assets.

mod native;
mod phone;

pub(crate) use native::native;
pub(crate) use phone::{fill_screen, Phone};

use std::ffi::CString;
use std::io::Read;
use std::sync::OnceLock;

use jni::objects::{JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use winit::event_loop::EventLoop;
use winit::platform::android::activity::AndroidApp;
use winit::platform::android::EventLoopBuilderExtAndroid;

use crate::bundle::Bundle;
use crate::export::SIDECAR;

/// The app, for what Android only does in Java.
static APP: OnceLock<AndroidApp> = OnceLock::new();

#[no_mangle]
fn android_main(app: AndroidApp) {
    log_output();
    let _ = APP.set(app.clone());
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
    crate::desktop::play_on(events, bundle, None)
}

pub(crate) fn app() -> Option<&'static AndroidApp> {
    APP.get()
}

/// Runs `with` on the app's activity. `None` when Java had something against
/// it, or there is nothing.
fn activity<T>(
    with: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<Option<T>>,
) -> Option<T> {
    let app = APP.get()?;
    // SAFETY: both pointers are the running app's own, and outlive it.
    let (vm, activity) = unsafe {
        (
            JavaVM::from_raw(app.vm_as_ptr().cast()).ok()?,
            JObject::from_raw(app.activity_as_ptr().cast()),
        )
    };
    // For good: the game's thread asks at every step.
    let mut env = vm.attach_current_thread_permanently().ok()?;
    let done = env.with_local_frame(16, |env| with(env, &activity));
    if done.is_err() {
        // Left standing, it would fail whatever is called next.
        let _ = env.exception_clear();
    }
    done.ok().flatten()
}

/// Runs `with` on the system's `ClipboardManager`.
fn clipboard<T>(
    with: impl FnOnce(&mut JNIEnv, &JObject, &JObject) -> jni::errors::Result<Option<T>>,
) -> Option<T> {
    activity(|env, activity| {
        let name = env.new_string("clipboard")?;
        let service = env.call_method(
            activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&name)],
        )?;
        with(env, activity, &service.l()?)
    })
}

/// Shows `url` in the phone's browser. `None` when nothing does.
pub(crate) fn browse(url: &str) -> Option<()> {
    activity(|env, activity| {
        let url = env.new_string(url)?;
        let page = env.call_static_method(
            "android/net/Uri",
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(&url)],
        )?;
        let view = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[JValue::Object(&view), JValue::Object(&page.l()?)],
        )?;
        env.call_method(
            activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )?;
        Ok(Some(()))
    })
}

pub(crate) fn copy(text: &str) {
    clipboard(|env, _, manager| {
        let text = env.new_string(text)?;
        let label = env.new_string("Invite")?;
        let clip = env.call_static_method(
            "android/content/ClipData",
            "newPlainText",
            "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
            &[JValue::Object(&label), JValue::Object(&text)],
        )?;
        env.call_method(
            manager,
            "setPrimaryClip",
            "(Landroid/content/ClipData;)V",
            &[JValue::Object(&clip.l()?)],
        )?;
        Ok(Some(()))
    });
}

pub(crate) fn paste() -> Option<String> {
    clipboard(|env, activity, manager| {
        let clip = env
            .call_method(
                manager,
                "getPrimaryClip",
                "()Landroid/content/ClipData;",
                &[],
            )?
            .l()?;
        if clip.is_null() {
            return Ok(None);
        }
        let item = env
            .call_method(
                &clip,
                "getItemAt",
                "(I)Landroid/content/ClipData$Item;",
                &[JValue::Int(0)],
            )?
            .l()?;
        let text = env
            .call_method(
                &item,
                "coerceToText",
                "(Landroid/content/Context;)Ljava/lang/CharSequence;",
                &[JValue::Object(activity)],
            )?
            .l()?;
        let text = env
            .call_method(&text, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let text = JString::from(text);
        let text: String = env.get_string(&text)?.into();
        Ok(Some(text))
    })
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
