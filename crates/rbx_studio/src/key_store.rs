//! The Roblox sign-in at rest: the OS credential store, the macOS
//! Keychain, Windows' Credential Manager, or the Secret Service (GNOME
//! Keyring, KWallet) on Linux, through GPUI's own credentials API, never a
//! plaintext file.
//!
//! What that buys, honestly: the session is encrypted on disk under the
//! user's login, so a copied disk, a backup, a synced dotfile folder or
//! another user account cannot read it. What it does not: a program already
//! running as this same user in an unlocked session can generally ask the
//! store for it (the Secret Service has no per-app access control; the
//! Keychain prompts). Signing out, or "Log out of all sessions" on
//! roblox.com, ends it everywhere.
//!
//! The session found here is handed to `rbx_cloud::session::install`, so
//! every `Client::signed_in` afterwards, the viewer's asset fetches
//! included, signs with it. Nothing else in the process reads the store.
//!
//! An Open Cloud key an older build stored is still loaded for the few
//! routes no sign-in reaches yet (`rbx_cloud::Client`'s key-only list), but
//! nothing asks for one any more; [`forget_old_key`] removes it.

pub(crate) mod accounts;
#[cfg(target_os = "macos")]
mod legacy_keychain;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::{AsyncApp, BackgroundExecutor, FutureExt as _};
use rbx_cloud::heartbeats::SessionCookie;
use rbx_cloud::keyring::{self, Backend};
use rbx_cloud::ApiKey;

// Every credential-store access in the editor goes through these three, so
// `RBX_NATIVE_KEYRING` (see `rbx_cloud::keyring`) can swap the OS store for
// nothing or a scratch file. Test builds never reach the OS store at all.

fn backend() -> Backend {
    match rbx_cloud::keyring::backend() {
        Backend::System if cfg!(test) => Backend::Disabled,
        backend => backend,
    }
}

pub(crate) async fn read_credentials(
    url: &str,
    cx: &mut AsyncApp,
) -> anyhow::Result<Option<(String, Vec<u8>)>> {
    match backend() {
        Backend::Disabled => Ok(None),
        Backend::File(path) => Ok(keyring::file_read(&path, url)?),
        Backend::System => cx.update(|cx| cx.read_credentials(url)).await,
    }
}

pub(crate) async fn write_credentials(
    url: &str,
    account: &str,
    secret: Vec<u8>,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    match backend() {
        Backend::Disabled => Ok(()),
        Backend::File(path) => Ok(keyring::file_write(&path, url, account, &secret)?),
        Backend::System => {
            cx.update(|cx| cx.write_credentials(url, account, &secret))
                .await
        }
    }
}

pub(crate) async fn delete_credentials(url: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
    match backend() {
        Backend::Disabled => Ok(()),
        Backend::File(path) => Ok(keyring::file_delete(&path, url)?),
        Backend::System => {
            let result = cx.update(|cx| cx.delete_credentials(url)).await;
            // An entry an earlier build wrote can't go through GPUI's
            // `SecItemDelete` (see `legacy_keychain`).
            #[cfg(target_os = "macos")]
            if let Err(err) = &result {
                if legacy_keychain::is_owned_elsewhere(err) && legacy_keychain::delete(url)? {
                    return Ok(());
                }
            }
            result
        }
    }
}

/// How long startup waits on the credential store. A Secret Service that
/// never answers (a locked collection whose prompt cannot show, a bus with
/// no keyring behind it) would otherwise keep the splash up forever.
const RESTORE_TIMEOUT: Duration = Duration::from_secs(5);

/// Milliseconds [`restore_at_startup`] holds its read back, standing in for
/// a Keychain prompt nobody has answered yet, to test the late answer.
const DELAY_VARIABLE: &str = "RBX_NATIVE_KEYRING_DELAY_MS";

/// Set when [`restore_at_startup`] gave up on the store, so Home can say
/// why nobody is signed in instead of claiming nobody is.
static STALLED: AtomicBool = AtomicBool::new(false);

