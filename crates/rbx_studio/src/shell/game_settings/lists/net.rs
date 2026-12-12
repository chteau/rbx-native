//! The lists' network half, blocking and run off the UI thread. The
//! capture mock (`Web::Mock`) answers with a canned experience: English
//! source, French translated automatically, two passes and a product.

use gpui_kit::*;
use rbx_cloud::{Language, Localization, SaleItem, SaleKind, SaleUpdate, SupportedLanguage};

use super::{apply_item, Lists, ListsRemote};
use crate::home::Link;
use crate::shell::game_settings::team_create::{describe, Web};
use crate::shell::game_settings::{GameSettingsWindow, Loading};

/// What a save sends: who as, the universe, and each edit.
pub(in crate::shell::game_settings) struct ListsSave {
    web: Web,
    universe_id: u64,
    source: Option<String>,
    added: Vec<String>,
    removed: Vec<String>,
    translation: Vec<(String, bool)>,
    items: Vec<((SaleKind, u64), SaleUpdate)>,
}

/// The languages a save added and removed.
type LanguageChange = (Vec<String>, Vec<String>);

/// How each part of a [`ListsSave`] went.
pub(in crate::shell::game_settings) struct ListsSaved {
    source: Option<Result<String, String>>,
    languages: Option<Result<LanguageChange, String>>,
    translation: Vec<(String, Result<bool, String>)>,
    items: Vec<((SaleKind, u64), Result<SaleUpdate, String>)>,
}

impl Lists {
    /// What a save sends; `None` with nothing edited, unlinked or signed out.
    pub(in crate::shell::game_settings) fn pending(
        &self,
        web: Option<&Web>,
        link: Option<&Link>,
    ) -> Option<ListsSave> {
        if !self.is_dirty() {
            return None;
        }
        Some(ListsSave {
            web: web?.clone(),
            universe_id: link?.universe_id,
            source: self.source.clone(),
            added: self.added.clone(),
            removed: self.removed.clone(),
            translation: self
                .translation
                .iter()
                .map(|(code, on)| (code.clone(), *on))
                .collect(),
            items: self
                .items
                .iter()
                .map(|(key, update)| (*key, update.clone()))
                .collect(),
        })
    }

    /// Takes in what landed as the new baseline; a refused part keeps its
    /// edit and says why.
    pub(in crate::shell::game_settings) fn saved(
        &mut self,
        saved: ListsSaved,
        refusals: &mut Vec<String>,
    ) {
        let mut fail = |reply: Result<(), String>| {
            if let Err(why) = reply {
                refusals.push(why);
            }
        };
        let names: Vec<Language> = self.added.iter().map(|code| self.language(code)).collect();
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        let localization = &mut remote.localization;
        if let Some(reply) = saved.source {
            // Roblox turns automatic translation off for its new source.
            fail(reply.map(|code| {
                for s in &mut localization.supported {
                    if s.language.code == code {
                        s.automatic_translation = false;
                    }
                }
                localization.source = Some(code);
            }));
        }
        if let Some(reply) = saved.languages {
            fail(reply.map(|(added, removed)| {
                localization
                    .supported
                    .retain(|s| !removed.contains(&s.language.code));
                for code in added {
                    let language =
                        names
                            .iter()
                            .find(|l| l.code == code)
                            .cloned()
                            .unwrap_or(Language {
                                name: code.clone(),
                                code,
                            });
                    localization.supported.push(SupportedLanguage {
                        language,
                        automatic_translation: false,
                    });
                }
            }));
        }
        for (code, reply) in saved.translation {
            fail(reply.map(|on| {
                for s in &mut localization.supported {
                    if s.language.code == code {
                        s.automatic_translation = on;
                    }
                }
            }));
        }
        for ((kind, id), reply) in saved.items {
            fail(reply.map(|update| {
                if let Some(item) = remote
                    .items
                    .iter_mut()
                    .find(|i| i.kind == kind && i.id == id)
                {
                    apply_item(item, &update);
                }
            }));
        }
        self.renormalize();
    }

    /// Drops every edit the baseline now agrees with.
    fn renormalize(&mut self) {
        if let Some(code) = self.source.take() {
            self.set_source(&code);
        }
        let (added, removed) = (
            std::mem::take(&mut self.added),
            std::mem::take(&mut self.removed),
        );
        for code in added {
            self.add_language(&code);
        }
        for code in removed {
            self.remove_language(&code);
        }
        for (code, on) in std::mem::take(&mut self.translation) {
            self.set_translation(&code, on);
        }
        for ((kind, id), update) in std::mem::take(&mut self.items) {
            self.edit_item(kind, id, |u| *u = update);
        }
    }
}

