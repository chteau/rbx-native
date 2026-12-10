//! The JNI surface of the `androidx.games:games-activity` AAR's
//! `GameActivity` base class — the native methods it declares and calls
//! itself, which must all exist for the class to link when it loads
//! `librbx_android.so` in `onCreate`.
//!
//! Only one of them does work: `initializeNativeCode`, which every
//! `GameActivity.onCreate` — an Activity recreation included — calls first.
//! It registers the Activity with `gpui-pre-mobile` (the IME and the
//! platform's Java callbacks find it through that registry) and starts the
//! host-driven render thread with the editor's mobile boot, once per
//! process; on a recreation the thread, the GPUI application and the
//! editor's state all survive, and the new surface re-attaches to them (see
//! `gpui_mobile::android::host`).
//!
//! The rest are no-ops: input and surfaces are driven from Kotlin, through
//! [`super::bridge`], in the currency the host speaks, rather than through
//! the GameActivity glue `android-activity`-based apps use. GameActivity
//! still calls its own `onTouchEventNative`/`onSurfaceCreatedNative`/… —
//! `MainActivity` does not reach them, and were something to, returning
//! `false`/doing nothing is inert.

// As `bridge`: the module's functions are imported directly so the `jni`
// crate name stays free for the types the signatures below use.
use gpui_mobile::android::jni::{get_string, install_panic_hook, set_host_activity};
use jni::objects::JObject;
use jni::sys::{jboolean, jlong, jobject};

/// `initializeNativeCode(String internalDataPath, String obbPath, String
/// externalDataPath, AssetManager assetMgr, byte[] savedState, Configuration
/// config) -> long`, called from `GameActivity.onCreate` before anything
/// else — every time the Activity is (re)created.
///
/// Returns a non-zero handle (ours is `1`); GameActivity treats `0` as
/// failure and reads `getDlError` for the reason, which we never give it.
///
/// # Safety
/// Called by JNI, with `thiz` the `MainActivity` being created and valid
/// local references for the parameters.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_initializeNativeCode(
    env: *mut jni::sys::JNIEnv,
    thiz: jobject,
    internal_data_path: jni::sys::jstring,
    _obb_path: jni::sys::jstring,
    _external_data_path: jni::sys::jstring,
    _asset_manager: jobject,
    _saved_state: jni::sys::jbyteArray,
    _config: jobject,
) -> jlong {
    // Rust's `log` → logcat, once per process, before the render thread
    // starts saying anything.
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("rbxstudio")
            .with_max_level(log::LevelFilter::Info),
    );
    // A panic on the render thread would abort the process through the
    // platform's hooks; install them while the JVM is reachable.
    install_panic_hook();

    // `set_host_activity` — which records the Activity *and the JavaVM*
    // every later `with_env` in the process reaches its `Env`s through —
    // must run on the env JNI handed this entry point, so this first hop
    // cannot itself be a `with_env`: that is exactly the bootstrap circle
    // that failed the first launch on a device ("JavaVM not available",
    // which GameActivity reports as "Unable to initialize native code").
    // jni 0.22's currency for "the env of the native call I am" is
    // `EnvUnowned`.
    //
    // SAFETY: `env` is the environment of this very call, on this thread.
    let mut env = unsafe { jni::EnvUnowned::from_raw(env) };
    // The registration's failure has to ride along rather than be the
    // closure's error: `EnvOutcome`'s resolve wants the jni crate's own
    // error type, and `set_host_activity` answers with a String.
    let mut registered: Result<(), String> = Ok(());
    let (path, cache_path): (String, String) = env
        .with_env(|env| -> Result<(String, String), jni::errors::Error> {
            let path = unsafe { JObject::from_raw(env, internal_data_path as jobject) };
            let path = get_string(env, &path);
            // `thiz` is the live Activity: the platform's IME (its
            // `gpuiShowKeyboard` & co.) and Java-side helpers find it
            // through this registry, and a recreated Activity replaces
            // the entry.
            let activity = unsafe { JObject::from_raw(env, thiz as jobject) };
            registered = set_host_activity(env, &activity);
            init_ndk_context(env, &activity)?;
            // The system cache dir the editor's downloads land in. Android
            // sets no HOME or XDG_* for the process, and GameActivity's
            // fixed signature has no slot for it, so ask the Activity —
            // the same object whose `getFilesDir()` supplied `path`.
            let cache_file = env
                .call_method(
                    &activity,
                    jni::jni_str!("getCacheDir"),
                    jni::jni_sig!("()Ljava/io/File;"),
                    &[],
                )?
                .l()?;
            let cache_str = env
                .call_method(
                    &cache_file,
                    jni::jni_str!("getAbsolutePath"),
                    jni::jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            let cache_path = get_string(env, &cache_str);
            Ok((path, cache_path))
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    if let Err(error) = registered {
        log::error!("rbx_android: could not register the Activity: {error}");
        return 0;
    }

    // The render thread, the GPUI application and the editor's state: once
    // per process, on the first Activity; later calls are no-ops inside.
    super::boot::start(
        if path.is_empty() {
            None
        } else {
            Some(path.as_str())
        },
        if cache_path.is_empty() {
            None
        } else {
            Some(cache_path.as_str())
        },
    );
    // A later Activity (the app reopened after Back, say) starts the way the
    // manifest says: turn it to the saved orientation again.
    rbx_studio::mobile::reapply_orientation();
    1
}

/// `getDlError() -> String`. Never called — `initializeNativeCode` never
/// reports failure — but declared by the base class.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_getDlError(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
) -> jni::sys::jstring {
    std::ptr::null_mut()
}

/// `terminateNativeCode(long)`, from `GameActivity.onDestroy`. The render
/// thread outlives every Activity by design — a recreation re-attaches its
/// surface to the GPUI window that survived — so there is nothing to
/// terminate; the process going away is what stops the editor.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_terminateNativeCode(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
) {
}