/// [`restore`] with [`RESTORE_TIMEOUT`]: `None` when the store did not
/// answer in time, and the launch goes on signed out. The read itself
/// keeps going: a macOS Keychain prompt the user answers later (every new
/// build of an app without an Apple team asks once) still signs in, and
/// Home picks it up then, no restart needed.
pub(crate) async fn restore_at_startup(cx: &mut AsyncApp) -> Option<bool> {
    let executor = cx.background_executor().clone();
    let (tx, rx) = futures::channel::oneshot::channel();
    cx.spawn(async move |cx| {
        if let Some(ms) = std::env::var(DELAY_VARIABLE)
            .ok()
            .and_then(|ms| ms.parse().ok())
        {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
        }
        let signed_in = restore(cx).await;
        if let Err(signed_in) = tx.send(signed_in) {
            // Startup stopped waiting: this is the late answer.
            STALLED.store(false, Ordering::Relaxed);
            eprintln!(
                "rbxstudio: the OS credential store answered after all; signed in: {signed_in}"
            );
            cx.update(|cx| {
                crate::launcher::reload_home(cx);
                crate::shell::key_arrived(cx);
            });
        }
    })
    .detach();
    let restored = within(rx, RESTORE_TIMEOUT, &executor)
        .await
        .and_then(Result::ok);
    if restored.is_none() {
        eprintln!(
            "rbxstudio: the OS credential store did not answer within {}s; starting signed out",
            RESTORE_TIMEOUT.as_secs()
        );
        STALLED.store(true, Ordering::Relaxed);
    }
    restored
}

async fn within<T>(
    future: impl std::future::Future<Output = T>,
    timeout: Duration,
    executor: &BackgroundExecutor,
) -> Option<T> {
    future.with_timeout(timeout, executor).await.ok()
}

/// Whether startup gave up waiting on the credential store.
pub(crate) fn stalled() -> bool {
    STALLED.load(Ordering::Relaxed)
}

/// Loads the stored session (and an older build's key, see the module
/// doc) into `rbx_cloud` at startup. Returns whether someone is signed in.
async fn restore(cx: &mut AsyncApp) -> bool {
    let session = match read_session(cx).await {
        Ok(session) => session,
        Err(err) => {
            eprintln!("rbxstudio: the OS credential store could not be read: {err}");
            None
        }
    };
    let signed_in = session.is_some();
    rbx_cloud::session::install(session);
    let old_key = read_old_key(cx).await.ok().flatten();
    ApiKey::install(old_key.or_else(ApiKey::from_plaintext_file));
    signed_in
}

/// The session's own entry, kept beside the old key's.
const SESSION_URL: &str = keyring::SESSION_URL;
const SESSION_ACCOUNT: &str = "roblosecurity";

fn index_path() -> Option<std::path::PathBuf> {
    crate::settings::default_config_dir().map(|dir| dir.join("roblox_accounts.json"))
}

fn save_index(index: &accounts::Accounts) {
    let Some(path) = index_path() else {
        return;
    };
    if let Err(err) = index.save(&path) {
        eprintln!("rbxstudio: the accounts index could not be saved: {err}");
    }
}

/// The accounts signed in on this computer; empty when none or the config
/// directory is unknown.
pub(crate) fn accounts() -> accounts::Accounts {
    index_path()
        .map(|path| accounts::Accounts::load(&path))
        .unwrap_or_default()
}

/// The signed-in account's name, as the last sign-in read it: what Home
/// shows before Roblox answers.
pub(crate) fn active_owner() -> Option<String> {
    accounts().active_account().map(accounts::Account::label)
}

pub(crate) async fn read_session(cx: &mut AsyncApp) -> anyhow::Result<Option<SessionCookie>> {
    read_session_at(SESSION_URL, cx).await
}

async fn read_session_at(url: &str, cx: &mut AsyncApp) -> anyhow::Result<Option<SessionCookie>> {
    let stored = read_credentials(url, cx).await?;
    Ok(stored
        .and_then(|(_, secret)| String::from_utf8(secret).ok())
        .filter(|secret| !secret.trim().is_empty())
        .map(|secret| SessionCookie::new(&secret)))
}

