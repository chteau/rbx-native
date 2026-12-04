//! Deleting a Keychain entry another build of RbxNative wrote.
//!
//! GPUI's `delete_credentials` asks `SecItemDelete` to remove the entry.
//! An entry in the file-based login keychain carries the code signature
//! of the app that created it in its access list, and RbxNative's builds
//! are signed with a self-made certificate, so every build has its own
//! signature. A later build can still read the entry (macOS asks once),
//! but `SecItemDelete` turns it down with `errSecInvalidOwnerEdit`
//! (-25244), and Remove key never worked after an update.
//!
//! The older `SecKeychainItemDelete`, given the item found by its server
//! name without asking for its password, removes it with no prompt: the
//! access list guards the secret, not the entry's existence. It's
//! deprecated, but it's the call that still handles these entries.

use std::ffi::c_void;
use std::ptr;

/// `errSecItemNotFound`.
const NOT_FOUND: i32 = -25300;
/// `errSecInvalidOwnerEdit`.
const INVALID_OWNER_EDIT: i32 = -25244;

/// `true` for the error GPUI's delete gives when the entry belongs to
/// another build: its message ends in the `OSStatus` it got.
pub(super) fn is_owned_elsewhere(err: &anyhow::Error) -> bool {
    err.to_string()
        .rsplit(' ')
        .next()
        .and_then(|code| code.parse::<i32>().ok())
        == Some(INVALID_OWNER_EDIT)
}

#[link(name = "Security", kind = "framework")]
extern "C" {
    #[allow(clippy::too_many_arguments)]
    fn SecKeychainFindInternetPassword(
        keychain_or_array: *const c_void,
        server_name_length: u32,
        server_name: *const u8,
        security_domain_length: u32,
        security_domain: *const u8,
        account_name_length: u32,
        account_name: *const u8,
        path_length: u32,
        path: *const u8,
        port: u16,
        protocol: u32,
        authentication_type: u32,
        password_length: *mut u32,
        password_data: *mut *mut c_void,
        item: *mut *const c_void,
    ) -> i32;
    fn SecKeychainItemDelete(item: *const c_void) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
}

/// Removes every internet-password entry for `server` from the user's
/// keychains. `Ok(false)` when there was none.
pub(super) fn delete(server: &str) -> anyhow::Result<bool> {
    let mut deleted = false;
    // One entry per call; a few duplicates at most, never a loop forever.
    for _ in 0..8 {
        let mut item: *const c_void = ptr::null();
        // SAFETY: the server name is a live byte slice with its length;
        // every other filter is null/zero ("any"), and passing null for the
        // password pointers means the secret is never read.
        let status = unsafe {
            SecKeychainFindInternetPassword(
                ptr::null(),
                server.len() as u32,
                server.as_ptr(),
                0,
                ptr::null(),
                0,
                ptr::null(),
                0,
                ptr::null(),
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut item,
            )
        };
        if status == NOT_FOUND {
            return Ok(deleted);
        }
        anyhow::ensure!(
            status == 0,
            t!("misc2-keychain-find-failed", status = status)
        );
        // SAFETY: `item` is the +1 reference the search returned.
        let status = unsafe {
            let status = SecKeychainItemDelete(item);
            CFRelease(item);
            status
        };
        anyhow::ensure!(
            status == 0,
            t!("misc2-keychain-delete-failed", status = status)
        );
        deleted = true;
    }
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_owner_error_falls_back() {
        assert!(is_owned_elsewhere(&anyhow::anyhow!(
            "delete password failed: -25244"
        )));
        assert!(!is_owned_elsewhere(&anyhow::anyhow!(
            "delete password failed: -25300"
        )));
        assert!(!is_owned_elsewhere(&anyhow::anyhow!("no keychain")));
    }
}
