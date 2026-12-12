//! Starting the clients after the first: a join ticket per account, the
//! launch pinned to the first client's server, and the embed.

use gpui_kit::*;
use rbx_play::launch::{ticket_join_uri, ClientProcess};

use super::super::{Phase, PLAY_SOURCE};
#[cfg(any(target_os = "linux", windows))]
use super::View;
use super::{pick_accounts, ExtraClient};
use crate::command_bar::Feedback;
use crate::shell::Shell;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Shell {
    pub(super) fn play_launch_clients(&mut self, first: Option<u64>, cx: &mut Context<Self>) {
        let wanted = self.play.clients.wanted - 1;
        let accounts = pick_accounts(&crate::key_store::accounts().accounts, first, wanted);
        if accounts.len() < wanted {
            self.output.push(
                PLAY_SOURCE,
                Feedback::Warning(t!(
                    "play-clients-need-accounts",
                    wanted = wanted + 1,
                    accounts = accounts.len() + 1
                )),
            );
        }
        let (Some(sandbox), Some(job_id), Some(launcher)) = (
            self.play.sandbox,
            self.play.job_id.clone(),
            self.play.session.as_ref().map(|s| s.client.launcher),
        ) else {
            return;
        };
        let generation = self.play.clients.generation;
        cx.spawn(async move |this, cx| {
            let beside = cx.background_spawn(async move { launcher.beside() }).await;
            let Some(launcher) = beside else {
                let _ = this.update(cx, |shell, cx| {
                    let warning = t!("play-clients-one-app").to_owned();
                    shell.output.push(PLAY_SOURCE, Feedback::Warning(warning));
                    cx.notify();
                });
                return;
            };
            for (at, account) in accounts.into_iter().enumerate() {
                let number = u8::try_from(at + 2).unwrap_or(u8::MAX);
                let name = account.label();
                let session = crate::key_store::account_session(account.id, cx).await;
                let job = job_id.clone();
                let launched = cx
                    .background_spawn(async move {
                        let session = session
                            .map_err(|err| err.to_string())?
                            .ok_or_else(|| t!("misc2-key-account-missing").to_owned())?;
                        let ticket = rbx_cloud::Client::with_session(session)
                            .authentication_ticket()
                            .map_err(|err| err.to_string())?;
                        let at = now_ms();
                        let uri = ticket_join_uri(&ticket, sandbox.place_id, Some(&job), at, at);
                        #[cfg(any(target_os = "linux", windows))]
                        let ignore = rbx_play::embed::Embedded::existing_clients()
                            .map_err(|err| err.to_string())?;
                        let client = ClientProcess::spawn_instance(launcher, &uri)
                            .map_err(|err| err.to_string())?;
                        #[cfg(any(target_os = "linux", windows))]
                        return Ok::<_, String>((client, ignore));
                        #[cfg(not(any(target_os = "linux", windows)))]
                        Ok::<_, String>(client)
                    })
                    .await;
                let ok = this.update(cx, |shell, cx| {
                    if shell.play.clients.generation != generation
                        || shell.play.phase != Phase::Running
                    {
                        return None;
                    }
                    let launched = match launched {
                        Ok(launched) => launched,
                        Err(err) => {
                            shell.output.push(
                                PLAY_SOURCE,
                                Feedback::Warning(t!(
                                    "play-client-failed",
                                    n = number,
                                    name = name.clone(),
                                    err = err
                                )),
                            );
                            return None;
                        }
                    };
                    #[cfg(any(target_os = "linux", windows))]
                    let (client, ignore) = launched;
                    #[cfg(not(any(target_os = "linux", windows)))]
                    let client = launched;
                    #[cfg(any(target_os = "linux", windows))]
                    let watch = client.watch();
                    shell.output.push(
                        PLAY_SOURCE,
                        Feedback::Output(t!(
                            "play-client-joining",
                            n = number,
                            name = name.clone(),
                            client = launcher.name()
                        )),
                    );
                    shell.play.clients.extra.push(ExtraClient {
                        number,
                        account: account.clone(),
                        client,
                        #[cfg(any(target_os = "linux", windows))]
                        view: View::default(),
                    });
                    cx.notify();
                    #[cfg(any(target_os = "linux", windows))]
                    return Some((shell.play_embed_target(cx), ignore, watch));
                    #[cfg(not(any(target_os = "linux", windows)))]
                    Some(())
                });
                let Ok(Some(started)) = ok else {
                    if ok.is_err() {
                        return;
                    }
                    continue;
                };
                #[cfg(any(target_os = "linux", windows))]
                {
                    let (target, ignore, watch) = started;
                    let Some(target) = target else {
                        continue;
                    };
                    let attached = cx
                        .background_spawn(async move {
                            rbx_play::embed::Embedded::attach(
                                target.window,
                                target.rect,
                                &ignore,
                                super::super::EMBED_TIMEOUT,
                                &|| super::super::embed_give_up(&watch),
                            )
                        })
                        .await;
                    let _ = this.update(cx, |shell, cx| {
                        if shell.play.clients.generation != generation {
                            return;
                        }
                        let Some(extra) = shell
                            .play
                            .clients
                            .extra
                            .iter_mut()
                            .find(|e| e.number == number)
                        else {
                            return;
                        };
                        match attached {
                            Ok(embedded) => {
                                // The first client stays on show; this one
                                // waits behind it for the switcher.
                                embedded.hide();
                                extra.view.embedded = Some(embedded);
                                extra.view.last_rect = Some(target.rect);
                            }
                            Err(err) => shell.output.push(
                                PLAY_SOURCE,
                                Feedback::Warning(t!("play-embed-own-window", err = err)),
                            ),
                        }
                        cx.notify();
                    });
                }
                #[cfg(not(any(target_os = "linux", windows)))]
                let () = started;
            }
        })
        .detach();
    }
}
