//! Pages the player asked for, in their own browser: a login never happens
//! in the game.

use rbx_sim::own::safe_link;

pub(super) fn show(url: &str) {
    let Some(url) = safe_link(url) else {
        return;
    };
    if let Err(why) = open(url) {
        eprintln!("the browser couldn't be opened: {why}");
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn open(url: &str) -> Result<(), String> {
    open::that_detached(url).map_err(|why| why.to_string())
}

#[cfg(target_os = "android")]
fn open(url: &str) -> Result<(), String> {
    crate::android::browse(url).ok_or_else(|| "no app on this phone shows pages".to_owned())
}

/// `UIApplication`'s own way. Never run on a phone yet.
#[cfg(target_os = "ios")]
fn open(url: &str) -> Result<(), String> {
    use std::ffi::{c_void, CString};

    use objc2::encode::{Encode, Encoding};
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    /// Nothing to call once it is open.
    #[repr(transparent)]
    struct NoBlock(*const c_void);
    // SAFETY: a block is a pointer, and this one is null, which the method
    // takes for none.
    unsafe impl Encode for NoBlock {
        const ENCODING: Encoding = Encoding::Block;
    }

    let url = CString::new(url).map_err(|why| why.to_string())?;
    // SAFETY: the classes and methods are UIKit's and Foundation's, with the
    // types their headers say, on the main thread, where winit calls this.
    unsafe {
        let text: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: url.as_ptr()];
        let url: *mut AnyObject = msg_send![class!(NSURL), URLWithString: text];
        if url.is_null() {
            return Err("that isn't an address".to_owned());
        }
        let app: *mut AnyObject = msg_send![class!(UIApplication), sharedApplication];
        let options: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
        let none = NoBlock(std::ptr::null());
        let _: () = msg_send![app, openURL: url, options: options, completionHandler: none];
    }
    Ok(())
}