/// Signs in as `cookie`: asks Roblox whose it is, stores it (the main entry
/// and the account's own), and makes it the session every later request
/// signs with. A session the store can't keep still signs this run in;
/// the error says it won't survive a restart.
pub(crate) async fn sign_in(
    cookie: SessionCookie,
    cx: &mut AsyncApp,
) -> anyhow::Result<rbx_cloud::Account> {
    let probe = cookie.clone();
    let who = cx
        .background_executor()
        .spawn(async move { rbx_cloud::Client::with_session(probe).whoami() })
        .await?;
    rbx_cloud::session::install(Some(cookie.clone()));
    let mut index = accounts();
    let id = index.add_active(&who);
    let secret = cookie.expose_secret().as_bytes().to_vec();
    let stored = write_credentials(SESSION_URL, SESSION_ACCOUNT, secret.clone(), cx).await;
    if stored.is_ok() {
        write_credentials(&accounts::slot_url(id), SESSION_ACCOUNT, secret, cx).await?;
        save_index(&index);
    }
    cx.update(crate::shell::key_arrived);
    stored.map(|()| who)
}

/// Signs out everywhere: the process, the main entry and the active
/// account's own, which leaves the switcher too. Other accounts stay.
pub(crate) async fn sign_out(cx: &mut AsyncApp) -> anyhow::Result<()> {
    rbx_cloud::session::install(None);
    let mut index = accounts();
    if let Some(id) = index.active {
        delete_credentials(&accounts::slot_url(id), cx).await?;
        index.remove(id);
        save_index(&index);
    }
    delete_if_there(SESSION_URL, cx).await
}

/// A stored account's own session, without making it the signed-in one:
/// a second client of a sandbox Play joins as it.
pub(crate) async fn account_session(
    id: u32,
    cx: &mut AsyncApp,
) -> anyhow::Result<Option<SessionCookie>> {
    read_session_at(&accounts::slot_url(id), cx).await
}

/// Makes a stored account the signed-in one.
pub(crate) async fn switch(id: u32, cx: &mut AsyncApp) -> anyhow::Result<rbx_cloud::Account> {
    let cookie = read_session_at(&accounts::slot_url(id), cx)
        .await?
        .ok_or_else(|| anyhow::anyhow!(t!("misc2-key-account-missing")))?;
    sign_in(cookie, cx).await
}

/// Forgets a stored account that isn't the signed-in one.
pub(crate) async fn remove(id: u32, cx: &mut AsyncApp) -> anyhow::Result<()> {
    let mut index = accounts();
    if index.active == Some(id) {
        return sign_out(cx).await;
    }
    delete_credentials(&accounts::slot_url(id), cx).await?;
    index.remove(id);
    save_index(&index);
    Ok(())
}

/// Deletes `url`'s entry. macOS and Windows answer deleting an entry that
/// isn't there with an error, which is no error here.
async fn delete_if_there(url: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
    match delete_credentials(url, cx).await {
        Err(err) if !matches!(read_credentials(url, cx).await, Ok(None)) => Err(err),
        _ => Ok(()),
    }
}

/// The Open Cloud key an older build stored.
async fn read_old_key(cx: &mut AsyncApp) -> anyhow::Result<Option<ApiKey>> {
    let stored = read_credentials(keyring::API_KEY_URL, cx).await?;
    Ok(stored
        .and_then(|(_, secret)| String::from_utf8(secret).ok())
        .map(|secret| secret.trim().to_string())
        .filter(|secret| !secret.is_empty())
        .map(ApiKey::new))
}

/// Whether an older build's key is still stored (the keyring or the old
/// plaintext file), for the one-line note after signing in.
pub(crate) async fn has_old_key(cx: &mut AsyncApp) -> bool {
    matches!(read_old_key(cx).await, Ok(Some(_)))
        || ApiKey::plaintext_file_path().is_some_and(|path| path.exists())
}

/// The old key's per-account copies (`accounts.json` named them).
const OLD_SLOTS: &str = "https://apis.roblox.com/rbx-native/accounts/";

/// Removes every trace of an older build's key: the main entry, each
/// account's copy, their index and the plaintext file. `RBX_API_KEY` is the
/// environment's, so it stays.
pub(crate) async fn forget_old_key(cx: &mut AsyncApp) -> anyhow::Result<()> {
    delete_if_there(keyring::API_KEY_URL, cx).await?;
    let old_index = crate::settings::default_config_dir().map(|dir| dir.join("accounts.json"));
    if let Some(path) = old_index.filter(|path| path.exists()) {
        for id in old_slot_ids(&std::fs::read_to_string(&path).unwrap_or_default()) {
            delete_if_there(&format!("{OLD_SLOTS}{id}"), cx).await?;
        }
        std::fs::remove_file(path)?;
    }
    if let Some(path) = ApiKey::plaintext_file_path().filter(|path| path.exists()) {
        std::fs::remove_file(path)?;
    }
    ApiKey::install(None);
    Ok(())
}