/// `onStartNative(long)`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onStartNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
) {
}

/// `onResumeNative(long)`. Resume reaches the host from Kotlin
/// (`MainActivity.onResume` → `nativeResumed`), so this stays inert.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onResumeNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
) {
}

/// `onSaveInstanceStateNative(long) -> byte[]`. The editor keeps no Java-side
/// state; its own persistence is the config directory under
/// `getFilesDir()`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onSaveInstanceStateNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
) -> jni::sys::jbyteArray {
    std::ptr::null_mut()
}

/// `onPauseNative(long)`. Pausing reaches the host from Kotlin
/// (`MainActivity.onPause` → `nativePaused`).
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onPauseNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
) {
}

/// `onStopNative(long)`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onStopNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
) {
}

/// `onConfigurationChangedNative(long, Configuration)`. Density changes
/// arrive with the new surface, which the host already scales by.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onConfigurationChangedNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _config: jobject,
) {
}

/// `onTrimMemoryNative(long, int)`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onTrimMemoryNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _level: jni::sys::jint,
) {
}

/// `onWindowFocusChangedNative(long, boolean)`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onWindowFocusChangedNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _focused: jboolean,
) {
}

/// `onSurfaceCreatedNative(long, Surface)`. The surface reaches the host
/// from Kotlin's own `SurfaceHolder.Callback` (`nativeSurfaceCreated`),
/// which runs beside GameActivity's, so this stays inert.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onSurfaceCreatedNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _surface: jobject,
) {
}

/// `onSurfaceChangedNative(long, Surface, int, int, int)`. As above.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onSurfaceChangedNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _surface: jobject,
    _format: jni::sys::jint,
    _width: jni::sys::jint,
    _height: jni::sys::jint,
) {
}

/// `onSurfaceRedrawNeededNative(long, Surface)`. GPUI redraws on its own
/// frame clock.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onSurfaceRedrawNeededNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _surface: jobject,
) {
}

/// `onSurfaceDestroyedNative(long)`. The blocking hand-back runs in Kotlin's
/// callback (`nativeSurfaceDestroyed`).
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onSurfaceDestroyedNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
) {
}

