//! The Files & recovery and Account pages: Auto-Recovery, the name Play
//! gives test copies, the stored Roblox accounts with their switcher,
//! and Discord Rich Presence.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::key_store;
use crate::launcher::{self, ui, KeyTag};
use crate::recovery::{self, INTERVAL_DEFAULT, INTERVAL_MINUTES};
use crate::shell::play::copy_name;
use crate::shell::play_sandbox;
use crate::shell::PlayClient;
use crate::tokens;

use super::kit::{
    icon, mono, readout, secondary_button, segmented, text, ticked_slider, toggle, Row, Section,
};
use super::nav::tilde;
use super::{SettingsWindow, Shell};

/// The Interval row's slider, one stop per minute.
pub(super) struct RecoveryControls {
    interval: Entity<SliderState>,
    sandbox: Entity<InputState>,
    sandbox_error: Option<SharedString>,
    /// "Create one for me" is running.
    sandbox_busy: bool,
    /// The sandbox's name, read once per universe.
    sandbox_name: Option<(u64, SharedString)>,
    sandbox_name_asked: Option<u64>,
    copy_name: Entity<InputState>,
    /// The setting as the field last showed it, to notice a reset elsewhere.
    copy_name_seen: String,
    accounts_error: Option<SharedString>,
    pub(super) key_removal: super::key_remove::KeyRemoval,
    /// The owner and key name last written to the accounts index, so a
    /// check is recorded once.
    labelled: Option<(SharedString, SharedString, SharedString)>,
    lang: usize,
    window: AnyWindowHandle,
}

impl RecoveryControls {
    pub(super) fn new(
        shell: &Entity<Shell>,
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> (Self, Subscription) {
        let sandbox = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("settingswindow3-sandbox-placeholder"))
        });
        let (low, high) = INTERVAL_MINUTES;
        let minutes = shell.read(cx).recovery.minutes();
        let interval = cx.new(|_| {
            SliderState::new()
                .min(low as f32)
                .max(high as f32)
                .step(1.)
                .default_value(minutes as f32)
        });
        let subscription = cx.subscribe(&interval, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(SliderValue::Single(value)) = event {
                let minutes = value.round() as u32;
                this.shell
                    .update(cx, |shell, cx| shell.set_recovery_minutes(minutes, cx));
            }
        });
        let copy_name_seen = shell.read(cx).play.copy_name.clone();
        let copy_name = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(copy_name_seen.clone(), window, cx);
            state
        });
        let commit = cx.subscribe(&copy_name, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let text = input.read(cx).value().to_string();
                this.shell
                    .update(cx, |shell, cx| shell.set_play_copy_name(text, cx));
            }
        });
        (
            RecoveryControls {
                interval,
                sandbox,
                sandbox_error: None,
                sandbox_busy: false,
                sandbox_name: None,
                sandbox_name_asked: None,
                copy_name,
                copy_name_seen,
                accounts_error: None,
                key_removal: Default::default(),
                labelled: None,
                lang: crate::i18n::generation(),
                window: window.window_handle(),
            },
            Subscription::join(subscription, commit),
        )
    }
}

/// Opens Roblox's publishing page; a replaced or removed key is checked again.
fn open_publishing(window: WeakEntity<SettingsWindow>, cx: &mut App) {
    launcher::open_publishing(
        move |cx| {
            let _ = window.update(cx, |this, cx| {
                this.key = None;
                cx.notify();
            });
        },
        cx,
    );
}