/// Sends each part and says how it went; a refusal doesn't stop the rest.
pub(in crate::shell::game_settings) fn save(save: &ListsSave) -> ListsSaved {
    let cookie = match &save.web {
        Web::Live(cookie) => cookie,
        Web::Mock => {
            return ListsSaved {
                source: save.source.clone().map(Ok),
                languages: (!save.added.is_empty() || !save.removed.is_empty())
                    .then(|| Ok((save.added.clone(), save.removed.clone()))),
                translation: save
                    .translation
                    .iter()
                    .map(|(code, on)| (code.clone(), Ok(*on)))
                    .collect(),
                items: save
                    .items
                    .iter()
                    .map(|(key, update)| (*key, Ok(update.clone())))
                    .collect(),
            }
        }
    };
    let universe = save.universe_id;
    let err = |e: rbx_cloud::CloudError| describe(&e);
    // A new language goes in before it can be the source, and the old
    // source comes out only once it no longer is.
    let languages = |added: &[String], removed: &[String]| {
        (!added.is_empty() || !removed.is_empty()).then(|| {
            rbx_cloud::set_supported_languages(cookie, universe, added, removed)
                .map(|()| (added.to_vec(), removed.to_vec()))
                .map_err(err)
        })
    };
    let added = languages(&save.added, &[]);
    let source = save.source.as_ref().map(|code| {
        rbx_cloud::set_source_language(cookie, universe, code)
            .map(|()| code.clone())
            .map_err(err)
    });
    let removed = languages(&[], &save.removed);
    let languages = match (added, removed) {
        (Some(Ok((a, _))), Some(Ok((_, r)))) => Some(Ok((a, r))),
        (Some(Err(e)), _) | (_, Some(Err(e))) => Some(Err(e)),
        (a, None) => a,
        (None, r) => r,
    };
    ListsSaved {
        source,
        languages,
        translation: save
            .translation
            .iter()
            .map(|(code, on)| {
                let reply = rbx_cloud::set_automatic_translation(cookie, universe, code, *on);
                (code.clone(), reply.map_err(err))
            })
            .collect(),
        items: save
            .items
            .iter()
            .map(|((kind, id), update)| {
                let reply = rbx_cloud::update_sale_item(cookie, universe, *kind, *id, update);
                ((*kind, *id), reply.map(|()| update.clone()).map_err(err))
            })
            .collect(),
    }
}

/// The lists and the language choices for `universe_id`.
fn read(web: &Web, universe_id: u64) -> Result<(ListsRemote, Vec<Language>), String> {
    let cookie = match web {
        Web::Live(cookie) => cookie,
        Web::Mock => return Ok(mock()),
    };
    let err = |e: rbx_cloud::CloudError| describe(&e);
    let remote = ListsRemote {
        localization: rbx_cloud::localization(cookie, universe_id).map_err(err)?,
        items: rbx_cloud::sale_items(cookie, universe_id).map_err(err)?,
    };
    Ok((remote, rbx_cloud::creator_languages(cookie).map_err(err)?))
}

fn mock() -> (ListsRemote, Vec<Language>) {
    let language = |code: &str, name: &str| Language {
        code: code.to_owned(),
        name: name.to_owned(),
    };
    let item = |kind, id, name: &str, description: &str, price: Option<u32>| SaleItem {
        kind,
        id,
        name: name.to_owned(),
        description: description.to_owned(),
        for_sale: price.is_some(),
        price_robux: price,
        locked: false,
    };
    let choices = vec![
        language("en", "English"),
        language("fr", "French"),
        language("de", "German"),
        language("es", "Spanish"),
        language("pt", "Portuguese"),
        language("ja", "Japanese"),
        language("ko", "Korean"),
    ];
    let remote = ListsRemote {
        localization: Localization {
            source: Some("en".to_owned()),
            supported: vec![
                SupportedLanguage {
                    language: language("en", "English"),
                    automatic_translation: false,
                },
                SupportedLanguage {
                    language: language("fr", "French"),
                    automatic_translation: true,
                },
            ],
        },
        items: vec![
            item(
                SaleKind::Pass,
                11,
                "VIP",
                "Gold name tag and a faster jump.",
                Some(250),
            ),
            item(
                SaleKind::Pass,
                12,
                "Radio",
                "Play music for the server.",
                None,
            ),
            item(
                SaleKind::Product,
                21,
                "500 Coins",
                "A bag of coins.",
                Some(25),
            ),
        ],
    };
    (remote, choices)
}

impl GameSettingsWindow {
    /// Reads the lists for the current link, dropping the edits.
    pub(in crate::shell::game_settings) fn load_lists(&mut self, cx: &mut Context<Self>) {
        let lists = &mut self.lists;
        lists.generation += 1;
        lists.reset(None);
        let generation = lists.generation;
        let (Some(link), Some(web)) = (self.link.clone(), self.team_create.web.clone()) else {
            cx.notify();
            return;
        };
        lists.loading = Loading::Busy;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let universe_id = link.universe_id;
            let reply = cx
                .background_spawn(async move { read(&web, universe_id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let lists = &mut this.lists;
                if generation != lists.generation {
                    return;
                }
                match reply {
                    Ok((remote, choices)) => {
                        lists.choices = choices;
                        lists.reset(Some(remote));
                        this.reseed = true;
                    }
                    Err(message) => lists.loading = Loading::Failed(message),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
