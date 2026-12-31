//! A place as an app of its own (`rbx_player::export`), with the assets that
//! may go along found by asking Roblox who made each: those of whom the game
//! belongs to are downloaded and packed, everybody else's stay out (see
//! `rbx_cloud::ExportRights`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rbx_cloud::{Client, CloudError, Made, Owner};
use rbx_player::command::{self, Host};
use rbx_player::export;
use rbx_player::policy::{is_roblox, Claims};

pub(crate) mod job;
pub(crate) mod kept;
pub(crate) mod players;
pub(crate) mod stores;

/// Assets downloaded at once.
const AT_ONCE: usize = 8;

/// What the search asks of Roblox, apart from it so a test can answer.
pub(crate) trait Library: Sync {
    fn made(&self, ids: &[u64]) -> Result<BTreeMap<u64, Made>, String>;
    /// Whether what `by` made may be in the app.
    fn covers(&self, by: Owner) -> Result<bool, String>;
    fn name(&self, by: Owner) -> String;
    fn file(&self, id: u64) -> Result<Vec<u8>, String>;
}

/// What the search is doing, for a progress bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Asking who made this many assets.
    Asking(usize),
    /// Downloaded this many of that many.
    Loading(usize, usize),
}

/// An asset that may go along but couldn't be downloaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Failed {
    pub(crate) id: u64,
    pub(crate) why: String,
}

/// Puts every asset `place` needs that may go along in `claims`, and says
/// whose the others are. An asset can lead to more of them (a model, a font),
/// so it looks again until nothing new turns up.
pub(crate) fn gather(
    place: &[u8],
    library: &dyn Library,
    claims: &mut Claims,
    said: &mut dyn FnMut(Step),
) -> Result<Vec<Failed>, String> {
    claims.try_again();
    let mut asked: BTreeSet<u64> = claims.ids().collect();
    let mut failed = Vec::new();
    let mut names: HashMap<Owner, String> = HashMap::new();
    loop {
        let report = export::check(place, claims).map_err(|err| err.to_string())?;
        let new: Vec<u64> = report
            .unconfirmed()
            .filter(|id| asked.insert(*id) && !is_roblox(&rbx_assets::AssetRef::Id(*id)))
            .collect();
        if new.is_empty() {
            return Ok(failed);
        }
        said(Step::Asking(new.len()));
        let mut wanted = Vec::new();
        let made = library.made(&new)?;
        for id in new.iter().filter(|id| !made.contains_key(id)) {
            claims.not_answered(*id);
        }
        for (id, made) in made {
            if library.covers(made.by)? {
                wanted.push(id);
            } else {
                let name = names
                    .entry(made.by)
                    .or_insert_with(|| library.name(made.by));
                claims.made_by(id, name);
            }
        }
        let total = wanted.len();
        let mut done = 0;
        for batch in wanted.chunks(AT_ONCE) {
            said(Step::Loading(done, total));
            let files: Vec<(u64, Result<Vec<u8>, String>)> = std::thread::scope(|scope| {
                let loads: Vec<_> = batch
                    .iter()
                    .map(|&id| (id, scope.spawn(move || library.file(id))))
                    .collect();
                loads
                    .into_iter()
                    .map(|(id, load)| {
                        let file = load.join();
                        (id, file.unwrap_or_else(|_| Err("it stopped".to_owned())))
                    })
                    .collect()
            });
            done += files.len();
            for (id, file) in files {
                match file {
                    Ok(bytes) => claims.confirm(id, bytes),
                    Err(why) => {
                        claims.not_loaded(id, &why);
                        failed.push(Failed { id, why });
                    }
                }
            }
        }
        said(Step::Loading(total, total));
    }
}

/// [`Library`] as the signed-in user sees it.
pub(crate) struct Signed {
    client: Client,
    rights: rbx_cloud::ExportRights,
}

impl Signed {
    /// For the place of experience `universe`, 0 for one never published.
    /// Fails for a game that isn't the user's to export.
    pub(crate) fn new(client: Client, universe: u64) -> Result<Signed, CloudError> {
        let rights = client.export_rights(universe)?;
        Ok(Signed { client, rights })
    }
}

impl Library for Signed {
    fn made(&self, ids: &[u64]) -> Result<BTreeMap<u64, Made>, String> {
        self.client.assets_made(ids).map_err(|err| err.to_string())
    }

    fn covers(&self, by: Owner) -> Result<bool, String> {
        self.rights
            .cover(&self.client, by)
            .map_err(|err| err.to_string())
    }

    fn name(&self, by: Owner) -> String {
        match by {
            Owner::User(id) => match self.client.user_info(id) {
                Ok(user) => format!("@{}", user.name),
                Err(_) => format!("user {id}"),
            },
            Owner::Group(id) => match self.client.group_name(id) {
                Ok(name) => name,
                Err(_) => format!("group {id}"),
            },
        }
    }

    fn file(&self, id: u64) -> Result<Vec<u8>, String> {
        self.client
            .asset(id)
            .map(|content| content.bytes)
            .map_err(|err| err.to_string())
    }
}

const USAGE: &str = "\
Makes an app of a .rbxl or .rbxlx file, with the assets that are yours in it:
the ones made by whoever owns the game, by its group, or by who owns the group.

  rbxnative export <place> --out <folder> [options]

";