impl SettingsWindow {
    /// "Create one for me": finds or makes "RbxNative Sandbox".
    fn create_sandbox(&mut self, cx: &mut Context<Self>) {
        if self.recovery.sandbox_busy {
            return;
        }
        self.recovery.sandbox_busy = true;
        self.recovery.sandbox_error = None;
        let session = self.shell.read(cx).roblox_session();
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_spawn(async move {
                    play_sandbox::provision(rbx_cloud::ApiKey::from_env_or_config(), session)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.recovery.sandbox_busy = false;
                match made {
                    Ok(made) => {
                        this.recovery.sandbox_error = made.warning.map(Into::into);
                        this.shell.update(cx, |shell, cx| {
                            shell.set_play_sandbox(Some(made.sandbox), cx)
                        });
                    }
                    Err(error) => this.recovery.sandbox_error = Some(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Reads the current sandbox's name when the universe changed.
    fn load_sandbox_name(&mut self, universe_id: u64, cx: &mut Context<Self>) {
        if self.recovery.sandbox_name_asked == Some(universe_id) {
            return;
        }
        self.recovery.sandbox_name_asked = Some(universe_id);
        cx.spawn(async move |this, cx| {
            let name = cx
                .background_spawn(async move {
                    rbx_cloud::Client::new(rbx_cloud::ApiKey::from_env_or_config())
                        .universe(universe_id)
                        .map(|universe| universe.display_name)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(name) = name {
                    this.recovery.sandbox_name = Some((universe_id, name.into()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn use_sandbox(&mut self, cx: &mut Context<Self>) {
        let text = self.recovery.sandbox.read(cx).value().trim().to_string();
        let place_id = rbx_cloud::place_id_from_link(&text).or_else(|| text.parse::<u64>().ok());
        let Some(place_id) = place_id else {
            self.recovery.sandbox_error = Some(t!("settingswindow3-sandbox-bad-link").into());
            cx.notify();
            return;
        };
        self.recovery.sandbox_error = None;
        cx.spawn(async move |this, cx| {
            let resolved = cx
                .background_spawn(async move {
                    rbx_cloud::Client::new(rbx_cloud::ApiKey::from_env_or_config())
                        .universe_of_place(place_id)
                        .map_err(|error| error.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match resolved {
                    Ok(None) => {
                        this.recovery.sandbox_error =
                            Some(t!("settingswindow3-sandbox-no-universe").into())
                    }
                    Ok(Some(universe_id)) => {
                        this.shell.update(cx, |shell, cx| {
                            shell.set_play_sandbox(
                                Some(crate::settings::PlaySandbox {
                                    place_id,
                                    universe_id,
                                }),
                                cx,
                            )
                        });
                    }
                    Err(error) => this.recovery.sandbox_error = Some(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl SettingsWindow {
    fn play_sandbox_section(&mut self, cx: &mut Context<Self>) -> Section {
        let current = self.shell.read(cx).play.sandbox;
        if let Some(sandbox) = &current {
            self.load_sandbox_name(sandbox.universe_id, cx);
        }
        let busy = self.recovery.sandbox_busy;
        let input = self.recovery.sandbox.clone();
        if crate::i18n::changed(&mut self.recovery.lang) {
            let input = input.clone();
            let window = self.recovery.window;
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    input.update(cx, |state, cx| {
                        state.set_placeholder(t!("settingswindow3-sandbox-placeholder"), window, cx)
                    });
                });
            });
        }
        let mut row = Row::new(
            t!("settingswindow3-sandbox-place"),
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(div().w(px(180.)).child(Input::new(&input)))
                .child(
                    ui::button(
                        "sandbox-use",
                        t!("settingswindow3-sandbox-use"),
                        ui::Weight::Secondary,
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.use_sandbox(cx))),
                )
                .children(current.is_none().then(|| {
                    ui::button(
                        "sandbox-create",
                        if busy {
                            t!("settingswindow3-sandbox-creating")
                        } else {
                            t!("settingswindow3-sandbox-create")
                        },
                        ui::Weight::Primary,
                        !busy,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.create_sandbox(cx)))
                }))
                .children(current.as_ref().map(|_| {
                    ui::button(
                        "sandbox-clear",
                        t!("settingswindow3-sandbox-clear"),
                        ui::Weight::Secondary,
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.shell
                            .update(cx, |shell, cx| shell.set_play_sandbox(None, cx));
                    }))
                })),
        )
        .describe(t!("settingswindow3-sandbox-describe"));
        let mut below = v_flex().gap(px(4.));
        let mut any = false;
        if let Some(sandbox) = &current {
            any = true;
            let name = match &self.recovery.sandbox_name {
                Some((id, name)) if *id == sandbox.universe_id => format!("{name} \u{b7} "),
                _ => String::new(),
            };
            let universe_id = sandbox.universe_id;
            below = below
                .child(mono(11.5, 16.).child(format!(
                    "{name}{}",
                    t!(
                        "settingswindow3-sandbox-ids",
                        place = sandbox.place_id,
                        universe = sandbox.universe_id
                    )
                )))
                .child(
                    h_flex().child(
                        ui::button(
                            "sandbox-dashboard",
                            t!("settingswindow3-sandbox-dashboard"),
                            ui::Weight::Secondary,
                            true,
                        )
                        .on_click(move |_, _, cx| {
                            cx.open_url(&play_sandbox::dashboard_url(universe_id))
                        }),
                    ),
                );
        }
        if let Some(error) = &self.recovery.sandbox_error {
            any = true;
            below = below.child(
                text(11.5, 16.)
                    .text_color(tokens::text_error())
                    .child(error.clone()),
            );
        }
        if any {
            row = row.below(below);
        }
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut rows = vec![row];
        #[cfg(target_os = "macos")]
        rows.extend(self.network_helper_row(cx));
        Section::new(t!("settingswindow3-play-section"), rows)
    }

    /// macOS: the root helper the network simulator installs once, with a
    /// way to take it off again.
    #[cfg(target_os = "macos")]
    fn network_helper_row(&mut self, cx: &mut Context<Self>) -> Option<Row> {
        use rbx_play::netsim::dummynet;

        if !dummynet::helper_installed() {
            return None;
        }
        let button = secondary_button(
            "netsim-helper-remove",
            "trash",
            t!("settingswindow3-network-helper-remove"),
        )
        .on_click(cx.listener(|_, _, _, cx| {
            cx.spawn(async move |this, cx| {
                let removed = cx
                    .background_spawn(async { dummynet::remove_helper() })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if let Err(error) = removed {
                        this.shell.update(cx, |shell, _| {
                            shell.output.push_warning(&t!(
                                "settingswindow3-network-helper-failed",
                                error = error
                            ));
                        });
                    }
                    cx.notify();
                });
            })
            .detach();
        }));
        Some(
            Row::new(t!("settingswindow3-network-helper"), button)
                .describe(t!("settingswindow3-network-helper-describe")),
        )
    }

    fn updates_section(&mut self, cx: &mut Context<Self>) -> Section {
        use crate::updater::{self, Status};

        let blocked = updater::blocked();
        let automatic = match &blocked {
            None => {
                let on = updater::automatic();
                let shell = self.shell.clone();
                let weak = cx.entity().downgrade();
                Row::new(
                    t!("core-setting-automatic-updates"),
                    toggle("auto-update", on, move |_, _, cx| {
                        if let Err(error) = updater::set_automatic(!on) {
                            shell.update(cx, |shell, _| {
                                shell.output.push_warning(&t!(
                                    "settingswindow3-updates-save-failed",
                                    error = error
                                ));
                            });
                        }
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }),
                )
                .describe(t!("settingswindow3-updates-automatic-describe"))
                .changed(!on, |_, _| {
                    let _ = updater::set_automatic(true);
                })
            }
            Some(blocked) => Row::new(
                t!("core-setting-automatic-updates"),
                readout(t!("settingswindow3-off")),
            )
            .describe(blocked.reason()),
        };
        let version = super::about::version();
        let status = updater::status();
        let description: SharedString = match &status {
            Status::Idle => t!("settingswindow3-updates-idle", version = version).into(),
            Status::Checking => match updater::progress() {
                Some((received, expected)) => t!(
                    "mobileperf-update-downloading",
                    received = received >> 20,
                    expected = expected >> 20
                )
                .into(),
                None => t!("settingswindow3-updates-checking-describe").into(),
            },
            Status::Available(offer) => t!(
                "mobileui-update-out-size",
                version = offer.version.to_string(),
                size = offer.bytes >> 20
            )
            .into(),
            Status::Downloaded(v, _) => t!("mobileperf-update-ready", version = v).into(),
            Status::UpToDate(v) => t!("settingswindow3-updates-latest", version = v).into(),
            Status::Installed(v) => t!("settingswindow3-updates-installed", version = v).into(),
            Status::Failed(e) => t!("settingswindow3-updates-failed", error = e).into(),
        };
        let control = if let Status::Available(_) = &status {
            secondary_button(
                "update-download",
                "download",
                t!("mobileui-update-download"),
            )
            .on_click(|_, _, _| {
                updater::download_offer();
            })
            .into_any_element()
        } else if let Status::Downloaded(_, apk) = &status {
            let apk = apk.clone();
            let shell = self.shell.clone();
            secondary_button(
                "update-install",
                "download",
                t!("mobileperf-update-install"),
            )
            .on_click(move |_, _, cx| {
                if let Err(error) = crate::mobile::install_apk(&apk) {
                    shell.update(cx, |shell, _| {
                        shell
                            .output
                            .push_warning(&t!("mobileperf-update-install-failed", error = error));
                    });
                }
            })
            .into_any_element()
        } else if blocked.is_none() {
            let label = if status == Status::Checking {
                t!("settingswindow3-updates-checking")
            } else {
                t!("settingswindow3-updates-check-now")
            };
            secondary_button("update-check", "refresh-cw", label)
                .on_click(cx.listener(|_, _, _, cx| {
                    if updater::begin() {
                        // Its own thread, like the launch check: a download
                        // can take minutes, too long to hold a pool worker.
                        std::thread::spawn(updater::finish);
                        cx.spawn(async move |this, cx| {
                            while updater::running() {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(250))
                                    .await;
                                // The download's progress, in the row.
                                if updater::progress().is_some() {
                                    let _ = this.update(cx, |_, cx| cx.notify());
                                }
                            }
                            let _ = this.update(cx, |_, cx| cx.notify());
                        })
                        .detach();
                    }
                    cx.notify();
                }))
                .into_any_element()
        } else {
            div().into_any_element()
        };
        let api_on = updater::api_dump();
        let api_description: SharedString = match rbx_reflection::ReflectionDatabase::active_dump()
        {
            _ if !api_on => t!("settingswindow3-api-off").into(),
            rbx_reflection::ActiveDump::Bundled => t!("settingswindow3-api-bundled").into(),
            rbx_reflection::ActiveDump::Fetched { version, added } => t!(
                "settingswindow3-api-fetched",
                version = version,
                added = added
            )
            .into(),
        };
        let shell = self.shell.clone();
        let weak = cx.entity().downgrade();
        let api = Row::new(
            t!("settingswindow3-api-newer"),
            toggle("api-dump", api_on, move |_, _, cx| {
                if let Err(error) = updater::set_api_dump(!api_on) {
                    shell.update(cx, |shell, _| {
                        shell.output.push_warning(&t!(
                            "settingswindow3-updates-save-failed",
                            error = error
                        ));
                    });
                }
                let _ = weak.update(cx, |_, cx| cx.notify());
            }),
        )
        .describe(api_description)
        .changed(!api_on, |_, _| {
            let _ = updater::set_api_dump(true);
        });
        let mut rows = vec![automatic];
        // Android checks once a day; over mobile data only when asked to.
        if cfg!(target_os = "android") || crate::mobile::layout::enabled() {
            let wifi = updater::wifi_only();
            let weak = cx.entity().downgrade();
            rows.push(
                Row::new(
                    t!("mobileui-update-wifi-only"),
                    toggle("update-wifi-only", wifi, move |_, _, cx| {
                        let _ = updater::set_wifi_only(!wifi);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }),
                )
                .describe(t!("mobileui-update-wifi-only-describe")),
            );
        }
        rows.push(Row::new(t!("settingswindow3-updates-check-row"), control).describe(description));
        rows.push(api);
        Section::new(t!("settingswindow3-updates-section"), rows)
    }

    pub(super) fn files_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let (enabled, minutes) = {
            let state = &self.shell.read(cx).recovery;
            (state.enabled(), state.minutes())
        };
        // A reset elsewhere moves the setting; the slider follows it.
        let interval = self.recovery.interval.clone();
        if (interval.read(cx).value().end() - minutes as f32).abs() > 1e-4 {
            interval.update(cx, |state, cx| state.set_value(minutes as f32, window, cx));
        }
        let (low, high) = INTERVAL_MINUTES;
        let ticks: Vec<f32> = (low..=high)
            .map(|stop| (stop - low) as f32 / (high - low) as f32)
            .collect();
        let shown = recovery::folder().as_deref().map(tilde).unwrap_or_default();
        let template = self.shell.read(cx).play.copy_name.clone();
        if template != self.recovery.copy_name_seen {
            self.recovery.copy_name_seen = template.clone();
            let value = template.clone();
            self.recovery
                .copy_name
                .update(cx, |state, cx| state.set_value(value, window, cx));
        }
        let copy_input = self.recovery.copy_name.clone();
        let strip = self.shell.read(cx).strip_on_publish();
        let client = self.shell.read(cx).play.client;
        let client_picker = segmented(
            "play-client",
            26.,
            [
                (
                    PlayClient::LocalRun,
                    t!("settingswindow3-play-client-local"),
                ),
                (PlayClient::Legacy, t!("settingswindow3-play-client-legacy")),
            ]
            .into_iter()
            .map(|(each, label)| {
                let pick = self.shell_fn(move |shell, cx| shell.set_play_client(each, cx));
                (label, client == each, pick)
            })
            .collect(),
        );
        let updates = self.updates_section(cx);
        vec![
            Section::new(
                t!("settingswindow3-publishing-section"),
                vec![Row::new(
                    t!("core-setting-strip-on-publish"),
                    toggle(
                        "strip-on-publish",
                        strip,
                        self.set(move |shell, cx| shell.set_strip_on_publish(!strip, cx)),
                    ),
                )
                .describe(t!("settingswindow3-publishing-strip-describe"))
                .changed(!strip, |shell, cx| shell.set_strip_on_publish(true, cx))],
            ),
            Section::new(
                t!("settingswindow3-recovery-title"),
                vec![
                    Row::new(
                        t!("settingswindow3-recovery-title"),
                        toggle(
                            "auto-recovery",
                            enabled,
                            self.set(move |shell, cx| shell.set_auto_recovery(!enabled, cx)),
                        ),
                    )
                    .describe(t!("settingswindow3-recovery-describe"))
                    .changed(!enabled, |shell, cx| shell.set_auto_recovery(true, cx)),
                    Row::new(
                        t!("settingswindow3-recovery-interval"),
                        h_flex()
                            .gap(px(10.))
                            .items_center()
                            .child(ticked_slider(&interval, 180., &ticks, cx))
                            .child(readout(t!(
                                "settingswindow3-recovery-minutes",
                                minutes = minutes
                            ))),
                    )
                    .describe(t!("settingswindow3-recovery-interval-describe"))
                    .indent()
                    .changed(minutes != INTERVAL_DEFAULT, |shell, cx| {
                        shell.set_recovery_minutes(INTERVAL_DEFAULT, cx)
                    }),
                    Row::new(
                        t!("settingswindow3-recovery-folder"),
                        secondary_button(
                            "open-auto-saves",
                            "folder",
                            t!("settingswindow3-recovery-open"),
                        )
                        .on_click(|_, _, cx| recovery::open_folder(cx)),
                    )
                    .describe_mono(shown),
                ],
            ),
            Section::new(
                t!("settingswindow3-play-section"),
                vec![
                    Row::new(t!("settingswindow3-play-client"), client_picker)
                        .describe(t!("settingswindow3-play-client-describe"))
                        .changed(client != PlayClient::LocalRun, |shell, cx| {
                            shell.set_play_client(PlayClient::LocalRun, cx)
                        }),
                    Row::new(
                        t!("settingswindow3-copy-name"),
                        div().w(px(200.)).child(Input::new(&copy_input)),
                    )
                    .describe(t!("settingswindow3-copy-name-describe", token = "{place}"))
                    .changed(template != copy_name::DEFAULT, |shell, cx| {
                        shell.set_play_copy_name(copy_name::DEFAULT.to_owned(), cx)
                    }),
                ],
            ),
            updates,
        ]
    }

    pub(super) fn account_page(&mut self, cx: &mut Context<Self>) -> Vec<Section> {
        // Checked when the page is first shown, not when the window opens:
        // the check is a round trip to Roblox.
        // A search reads this page's rows too, and shouldn't start one.
        let summary = if self.key.is_none() && !self.query(cx).is_empty() {
            launcher::KeySummary {
                name: t!("settingswindow3-key-yours").into(),
                tag: None,
                meta: SharedString::default(),
                owner: None,
            }
        } else {
            let check = self.key.get_or_insert_with(|| {
                let check = launcher::check_stored_key(cx);
                cx.observe(&check, |_, _, cx| cx.notify()).detach();
                check
            });
            let check = check.read(cx);
            let tail = t!("settingswindow3-key-tail");
            let summary = launcher::key_summary(check, tail);
            // The last check's card stands in while this one runs, which
            // only replaces it if Roblox now says something else. Names are
            // only stored once a check found the key ready, so an account
            // with them was ready last time, also one saved before its line
            // was kept (that one says what it can until the check is back).
            let index = key_store::accounts();
            let cached = index
                .active
                .and_then(|id| index.get(id))
                .filter(|account| !account.owner.is_empty() && !account.key_name.is_empty());
            match cached {
                Some(account) if launcher::key_checking(check) => launcher::KeySummary {
                    name: account.key_name.clone().into(),
                    tag: Some(KeyTag::Ready),
                    meta: if account.ready_meta.is_empty() {
                        format!("{} \u{b7} {tail}", account.owner).into()
                    } else {
                        account.ready_meta.clone().into()
                    },
                    owner: Some(account.owner.clone().into()),
                },
                // Offline, or Roblox out of reach: still this account's
                // card, saying why it wasn't checked, not a nameless one.
                Some(account) if launcher::key_unreachable(check) => launcher::KeySummary {
                    name: account.key_name.clone().into(),
                    tag: None,
                    meta: format!("{} \u{b7} {}", account.owner, summary.meta).into(),
                    owner: Some(account.owner.clone().into()),
                },
                _ => summary,
            }
        };
        let name: SharedString = match &summary.owner {
            Some(_) => t!("settingswindow3-key-open-cloud", name = summary.name).into(),
            None => summary.name.clone(),
        };
        let tag = summary.tag.map(|tag| {
            let (label, color) = match tag {
                KeyTag::Ready => (t!("settingswindow3-key-ready"), tokens::diff_add()),
                KeyTag::NeedsAttention => {
                    (t!("settingswindow3-key-attention"), tokens::text_error())
                }
                KeyTag::Refused => (t!("settingswindow3-key-refused"), tokens::text_error()),
            };
            h_flex()
                .h(px(18.))
                .px(px(6.))
                .items_center()
                .rounded(px(4.))
                .bg(Rgba { a: 0.12, ..color })
                .text_color(color)
                .text_size(px(10.5))
                .line_height(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
        });
        let window = cx.entity().downgrade();
        let key_card = h_flex()
            .gap(px(12.))
            .py(px(14.))
            .px(px(16.))
            .items_center()
            .child(
                h_flex()
                    .flex_none()
                    .size(px(34.))
                    .rounded(px(8.))
                    .items_center()
                    .justify_center()
                    .bg(tokens::accent_soft())
                    .text_color(tokens::check_on())
                    .child(icon("key-round", 18.)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                text(12.5, 17.)
                                    .min_w_0()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name),
                            )
                            .children(tag),
                    )
                    .child(
                        text(11.5, 16.)
                            .truncate()
                            .text_color(tokens::text2())
                            .child(summary.meta.clone()),
                    ),
            )
            .children(self.remove_key_button(cx))
            .child(
                h_flex()
                    .id("open-publishing")
                    .flex_none()
                    .h(px(28.))
                    .px(px(10.))
                    .gap(px(6.))
                    .items_center()
                    .border_1()
                    .border_color(tokens::border2())
                    .rounded(px(5.))
                    .bg(tokens::field_select())
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|this| this.bg(tokens::secondary_hover()))
                    .child(t!("settingswindow3-key-open-publishing"))
                    .child(icon("external-link", 12.))
                    .on_click({
                        let window = window.clone();
                        move |_, _, cx| open_publishing(window.clone(), cx)
                    }),
            );
        let owner = summary
            .owner
            .clone()
            .unwrap_or_else(|| t!("settingswindow3-account-you").into());
        let initial: SharedString = owner
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .collect::<String>()
            .into();
        if let (Some(owner), Some(KeyTag::Ready)) = (&summary.owner, summary.tag) {
            let labels = (owner.clone(), summary.name.clone(), summary.meta.clone());
            if self.recovery.labelled.as_ref() != Some(&labels) {
                key_store::label_active(&labels.0, &labels.1, &labels.2);
                self.recovery.labelled = Some(labels);
            }
        }
        let index = key_store::accounts();
        let others: Vec<_> = index
            .accounts
            .iter()
            .filter(|account| Some(account.id) != index.active)
            .cloned()
            .collect();
        let mut accounts = v_flex().gap(px(6.));
        accounts = accounts.child(
            h_flex()
                .h(px(40.))
                .px(px(12.))
                .gap(px(10.))
                .items_center()
                .border_1()
                .border_color(tokens::accent_line())
                .rounded(px(6.))
                .bg(tokens::accent_soft())
                .child(
                    h_flex()
                        .size(px(22.))
                        .rounded_full()
                        .items_center()
                        .justify_center()
                        .bg(tokens::avatar_on_accent())
                        .text_color(tokens::check_on())
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .child(initial),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(owner),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(tokens::text2())
                        .child(t!("settingswindow3-account-key", name = summary.name)),
                )
                .child(
                    text(10.5, 14.)
                        .px(px(6.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens::check_on())
                        .child(t!("settingswindow3-account-active")),
                ),
        );
        for account in others {
            let id = account.id;
            let owner: SharedString = if account.owner.is_empty() {
                t!("settingswindow3-account-unnamed").into()
            } else {
                account.owner.clone().into()
            };
            let initial: SharedString = owner
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .collect::<String>()
                .into();
            accounts = accounts.child(
                h_flex()
                    .h(px(40.))
                    .px(px(12.))
                    .gap(px(10.))
                    .items_center()
                    .border_1()
                    .border_color(tokens::border())
                    .rounded(px(6.))
                    .child(
                        h_flex()
                            .size(px(22.))
                            .rounded_full()
                            .items_center()
                            .justify_center()
                            .bg(tokens::accent_soft())
                            .text_color(tokens::check_on())
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .child(initial),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(owner),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.5))
                            .text_color(tokens::text2())
                            .child(if account.key_name.is_empty() {
                                String::new()
                            } else {
                                t!("settingswindow3-account-key", name = account.key_name)
                            }),
                    )
                    .child(
                        secondary_button(
                            ("account-switch", id as usize),
                            "repeat",
                            t!("settingswindow3-account-switch"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.recovery.accounts_error = None;
                            cx.spawn(async move |this, cx| {
                                let result = key_store::switch(id, cx).await;
                                let _ = this.update(cx, |this, cx| {
                                    match result {
                                        Ok(()) => this.key = None,
                                        Err(error) => {
                                            this.recovery.accounts_error =
                                                Some(error.to_string().into())
                                        }
                                    }
                                    cx.notify();
                                });
                            })
                            .detach();
                        })),
                    )
                    .child(
                        div()
                            .id(("account-remove", id as usize))
                            .flex_none()
                            .cursor_pointer()
                            .text_color(tokens::text2())
                            .hover(|this| this.text_color(tokens::text_error()))
                            .child(icon("trash", 14.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.recovery.accounts_error = None;
                                cx.spawn(async move |this, cx| {
                                    let result = key_store::remove(id, cx).await;
                                    let _ = this.update(cx, |this, cx| {
                                        if let Err(error) = result {
                                            this.recovery.accounts_error =
                                                Some(error.to_string().into());
                                        }
                                        this.key = None;
                                        cx.notify();
                                    });
                                })
                                .detach();
                            })),
                    ),
            );
        }
        accounts = accounts.child(
            h_flex()
                .id("account-add")
                .h(px(40.))
                .px(px(12.))
                .gap(px(10.))
                .items_center()
                .border_1()
                .border_dashed()
                .border_color(tokens::border2())
                .rounded(px(6.))
                .text_size(px(12.))
                .text_color(tokens::text2())
                .cursor_pointer()
                .hover(|this| this.bg(tokens::secondary_hover()))
                .child(icon("plus", 13.))
                .child(t!("settingswindow3-account-add"))
                .on_click({
                    let window = window.clone();
                    move |_, _, cx| open_publishing(window.clone(), cx)
                }),
        );
        if let Some(error) = &self.recovery.accounts_error {
            accounts = accounts.child(
                text(11.5, 16.)
                    .text_color(tokens::text_error())
                    .child(error.clone()),
            );
        }
        let studio_presence = &self.shell.read(cx).studio_presence;
        let signed_in = studio_presence.session.is_some();
        let presence = studio_presence.enabled;
        let status = match (signed_in, &studio_presence.user_names) {
            (false, _) => String::new(),
            (true, Some((name, display))) if name.is_empty() || name == display => {
                t!("settingswindow3-signin-as", display = display)
            }
            (true, Some((name, display))) => {
                t!(
                    "settingswindow3-signin-as-user",
                    display = display,
                    name = name
                )
            }
            (true, None) => t!("settingswindow3-signin-done").to_string(),
        };
        let sign_in_control = if signed_in {
            h_flex()
                .gap(px(10.))
                .items_center()
                .child(text(12., 16.).text_color(tokens::text2()).child(status))
                .child(
                    ui::button(
                        "roblox-sign-out",
                        t!("settingswindow3-signin-out"),
                        ui::Weight::Secondary,
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.shell.update(cx, |shell, cx| shell.roblox_sign_out(cx));
                    })),
                )
        } else {
            h_flex().child(
                ui::button(
                    "roblox-sign-in",
                    t!("settingswindow3-signin-in"),
                    ui::Weight::Primary,
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.shell
                        .update(cx, |shell, cx| shell.open_roblox_login(cx));
                })),
            )
        };
        let play = self.play_sandbox_section(cx);
        vec![
            Section {
                head: Some(
                    v_flex()
                        .child(key_card)
                        .children(self.remove_key_strip(cx))
                        .into_any_element(),
                ),
                ..Section::new(
                    "Roblox",
                    vec![
                        Row::new(t!("settingswindow3-accounts"), div())
                            .describe(t!("settingswindow3-accounts-describe"))
                            .below(accounts),
                        Row::new(t!("settingswindow3-signin-row"), sign_in_control)
                            .describe(t!("settingswindow3-signin-describe")),
                        Row::new(
                            t!("settingswindow3-studio-presence"),
                            toggle(
                                "studio-presence",
                                presence,
                                self.set(move |shell, cx| shell.set_studio_presence(!presence, cx)),
                            ),
                        )
                        .describe(t!("settingswindow3-studio-presence-describe"))
                        .changed(presence, |shell, cx| shell.set_studio_presence(false, cx)),
                        {
                            let offline = rbx_net::forced();
                            let detected = rbx_net::status() == rbx_net::Status::Detected;
                            let control = if rbx_net::env_forced() {
                                readout(t!("settingswindow3-offline-env")).into_any_element()
                            } else {
                                toggle(
                                    "offline-mode",
                                    offline,
                                    self.set(move |shell, cx| shell.set_offline(!offline, cx)),
                                )
                                .into_any_element()
                            };
                            Row::new(t!("settingswindow3-offline"), control)
                                .describe(if detected {
                                    t!("settingswindow3-offline-detected")
                                } else {
                                    t!("settingswindow3-offline-describe")
                                })
                                .changed(offline, |shell, cx| shell.set_offline(false, cx))
                        },
                    ],
                )
            },
            play,
            {
                let enabled = self.shell.read(cx).discord.is_some();
                let hide = self.shell.read(cx).discord_hide_names;
                Section::new(
                    "Discord",
                    vec![
                        Row::new(
                            "Rich Presence",
                            toggle(
                                "discord-presence",
                                enabled,
                                self.set(move |shell, cx| shell.set_discord_presence(!enabled, cx)),
                            ),
                        )
                        .describe(t!("settingswindow3-discord-describe"))
                        .changed(enabled, |shell, cx| shell.set_discord_presence(false, cx)),
                        Row::new(
                            t!("settingswindow3-discord-hide"),
                            toggle(
                                "discord-hide-names",
                                hide,
                                self.set(move |shell, cx| shell.set_discord_hide_names(!hide, cx)),
                            ),
                        )
                        .describe(t!("settingswindow3-discord-hide-describe"))
                        .indent()
                        .changed(!hide, |shell, cx| shell.set_discord_hide_names(true, cx)),
                    ],
                )
            },
        ]
    }
}