/// The account ids an old `accounts.json` lists.
fn old_slot_ids(text: &str) -> Vec<u64> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|index| {
            let list = index.get("accounts")?.as_array()?.clone();
            Some(list.iter().filter_map(|a| a.get("id")?.as_u64()).collect())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    async fn a_store_that_never_answers_is_given_up_on(cx: &mut gpui_kit::TestAppContext) {
        let executor = cx.executor();
        let hung = executor.spawn({
            let executor = executor.clone();
            async move { within(std::future::pending::<bool>(), RESTORE_TIMEOUT, &executor).await }
        });
        executor.run_until_parked();
        executor.advance_clock(RESTORE_TIMEOUT);
        assert_eq!(hung.await, None);
        assert_eq!(
            within(async { true }, RESTORE_TIMEOUT, &executor).await,
            Some(true)
        );
    }

    // The env lock has to span the awaits: the variable is process-wide.
    // Nothing else runs on this test's executor, so holding it can't stall.
    #[allow(clippy::await_holding_lock)]
    #[gpui_kit::test]
    async fn the_file_backend_keeps_credentials_in_its_own_file(cx: &mut gpui_kit::TestAppContext) {
        let _guard = crate::settings::ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let path =
            std::env::temp_dir().join(format!("rbx_studio_keys_{}.json", std::process::id()));
        // SAFETY: serialized by ENV_LOCK with every other env-mutating test.
        unsafe { std::env::set_var("RBX_NATIVE_KEYRING", format!("file:{}", path.display())) };
        let mut async_cx = cx.to_async();
        write_credentials(SESSION_URL, SESSION_ACCOUNT, b"s".to_vec(), &mut async_cx)
            .await
            .unwrap();
        let stored = read_credentials(SESSION_URL, &mut async_cx).await.unwrap();
        assert_eq!(stored, Some((SESSION_ACCOUNT.to_string(), b"s".to_vec())));
        delete_credentials(SESSION_URL, &mut async_cx)
            .await
            .unwrap();
        assert_eq!(
            read_credentials(SESSION_URL, &mut async_cx).await.unwrap(),
            None
        );
        unsafe { std::env::remove_var("RBX_NATIVE_KEYRING") };
        assert_eq!(backend(), Backend::Disabled);
        std::fs::remove_file(path).unwrap();
    }

    // The env lock spans the awaits, as above.
    #[allow(clippy::await_holding_lock)]
    #[gpui_kit::test]
    async fn an_old_key_and_its_account_copies_are_forgotten_and_the_session_stays(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let _guard = crate::settings::ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("rbx_studio_old_key_{}", std::process::id()));
        let store = dir.join("keys.json");
        // SAFETY: serialized by ENV_LOCK with every other env-mutating test.
        unsafe {
            std::env::set_var("RBX_NATIVE_KEYRING", format!("file:{}", store.display()));
            std::env::set_var("XDG_CONFIG_HOME", &dir);
        }
        let config = crate::settings::default_config_dir().unwrap();
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("accounts.json"),
            r#"{"accounts":[{"id":3}],"active":3}"#,
        )
        .unwrap();
        let mut async_cx = cx.to_async();
        for (url, secret) in [
            (keyring::API_KEY_URL.to_string(), "old-key"),
            (format!("{OLD_SLOTS}3"), "old-key"),
            (SESSION_URL.to_string(), "session"),
        ] {
            write_credentials(&url, "a", secret.as_bytes().to_vec(), &mut async_cx)
                .await
                .unwrap();
        }
        assert!(has_old_key(&mut async_cx).await);
        forget_old_key(&mut async_cx).await.unwrap();
        assert!(!has_old_key(&mut async_cx).await);
        let left = keyring::file_read(&store, &format!("{OLD_SLOTS}3")).unwrap();
        assert_eq!(left, None);
        assert!(!config.join("accounts.json").exists());
        assert!(read_session(&mut async_cx).await.unwrap().is_some());
        unsafe {
            std::env::remove_var("RBX_NATIVE_KEYRING");
            std::env::remove_var("XDG_CONFIG_HOME");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