/// `onTouchEventNative(long, MotionEvent, …) -> boolean`. Touch reaches the
/// host from Kotlin (`nativeMotion`), which intercepts before the base
/// class sees the event; if the base class ever called this itself,
/// returning `false` merely lets its default handling run.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onTouchEventNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _motion_event: jobject,
    _pointer_count: jni::sys::jint,
    _history_size: jni::sys::jint,
    _device_id: jni::sys::jint,
    _source: jni::sys::jint,
    _action: jni::sys::jint,
    _event_time: jlong,
    _down_time: jlong,
    _flags: jni::sys::jint,
    _meta_state: jni::sys::jint,
    _action_button: jni::sys::jint,
    _button_state: jni::sys::jint,
    _classification: jni::sys::jint,
    _edge_flags: jni::sys::jint,
    _precision_x: jni::sys::jfloat,
    _precision_y: jni::sys::jfloat,
) -> jboolean {
    false
}

/// `onKeyDownNative(long, KeyEvent) -> boolean`. Keys reach the host from
/// Kotlin (`nativeKey`), after the super call so the system's own handling
/// (Back, volume) still runs.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onKeyDownNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _key_event: jobject,
) -> jboolean {
    false
}

/// `onKeyUpNative(long, KeyEvent) -> boolean`. As above.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onKeyUpNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _key_event: jobject,
) -> jboolean {
    false
}

/// `onTextInputEventNative(long, State)`. Text input is the EditText proxy
/// Kotlin runs (`nativeIme`), not GameTextInput.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onTextInputEventNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _soft_keyboard_event: jobject,
) {
}

/// `setInputConnectionNative(long, InputConnection)`. See
/// `onTextInputEventNative`: the proxy's connection is the one the IME
/// talks to.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_setInputConnectionNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _input_connection: jobject,
) {
}

/// `onWindowInsetsChangedNative(long)`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onWindowInsetsChangedNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
) {
}

/// `onContentRectChangedNative(long, int, int, int, int)`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onContentRectChangedNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _x: jni::sys::jint,
    _y: jni::sys::jint,
    _w: jni::sys::jint,
    _h: jni::sys::jint,
) {
}

/// `onSoftwareKeyboardVisibilityChangedNative(long, boolean)`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onSoftwareKeyboardVisibilityChangedNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _visible: jboolean,
) {
}

/// `onEditorActionNative(long, int)`.
///
/// # Safety
/// Called by JNI.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_google_androidgamesdk_GameActivity_onEditorActionNative(
    _env: *mut jni::sys::JNIEnv,
    _thiz: jobject,
    _handle: jlong,
    _action: jni::sys::jint,
) {
}

/// The one symbol `android-activity`'s native-activity glue — compiled into
/// `gpui-pre-mobile`, though the host-driven path this crate drives never
/// runs it — requires of the application: Android's `dlopen` refuses a
/// library that leaves it unresolved, so `MainActivity`'s
/// `System.loadLibrary` died with an `UnsatisfiedLinkError` before this
/// existed. Nothing ever calls it — GameActivity is not a `NativeActivity`,
/// and the editor's real entry points are the JNI functions above and in
/// [`super::bridge`] — so it returns immediately.
#[unsafe(no_mangle)]
fn android_main(_app: android_activity::AndroidApp) {}

/// `ndk-context`'s JavaVM and Context, which cpal's AAudio/Oboe back end
/// (the game's sound) and anything else on the `ndk_context` contract look
/// up: GameActivity, unlike NativeActivity's glue, never sets them, and
/// the first sound at Play start then panicked. The Application's context,
/// held by a global reference for the process's life, so a recreated
/// Activity can't leave it dangling; once, as `ndk-context` requires.
fn init_ndk_context(
    env: &mut jni::Env<'_>,
    activity: &JObject<'_>,
) -> Result<(), jni::errors::Error> {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if ONCE.is_completed() {
        return Ok(());
    }
    let context = env
        .call_method(
            activity,
            jni::jni_str!("getApplicationContext"),
            jni::jni_sig!("()Landroid/content/Context;"),
            &[],
        )?
        .l()?;
    let context = env.new_global_ref(context)?.into_raw();
    let vm = env.get_java_vm()?.get_raw();
    ONCE.call_once(|| {
        // SAFETY: a live JavaVM and a global reference that is never
        // deleted, set once per process.
        unsafe { ndk_context::initialize_android_context(vm.cast(), context.cast()) };
    });
    Ok(())
}
