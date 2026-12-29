//! The Files & recovery and Account pages: Auto-Recovery, the name Play
//! gives test copies, the Roblox sign-in with its account switcher, and
//! Discord Rich Presence.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::game_settings::Interface;
use crate::key_store;
use crate::launcher::old_key::{self, OldKey};
use crate::launcher::ui;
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
    /// An older build's API key, looked for once the page shows.
    old_key: Option<OldKey>,
    old_key_asked: bool,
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
                old_key: None,
                old_key_asked: false,
                lang: crate::i18n::generation(),
                window: window.window_handle(),
            },
            Subscription::join(subscription, commit),
        )
    }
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
                .background_spawn(async move { play_sandbox::provision(session) })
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
                    rbx_cloud::Client::signed_in()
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
                    rbx_cloud::Client::signed_in()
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
            Status::Checking => t!("settingswindow3-updates-checking-describe").into(),
            Status::UpToDate(v) => t!("settingswindow3-updates-latest", version = v).into(),
            Status::Installed(v) => t!("settingswindow3-updates-installed", version = v).into(),
            Status::Failed(e) => t!("settingswindow3-updates-failed", error = e).into(),
        };
        let control = if blocked.is_none() {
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
        Section::new(
            t!("settingswindow3-updates-section"),
            vec![
                automatic,
                Row::new(t!("settingswindow3-updates-check-row"), control).describe(description),
                api,
            ],
        )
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
                    PlayClient::Automatic,
                    t!("settingswindow3-play-client-auto"),
                ),
                (
                    PlayClient::LocalRun,
                    t!("settingswindow3-play-client-local"),
                ),
                (
                    PlayClient::Legacy,
                    if cfg!(target_os = "linux") {
                        t!("settingswindow3-play-client-sober")
                    } else {
                        t!("settingswindow3-play-client-roblox")
                    },
                ),
            ]
            .into_iter()
            .map(|(each, label)| {
                let pick = self.shell_fn(move |shell, cx| shell.set_play_client(each, cx));
                (label, client == each, pick)
            })
            .collect(),
        );
        let interface = crate::game_settings::get().interface;
        let interface_picker = segmented(
            "play-interface",
            26.,
            [
                (Interface::Roblox, t!("settingswindow3-interface-roblox")),
                (Interface::RbxNative, "RbxNative"),
                (Interface::Classic, t!("settingswindow3-interface-classic")),
            ]
            .into_iter()
            .map(|(each, label)| {
                let pick = self.shell_fn(move |shell, cx| shell.set_play_interface(each, cx));
                (label, interface == each, pick)
            })
            .collect(),
        );
        let own_window = self.shell.read(cx).play.own_window;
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
                        .changed(client != PlayClient::Automatic, |shell, cx| {
                            shell.set_play_client(PlayClient::Automatic, cx)
                        }),
                    Row::new(t!("settingswindow3-interface"), interface_picker)
                        .describe(t!("settingswindow3-interface-describe"))
                        .changed(interface != Interface::Roblox, |shell, cx| {
                            shell.set_play_interface(Interface::Roblox, cx)
                        }),
                    Row::new(
                        t!("settingswindow3-play-own-window"),
                        toggle(
                            "play-own-window",
                            own_window,
                            self.set(move |shell, cx| shell.set_play_own_window(!own_window, cx)),
                        ),
                    )
                    .describe(if cfg!(target_os = "macos") {
                        t!("settingswindow3-play-own-window-describe-mac")
                    } else {
                        t!("settingswindow3-play-own-window-describe")
                    })
                    .changed(own_window, |shell, cx| shell.set_play_own_window(false, cx)),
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

    /// Looks for an older build's key the first time the page shows.
    fn ask_old_key(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.recovery.old_key_asked, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let found = old_key::find(cx).await;
            let _ = this.update(cx, |this, cx| {
                this.recovery.old_key = found;
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_old_key(&mut self, cx: &mut Context<Self>) {
        self.recovery.old_key = Some(OldKey::Removing);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let state = old_key::remove(cx).await;
            let _ = this.update(cx, |this, cx| {
                this.recovery.old_key = Some(state);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a `key_store` account change, then has the shell follow the
    /// new sign-in (presence, Home, open windows).
    fn change_account<F>(&mut self, change: F, cx: &mut Context<Self>)
    where
        F: AsyncFnOnce(&mut AsyncApp) -> anyhow::Result<()> + 'static,
    {
        self.recovery.accounts_error = None;
        let shell = self.shell.downgrade();
        cx.spawn(async move |this, cx| {
            let result = change(cx).await;
            let _ = shell.update(cx, |shell, cx| shell.restore_roblox_session(cx));
            cx.update(crate::launcher::reload_home);
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = result {
                    this.recovery.accounts_error = Some(error.to_string().into());
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The signed-in account's card: who, and Sign in or Sign out.
    fn account_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let index = key_store::accounts();
        let active = index.active_account();
        let user_id = {
            let presence = &self.shell.read(cx).studio_presence;
            presence
                .session
                .is_some()
                .then(|| presence.user_id.or(active.map(|account| account.user_id)))
                .flatten()
        };
        let headshot = user_id.and_then(|id| crate::headshot::headshot(id, cx));
        let studio_presence = &self.shell.read(cx).studio_presence;
        let signed_in = studio_presence.session.is_some();
        let name: SharedString = match (&studio_presence.user_names, active) {
            _ if !signed_in => t!("settingswindow3-signed-out").into(),
            (Some((name, display)), _) => key_store::accounts::label(name, display).into(),
            (None, Some(account)) => account.label().into(),
            (None, None) => t!("settingswindow3-signin-done").into(),
        };
        let meta: SharedString = if signed_in {
            t!("settingswindow3-signed-in-meta").into()
        } else {
            t!("settingswindow3-signed-out-meta").into()
        };
        let initial: SharedString = if signed_in {
            name.chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .collect::<String>()
                .into()
        } else {
            SharedString::default()
        };
        let action = if signed_in {
            ui::button(
                "roblox-sign-out",
                t!("settingswindow3-signin-out"),
                ui::Weight::Secondary,
                true,
            )
            // Signing out puts the sign-in window straight back up, so the
            // next account is one code away; closing it stays signed out.
            .on_click(cx.listener(|this, _, _, cx| {
                this.shell.update(cx, |shell, cx| {
                    shell.roblox_sign_out(cx);
                    shell.open_roblox_login(cx);
                });
            }))
        } else {
            ui::button(
                "roblox-sign-in",
                t!("settingswindow3-signin-in"),
                ui::Weight::Primary,
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.shell
                    .update(cx, |shell, cx| shell.open_roblox_login(cx));
            }))
        };
        let avatar = h_flex()
            .flex_none()
            .size(px(34.))
            .rounded_full()
            .items_center()
            .justify_center()
            .bg(tokens::accent_soft())
            .text_color(tokens::check_on())
            .text_size(px(14.))
            .font_weight(FontWeight::BOLD);
        let avatar = match (signed_in, headshot) {
            (true, Some(image)) => avatar.child(img(image).size_full().rounded_full()),
            (true, None) => avatar.child(initial),
            (false, _) => avatar.child(icon("user-round", 17.)),
        };
        let old_key = self.recovery.old_key.as_ref().map(|state| {
            div().px(px(16.)).pb(px(12.)).child(old_key::note(
                state,
                cx.listener(|this, _, _, cx| this.remove_old_key(cx)),
            ))
        });
        v_flex()
            .child(
                h_flex()
                    .gap(px(12.))
                    .py(px(14.))
                    .px(px(16.))
                    .items_center()
                    .child(avatar)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                text(12.5, 17.)
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name),
                            )
                            .child(
                                text(11.5, 16.)
                                    .truncate()
                                    .text_color(tokens::text2())
                                    .child(meta),
                            ),
                    )
                    .child(action),
            )
            .children(old_key)
            .into_any_element()
    }

    /// The other accounts signed in on this computer, each a switch away,
    /// and Add account.
    fn other_accounts(&mut self, cx: &mut Context<Self>) -> Div {
        let index = key_store::accounts();
        let mut list = v_flex().gap(px(6.));
        for account in index.accounts.iter().filter(|a| Some(a.id) != index.active) {
            let id = account.id;
            let label: SharedString = account.label().into();
            let initial: SharedString = label
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .collect::<String>()
                .into();
            list = list.child(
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
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .child(
                        secondary_button(
                            ("account-switch", id as usize),
                            "repeat",
                            t!("settingswindow3-account-switch"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_account(
                                async move |cx| key_store::switch(id, cx).await.map(|_| ()),
                                cx,
                            );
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
                                this.change_account(
                                    async move |cx| key_store::remove(id, cx).await,
                                    cx,
                                );
                            })),
                    ),
            );
        }
        list = list.child(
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
                .on_click(cx.listener(|this, _, _, cx| {
                    this.shell
                        .update(cx, |shell, cx| shell.open_roblox_login(cx));
                })),
        );
        if let Some(error) = &self.recovery.accounts_error {
            list = list.child(
                text(11.5, 16.)
                    .text_color(tokens::text_error())
                    .child(error.clone()),
            );
        }
        list
    }

    pub(super) fn account_page(&mut self, cx: &mut Context<Self>) -> Vec<Section> {
        self.ask_old_key(cx);
        let presence = self.shell.read(cx).studio_presence.enabled;
        let card = self.account_card(cx);
        let accounts = self.other_accounts(cx);
        let play = self.play_sandbox_section(cx);
        vec![
            Section {
                head: Some(card),
                ..Section::new(
                    "Roblox",
                    vec![
                        Row::new(t!("settingswindow3-accounts"), div())
                            .describe(t!("settingswindow3-accounts-describe"))
                            .below(accounts),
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
