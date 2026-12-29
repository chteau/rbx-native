//! `rbxcloud upload-audio <ids.json> <file>... [--group <id>] [--sign-in]`:
//! uploads audio files, writing each new asset's id to `ids.json` as it
//! comes in. Files already in there are left alone, so a run cut short by the
//! network or the monthly quota picks up where it was.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use rbx_cloud::quick_login::{LoginStatus, QuickLogin, CONFIRM_PAGE};
use rbx_cloud::{audio, Client, CloudError, Owner};

const DESCRIPTION: &str = "Uploaded by rbx-native.";
/// Tries per file while Roblox says to slow down.
const ATTEMPTS: u32 = 6;
/// One file can be at fault; this many one after the other is the quota or
/// the sign-in, and the rest would only be refused as well.
const GIVE_UP: u32 = 3;

#[derive(Debug, PartialEq, Default)]
pub struct Options {
    pub ids: String,
    pub files: Vec<String>,
    pub group: Option<u64>,
    /// Sign in with a code for this run alone, whatever the editor stored,
    /// and out again at the end.
    pub sign_in: bool,
}

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    let mut plain = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--group" => options.group = Some(super::next_u64_arg(&mut args, "groupId")?),
            "--sign-in" => options.sign_in = true,
            other if other.starts_with("--") => return Err(format!("unknown option '{other}'")),
            _ => plain.push(arg),
        }
    }
    let mut plain = plain.into_iter();
    options.ids = plain.next().ok_or("missing <ids.json> argument")?;
    options.files = plain.collect();
    if options.files.is_empty() {
        return Err("missing <file> argument".into());
    }
    Ok(options)
}

/// Every file is looked at before the first one goes up. The list knows a
/// sound by its file name, so two files can't share one.
pub fn check(options: &Options) -> Result<(), String> {
    let mut names = BTreeMap::new();
    for file in &options.files {
        let path = Path::new(file);
        audio::check(path).map_err(|why| format!("{file}: {why}"))?;
        if let Some(other) = names.insert(path.file_stem(), file) {
            if other != file {
                return Err(format!(
                    "{other} and {file} have the same name, and the list can only hold one: rename one"
                ));
            }
        }
    }
    Ok(())
}

pub fn run(client: &Client, options: &Options) -> Result<(), String> {
    let account = client.whoami().map_err(|err| err.to_string())?;
    let owner = options.group.map_or(Owner::User(account.id), Owner::Group);
    let mut ids = load(&options.ids)?;
    // Better to find out now than with an id in hand and nowhere to put it.
    save(&options.ids, &ids)?;
    let total = options.files.len();
    let (mut refused, mut in_a_row) = (0, 0);
    for (n, file) in options.files.iter().enumerate() {
        let path = Path::new(file);
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        if ids.contains_key(&*name) {
            continue;
        }
        match upload(client, owner, &name, path) {
            Ok(id) => {
                println!("{}/{total} {file} {id}", n + 1);
                ids.insert(name.into_owned(), id);
                save(&options.ids, &ids)?;
                in_a_row = 0;
            }
            Err(err) => {
                eprintln!("{file}: {err}");
                refused += 1;
                in_a_row += 1;
                if in_a_row == GIVE_UP {
                    return Err(format!(
                        "{GIVE_UP} files refused in a row, so the rest stayed here"
                    ));
                }
            }
        }
    }
    if refused > 0 {
        return Err(format!("{refused} of {total} files did not go up"));
    }
    Ok(())
}

/// A throttled upload was never taken, so it can go again; anything else
/// may have been, and a second try would leave two of it.
fn upload(client: &Client, owner: Owner, name: &str, path: &Path) -> Result<u64, CloudError> {
    let mut attempt = 1;
    loop {
        match client.create_audio_asset(name, DESCRIPTION, owner, path) {
            Err(CloudError::RateLimited { retry_after }) if attempt < ATTEMPTS => {
                let wait = retry_after.unwrap_or(5 << attempt).min(120);
                eprintln!("Roblox says to slow down: waiting {wait}s");
                std::thread::sleep(Duration::from_secs(wait));
                attempt += 1;
            }
            answer => return answer,
        }
    }
}

fn load(path: &str) -> Result<BTreeMap<String, u64>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|err| format!("{path}: {err}")),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(err) => Err(format!("{path}: {err}")),
    }
}

/// Through a file of its own, so a run stopped mid-write keeps the old list.
fn save(path: &str, ids: &BTreeMap<String, u64>) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(ids).map_err(|err| err.to_string())?;
    let next = format!("{path}.new");
    std::fs::write(&next, text)
        .and_then(|()| std::fs::rename(&next, path))
        .map_err(|err| format!("failed to write '{path}': {err}"))
}

/// Shows a Quick Log In code and waits for the user to approve it on a device
/// that's signed in. The session stays in this process.
pub fn sign_in() -> Result<Client, String> {
    let mut login = QuickLogin::new();
    let code = login.create()?;
    println!(
        "Enter {} at {CONFIRM_PAGE}, or in the Roblox app: Settings > Quick Log In",
        code.code
    );
    loop {
        std::thread::sleep(Duration::from_secs(2));
        match login.status(&code)? {
            LoginStatus::Validated => break,
            LoginStatus::Cancelled => return Err("the code was turned down".into()),
            LoginStatus::Expired => return Err("the code ran out".into()),
            _ => {}
        }
    }
    let (session, _) = login.finish(&code)?;
    Ok(Client::with_session(session))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Result<Options, String> {
        parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn the_list_comes_first_and_options_go_anywhere() {
        let options = parsed("ids.json --group 7 a.ogg --sign-in b.flac").unwrap();
        assert_eq!(options.ids, "ids.json");
        assert_eq!(options.files, ["a.ogg", "b.flac"]);
        assert_eq!(options.group, Some(7));
        assert!(options.sign_in);
        assert!(parsed("ids.json").is_err());
        assert!(parsed("ids.json a.ogg --grup 7").is_err());
    }

    #[test]
    fn two_files_with_one_name_are_refused() {
        let dir = std::env::temp_dir().join(format!("rbx-same-name-{}", std::process::id()));
        let files = ["a/door.ogg", "b/door.ogg", "b/bell.ogg"].map(|name| {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"OggS").unwrap();
            path.to_str().unwrap().to_owned()
        });
        let of = |files: &[&String]| {
            check(&Options {
                files: files.iter().map(|&file| file.clone()).collect(),
                ..Options::default()
            })
        };
        let [a, b, bell] = &files;
        let (same, apart, twice) = (of(&[a, bell, b]), of(&[a, bell]), of(&[a, a]));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(same.unwrap_err().contains("same name"));
        assert_eq!(apart, Ok(()));
        assert_eq!(twice, Ok(()));
    }

    #[test]
    fn a_list_reads_back_and_a_missing_one_is_empty() {
        let path = std::env::temp_dir().join(format!("rbx-ids-{}.json", std::process::id()));
        let path = path.to_str().unwrap();
        assert!(load(path).unwrap().is_empty());
        let ids = BTreeMap::from([("door".to_owned(), 5)]);
        save(path, &ids).unwrap();
        assert_eq!(load(path).unwrap(), ids);
        std::fs::remove_file(path).unwrap();
    }
}
