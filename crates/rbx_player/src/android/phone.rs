//! What the phone's screen is like and having all of it, and the gamepads
//! that are connected. Android only
//! answers and obeys on its main thread, so the game asks there and reads
//! what came back later.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jni::objects::{JIntArray, JObject, JValue};
use jni::JNIEnv;

use super::{activity, APP};
use crate::desktop::edges;

/// How often the phone is looked at. Turned upside down, the camera's hole is
/// on the other side, and nothing says so: the screen keeps its size.
const EVERY: Duration = Duration::from_secs(1);

/// `Build.VERSION_CODES`: what came with Android 11 and 12.
const R: i32 = 30;
const S: i32 = 31;

/// `LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES`: beside the camera too.
const SHORT_EDGES: i32 = 1;
/// `BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE`: over the game, and gone again
/// by themselves.
const BY_SWIPE: i32 = 2;
/// The same before Android 11, of `View.SYSTEM_UI_FLAG_`: HIDE_NAVIGATION,
/// FULLSCREEN, LAYOUT_STABLE, LAYOUT_HIDE_NAVIGATION, LAYOUT_FULLSCREEN and
/// IMMERSIVE_STICKY.
const NO_BARS: i32 = 0x2 | 0x4 | 0x100 | 0x200 | 0x400 | 0x1000;

/// `InputDevice.SOURCE_GAMEPAD` and `SOURCE_JOYSTICK`: it has a pad's buttons
/// and it has sticks. Some phones say the first of their fingerprint reader.
const GAMEPAD: i32 = 0x401 | 0x0100_0010;

#[derive(Clone, Default, PartialEq)]
struct Seen {
    /// The space to leave on the left, top, right and bottom, in pixels.
    edges: [f32; 4],
    /// The gamepads' device ids.
    pads: Vec<i32>,
}

#[derive(Default)]
pub(crate) struct Phone {
    /// What the main thread saw last.
    seen: Arc<Mutex<Seen>>,
    /// What the game goes by.
    known: Seen,
    asked: Option<Instant>,
}

impl Phone {
    /// Whether something is different since the last call.
    pub(crate) fn changed(&mut self) -> bool {
        if self.asked.is_none_or(|at| at.elapsed() >= EVERY) {
            self.asked = Some(Instant::now());
            let seen = self.seen.clone();
            on_main_thread(move |env, activity| {
                if let Some(now) = look(env, activity)? {
                    *lock(&seen) = now;
                }
                Ok(())
            });
        }
        let seen = lock(&self.seen);
        let changed = *seen != self.known;
        if changed {
            self.known = seen.clone();
        }
        changed
    }

    /// The space to leave on the left, top, right and bottom, in pixels.
    pub(crate) fn edges(&self) -> [f32; 4] {
        self.known.edges
    }

    /// The gamepads connected, by their device ids.
    pub(crate) fn pads(&self) -> &[i32] {
        &self.known.pads
    }
}

fn lock(seen: &Mutex<Seen>) -> std::sync::MutexGuard<'_, Seen> {
    // Only ever replaced whole, so it's right whatever happened.
    seen.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Gives the game the whole screen. The system's bars come back whenever the
/// app was left, so this is asked again each time it is back in front, and
/// never in between: that would shut the bars somebody just swiped in.
pub(crate) fn fill_screen() {
    on_main_thread(hide_bars);
}

fn on_main_thread(
    with: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<()> + Send + 'static,
) {
    if let Some(app) = APP.get() {
        app.run_on_java_main_thread(Box::new(move || {
            activity(|env, activity| with(env, activity).map(Some));
        }));
    }
}

fn version(env: &mut JNIEnv) -> jni::errors::Result<i32> {
    env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
        .i()
}

fn window<'a>(env: &mut JNIEnv<'a>, activity: &JObject) -> jni::errors::Result<JObject<'a>> {
    env.call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?
        .l()
}

/// The view that all of the window is in.
fn decor<'a>(env: &mut JNIEnv<'a>, window: &JObject) -> jni::errors::Result<JObject<'a>> {
    env.call_method(window, "getDecorView", "()Landroid/view/View;", &[])?
        .l()
}

