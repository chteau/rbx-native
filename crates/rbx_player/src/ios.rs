//! The way to the app's own Swift (`ios/` beside `src/`), a small static
//! library with a C face. Only the players built to sell things have it: see
//! the `ios-store` and `ios-ads` features.

use crate::native::Native;

#[cfg(not(feature = "ios-store"))]
pub(crate) fn native() -> Option<Native> {
    None
}

#[cfg(feature = "ios-store")]
pub(crate) fn native() -> Option<Native> {
    // SAFETY: takes nothing, and may be called on any thread. It starts
    // listening to the App Store, which has to happen as the app starts.
    unsafe { rbx_native_start() };
    Some(Native {
        side: crate::shop::products::Side::Apple,
        ask,
        next,
        shop: true,
        ads: cfg!(feature = "ios-ads"),
    })
}

#[cfg(feature = "ios-store")]
extern "C" {
    fn rbx_native_start();
    /// Takes a copy of `text`.
    fn rbx_native_ask(text: *const std::ffi::c_char);
    /// A text for `rbx_native_free`, or null.
    fn rbx_native_next() -> *mut std::ffi::c_char;
    fn rbx_native_free(text: *mut std::ffi::c_char);
}

#[cfg(feature = "ios-store")]
fn ask(text: &str) {
    if let Ok(text) = std::ffi::CString::new(text) {
        // SAFETY: `text` ends in a zero and is there until the call is over.
        unsafe { rbx_native_ask(text.as_ptr()) };
    }
}

#[cfg(feature = "ios-store")]
fn next() -> Option<String> {
    // SAFETY: what comes back is null or a text ending in a zero, ours until
    // it is given back, which happens once.
    unsafe {
        let text = rbx_native_next();
        if text.is_null() {
            return None;
        }
        let copy = std::ffi::CStr::from_ptr(text)
            .to_string_lossy()
            .into_owned();
        rbx_native_free(text);
        Some(copy)
    }
}
