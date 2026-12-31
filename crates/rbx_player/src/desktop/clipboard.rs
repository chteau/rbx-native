//! The system's clipboard, for invites: written when the player copies one,
//! read when they ask to join with one and at no other time.

/// Whether there is one here to use.
pub(super) const HERE: bool = !cfg!(target_os = "ios");

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
#[derive(Default)]
pub(super) struct Clipboard {
    /// Kept once made: on Linux what was copied is only there as long as
    /// this is.
    open: Option<arboard::Clipboard>,
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
impl Clipboard {
    fn open(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.open.is_none() {
            self.open = arboard::Clipboard::new().ok();
        }
        self.open.as_mut()
    }

    pub fn write(&mut self, text: String) {
        if let Some(clipboard) = self.open() {
            if let Err(why) = clipboard.set_text(text) {
                eprintln!("the invite couldn't be copied: {why}");
            }
        }
    }

    pub fn read(&mut self) -> Option<String> {
        self.open()?.get_text().ok()
    }
}

#[cfg(target_os = "android")]
#[derive(Default)]
pub(super) struct Clipboard;

#[cfg(target_os = "android")]
impl Clipboard {
    pub fn write(&mut self, text: String) {
        crate::android::copy(&text);
    }

    pub fn read(&mut self) -> Option<String> {
        crate::android::paste()
    }
}

#[cfg(target_os = "ios")]
#[derive(Default)]
pub(super) struct Clipboard;

#[cfg(target_os = "ios")]
impl Clipboard {
    pub fn write(&mut self, _: String) {}

    pub fn read(&mut self) -> Option<String> {
        None
    }
}