fn hide_bars(env: &mut JNIEnv, activity: &JObject) -> jni::errors::Result<()> {
    let window = window(env, activity)?;
    let layout = env
        .call_method(
            &window,
            "getAttributes",
            "()Landroid/view/WindowManager$LayoutParams;",
            &[],
        )?
        .l()?;
    env.set_field(
        &layout,
        "layoutInDisplayCutoutMode",
        "I",
        JValue::Int(SHORT_EDGES),
    )?;
    env.call_method(
        &window,
        "setAttributes",
        "(Landroid/view/WindowManager$LayoutParams;)V",
        &[JValue::Object(&layout)],
    )?;
    // Asked first: without that view there is no controller either.
    let decor = decor(env, &window)?;
    if version(env)? < R {
        let flags = [JValue::Int(NO_BARS)];
        env.call_method(&decor, "setSystemUiVisibility", "(I)V", &flags)?;
        return Ok(());
    }
    env.call_method(
        &window,
        "setDecorFitsSystemWindows",
        "(Z)V",
        &[JValue::Bool(0)],
    )?;
    let bars = env
        .call_method(
            &window,
            "getInsetsController",
            "()Landroid/view/WindowInsetsController;",
            &[],
        )?
        .l()?;
    if bars.is_null() {
        return Ok(());
    }
    env.call_method(
        &bars,
        "setSystemBarsBehavior",
        "(I)V",
        &[JValue::Int(BY_SWIPE)],
    )?;
    let which = env
        .call_static_method("android/view/WindowInsets$Type", "systemBars", "()I", &[])?
        .i()?;
    env.call_method(&bars, "hide", "(I)V", &[JValue::Int(which)])?;
    Ok(())
}

/// `None` while the window isn't on the screen.
fn look(env: &mut JNIEnv, activity: &JObject) -> jni::errors::Result<Option<Seen>> {
    let window = window(env, activity)?;
    let decor = decor(env, &window)?;
    let insets = env
        .call_method(
            &decor,
            "getRootWindowInsets",
            "()Landroid/view/WindowInsets;",
            &[],
        )?
        .l()?;
    if insets.is_null() {
        return Ok(None);
    }
    Ok(Some(Seen {
        edges: edges::clear(cutout(env, &insets)?, corners(env, &insets)?),
        pads: pads(env)?,
    }))
}

fn pads(env: &mut JNIEnv) -> jni::errors::Result<Vec<i32>> {
    const DEVICE: &str = "android/view/InputDevice";
    let ids = env
        .call_static_method(DEVICE, "getDeviceIds", "()[I", &[])?
        .l()?;
    let ids = JIntArray::from(ids);
    let mut all = vec![0; env.get_array_length(&ids)? as usize];
    env.get_int_array_region(&ids, 0, &mut all)?;
    let mut pads = Vec::new();
    for id in all {
        let device = env
            .call_static_method(
                DEVICE,
                "getDevice",
                "(I)Landroid/view/InputDevice;",
                &[JValue::Int(id)],
            )?
            .l()?;
        // Gone since it was listed.
        if device.is_null() {
            continue;
        }
        let sources = env.call_method(&device, "getSources", "()I", &[])?.i()?;
        if sources & GAMEPAD == GAMEPAD {
            pads.push(id);
        }
        env.delete_local_ref(device)?;
    }
    Ok(pads)
}

fn cutout(env: &mut JNIEnv, insets: &JObject) -> jni::errors::Result<[f32; 4]> {
    let cutout = env
        .call_method(
            insets,
            "getDisplayCutout",
            "()Landroid/view/DisplayCutout;",
            &[],
        )?
        .l()?;
    let mut out = [0.; 4];
    if cutout.is_null() {
        return Ok(out);
    }
    let sides = ["Left", "Top", "Right", "Bottom"];
    for (side, out) in sides.iter().zip(&mut out) {
        let name = format!("getSafeInset{side}");
        *out = env.call_method(&cutout, name, "()I", &[])?.i()? as f32;
    }
    Ok(out)
}

/// How round the corners are, from the top left on clockwise, which is how
/// `RoundedCorner` counts them.
fn corners(env: &mut JNIEnv, insets: &JObject) -> jni::errors::Result<[f32; 4]> {
    let mut out = [0.; 4];
    if version(env)? < S {
        return Ok(out);
    }
    for (corner, out) in (0..).zip(&mut out) {
        let round = env
            .call_method(
                insets,
                "getRoundedCorner",
                "(I)Landroid/view/RoundedCorner;",
                &[JValue::Int(corner)],
            )?
            .l()?;
        if !round.is_null() {
            *out = env.call_method(&round, "getRadius", "()I", &[])?.i()? as f32;
        }
    }
    Ok(out)
}
