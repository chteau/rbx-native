# rbx_android — the Android host

The editor as an Android app: the same `rbx_studio` library the desktop
`rbxstudio` binary runs, on a GPUI platform, inside a
[GameActivity](https://developer.android.com/games/sdk/game-activity)
surface — built and packaged by [xbuild](https://github.com/rust-mobile/xbuild).

TouseefX started it on his fork; the GPUI side builds on the vendored
`gpui-pre-mobile` in `vendor/gpui-mobile` (see `vendor/README.md`).

## Building it

You need the Android SDK and NDK (r27 or later), JDK 17 or 21 for Gradle,
Gradle 8.x, the Rust targets and xbuild at the revision CI pins:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo install --locked --git https://github.com/rust-mobile/xbuild \
  --rev e67b501cbe0e9ca5436c223aa7ec0fe5e27544d1 xbuild
```

xbuild compiles against `$XDG_CACHE_HOME/x/Android.ndk`: point that at the
NDK's sysroot (`toolchains/llvm/prebuilt/linux-x86_64/sysroot`) and put the
NDK's `bin` first on `PATH`. Its Gradle template asks for AGP 7.3 and
Kotlin 1.7, which can't build against SDK 34; `.github/workflows/android.yml`
writes the Gradle init script and `gradle.properties` that move them to
AGP 8.7.3 and Kotlin 2.1.21, so copy those two files into your
`GRADLE_USER_HOME`. Then, from this directory:

```sh
x build --release --platform android --arch arm64 --format apk   # a phone
x build --release --platform android --arch x64 --format apk     # the emulator
```

The APK lands in `$CARGO_TARGET_DIR/x/release/android/` (the workspace's
`target/` without one); `gradle/app/build/outputs/apk/debug/app-debug.apk`
next to it is the same build signed with Gradle's debug key, ready for
`adb install`.

CI builds the arm64 APK when this crate, the mobile GPUI vendors or the
workflow change, and on demand (`workflow_dispatch`), and uploads it signed
with a throwaway key.

## What is where

| Path | What |
|---|---|
| `src/lib.rs` | The module map and the architecture doc comment. |
| `src/game_activity.rs` | The JNI surface of the AAR's `GameActivity` base class itself — `initializeNativeCode` starts the host, the rest are the no-ops the class needs to link — plus the inert `android_main` the native-activity glue `gpui-pre-mobile` links in requires (Android's `dlopen` refuses the library without it, `UnsatisfiedLinkError` and all). |
| `src/bridge.rs` | The JNI surface of `MainActivity` — surfaces, touch, keys, IME, resumed/paused, forwarded to `gpui_mobile::android::host`. |
| `src/boot.rs` | What `initializeNativeCode` starts: the render thread, the asset source, and `XDG_CONFIG_HOME` so the editor's settings persist, and the key's file store. |
| `src/pinch.rs` | Two-finger pinch recognition over the `MotionEvent` stream (see Touch below). |
| `icon.png` | The launcher icon, the desktop app's SVG at 512 px. |
| `kotlin/MainActivity.kt` | The Activity: GameActivity subclass, surface callback, input parsing, and the invisible-`EditText` IME proxy. |
| `kotlin/GpuiPathPicker.kt` | The system file picker (open a place or file): imports the picked documents into the app's cache for GPUI's path prompts. |
| `manifest.yaml` | xbuild's project manifest: the package id, SDK levels, permissions, the AAR dependencies, `gradle: true`. |

xbuild copies every file in `kotlin/` into the Gradle project it generates
under `target/x/release/android/gradle/` (the *workspace root's* `target/`),
resolves the Maven dependencies from `manifest.yaml`, packs
`librbx_android.so` (the cargo package name is the library name — and the
`android.app.lib_name` metadata it writes, which is why the crate is called
`rbx_android`) and runs `gradle assemble`.

## How it fits together

```
GameActivity (androidx.games AAR)          ┌─ the app's Activity ─────────┐
  └─ MainActivity (Kotlin, ours)            │ loads librbx_android.so,     │
       ├─ surface → nativeSurfaceCreated    │ owns the InputEnabled-       │
       ├─ touch    → nativeMotion           │ SurfaceView                  │
       ├─ keys    → nativeKey               └──────────────────────────────┘
       ├─ IME     → nativeIme (InputProxy: an invisible EditText with a
       │             real InputConnection — composing text, commits,
       │             surrounding-text deletion)
       └─ resume/pause → nativeResumed/nativePaused
                    │  (src/bridge.rs)
                    ▼
       gpui_mobile::android::host   (gpui-pre-mobile's host-driven entry
                    │                point: a process-lived render thread)
                    ▼
       rbx_studio::boot_mobile  →  the Home screen in GPUI's window,
                                    opened over the surface the host holds
```

- **Why GameActivity**: it is an `AppCompatActivity` hosting a
  `SurfaceView` with a real `InputConnection` wired for text input, which
  is what a software keyboard needs. Its native glue expects the
  `android-activity` crate's `game-activity` backend though, and
  `gpui-pre-mobile`'s host-driven path is none of that — so
  `src/game_activity.rs` implements the ~two dozen native methods
  `GameActivity` declares (it fails to link without them), with
  `initializeNativeCode` doing the real work and the rest inert.
- **Why the host-driven path** (`host`, not the `android_main` one in
  `jni`): it keeps the render thread — and therefore the GPUI
  application and the editor's state — alive across Activity
  recreation (rotation, dark-mode flips, the recents carousel), where a
  fresh native thread per Activity would lose them.
- **The window** is not opened by the editor: the host opens GPUI's
  window over the surface it was handed, then runs the launch closure
  (`rbx_studio::boot_mobile`) with it already alive.

## The version pairing

The whole tree shares one GPUI snapshot: gpui-pre 0.3.4, the one
`vendor/gpui-pre` carries with this project's patches. `vendor/gpui-mobile`
is upstream's f706039 (built for 0.3.5) moved back onto it, and
`vendor/gpui-pre-platform` gives GPUI Kit the Android arm it needs to
compile. A GPUI Kit upgrade moves all three together.

## Installing and running

```sh
adb install -r app-debug.apk
adb shell am start -n io.github.chteau.rbxnative/.MainActivity
```

Logs from the render thread and the platform go to logcat under the tag
`rbxstudio`; the editor's own output goes to its session log in the app's
storage (`files/.config/rbx-native/logs/`, readable with `adb shell run-as
io.github.chteau.rbxnative`):

```sh
adb logcat -s rbxstudio AndroidRuntime DEBUG
```

The APK from CI is signed with a key made for that run: it installs, but it
is not for store distribution.

## Touch

A tap is a click and a one-finger drag scrolls (GPUI's own recognizer).
The editor wears its touch layout on Android (`rbx_studio::mobile::layout`;
`RBXN_MOBILE_UI=phone|wide|1` forces it on the desktop for testing): bottom
tabs on a phone held upright, a rail and side panes on a tablet or in
landscape. GPUI 0.3.4 only knows one finger, so `src/gestures.rs` reads
the rest from the raw motion events: two fingers pan and pinch (reaching
GPUI as its `PinchEvent` through `gpui_mobile::android::host::pinch` and
the editor as `rbx_studio::mobile::touch::Gesture::Pan`), two and three
finger taps undo and redo, and a three-finger long press toggles the
frame-time overlay.