/// `rbxnative export`, and its exit code.
pub(crate) fn main(args: impl Iterator<Item = String>) -> i32 {
    let mut args = args.peekable();
    if matches!(
        args.peek().map(String::as_str),
        None | Some("--help" | "-h")
    ) {
        println!("{USAGE}{}", command::OPTIONS);
        return 0;
    }
    let host = Host {
        player: None,
        keys: crate::settings::default_config_dir(),
        owned: Some(Box::new(|place, universe, claims| {
            rbx_cloud::session::install_stored();
            let client = Client::signed_in();
            if !client.is_signed_in() {
                return Err(
                    "Sign in to Roblox in RbxNative first, so it can tell which assets are \
                     yours. Or add --offline to pack only what you give with --mine."
                        .to_owned(),
                );
            }
            let library =
                Signed::new(client, universe.unwrap_or(0)).map_err(|err| err.to_string())?;
            let failed = gather(place, &library, claims, &mut |step| match step {
                Step::Asking(count) => eprintln!("Asking who made {count} assets..."),
                Step::Loading(done, total) if total > 0 => eprintln!("Downloaded {done}/{total}"),
                Step::Loading(..) => {}
            })?;
            for Failed { id, why } in failed {
                eprintln!("{id} is yours but didn't download: {why}");
            }
            Ok(())
        })),
    };
    match command::run(args, host) {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("{why}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use rbx_dom::{Content, Variant, WeakDom};
    use rbx_player::policy::{Reason, Verdict};

    use super::*;

    const US: Owner = Owner::Group(9);
    const THEM: Owner = Owner::User(4);

    /// Assets by id, with who made them; `None` for one that won't load.
    struct Shelf {
        assets: BTreeMap<u64, (Owner, Option<Vec<u8>>)>,
        loaded: Mutex<Vec<u64>>,
    }

    impl Library for Shelf {
        fn made(&self, ids: &[u64]) -> Result<BTreeMap<u64, Made>, String> {
            let made = |by| Made {
                name: String::new(),
                kind: "Image".to_owned(),
                by,
            };
            Ok(ids
                .iter()
                .filter_map(|id| Some((*id, made(self.assets.get(id)?.0))))
                .collect())
        }

        fn covers(&self, by: Owner) -> Result<bool, String> {
            Ok(by == US)
        }

        fn name(&self, _: Owner) -> String {
            "@them".to_owned()
        }

        fn file(&self, id: u64) -> Result<Vec<u8>, String> {
            self.loaded.lock().unwrap().push(id);
            self.assets[&id].1.clone().ok_or("HTTP 403".to_owned())
        }
    }

    fn model(textures: &[u64]) -> Vec<u8> {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        for id in textures {
            let decal = dom.new_instance("Decal", "Decal", Some(workspace));
            let uri = Content::Uri(format!("rbxassetid://{id}"));
            dom.set_property(decal, "Texture", Variant::Content(uri))
                .unwrap();
        }
        rbx_binary::serialize(&dom).unwrap()
    }

    #[test]
    fn only_what_the_games_owner_made_is_downloaded_and_packed() {
        let place = model(&[9001, 9002, 9003, 9004]);
        let shelf = Shelf {
            assets: BTreeMap::from([
                // Ours, and a model that leads to one of theirs and one of
                // ours.
                (9001, (US, Some(model(&[9010, 9011])))),
                (9002, (THEM, Some(b"theirs".to_vec()))),
                (9003, (US, None)),
                (9010, (THEM, Some(b"theirs".to_vec()))),
                (9011, (US, Some(b"ours".to_vec()))),
            ]),
            loaded: Mutex::default(),
        };
        let mut claims = Claims::default();
        let failed = gather(&place, &shelf, &mut claims, &mut |_| {}).unwrap();

        assert_eq!(claims.ids().collect::<Vec<_>>(), [9001, 9011]);
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].id, 9003);
        let mut loaded = shelf.loaded.into_inner().unwrap();
        loaded.sort_unstable();
        // Nothing of somebody else's is even downloaded.
        assert_eq!(loaded, [9001, 9003, 9011]);

        let report = export::check(&place, &claims).unwrap();
        let found = |id: u64| {
            let name = format!("rbxassetid://{id}");
            report.entries.iter().find(|e| e.name == name).unwrap()
        };
        for id in [9002, 9010] {
            assert_eq!(found(id).verdict, Verdict::Blocked(Reason::Others));
            assert_eq!(found(id).maker.as_deref(), Some("@them"));
        }
        // Refused is not unknown, and neither is one Roblox says nothing of.
        assert_eq!(found(9003).verdict, Verdict::Blocked(Reason::NotLoaded));
        assert_eq!(found(9003).problem.as_deref(), Some("HTTP 403"));
        assert_eq!(found(9004).verdict, Verdict::Blocked(Reason::Unanswered));
    }

    #[test]
    fn looking_again_asks_again_for_what_failed() {
        let place = model(&[9003, 9004]);
        let mut claims = Claims::default();
        let mut shelf = Shelf {
            assets: BTreeMap::from([(9003, (US, None))]),
            loaded: Mutex::default(),
        };
        let failed = gather(&place, &shelf, &mut claims, &mut |_| {}).unwrap();
        assert_eq!(failed.len(), 1);

        shelf.assets.insert(9003, (US, Some(b"ours".to_vec())));
        shelf.assets.insert(9004, (US, Some(b"too".to_vec())));
        let failed = gather(&place, &shelf, &mut claims, &mut |_| {}).unwrap();
        assert!(failed.is_empty());
        assert_eq!(claims.ids().collect::<Vec<_>>(), [9003, 9004]);
    }
}
