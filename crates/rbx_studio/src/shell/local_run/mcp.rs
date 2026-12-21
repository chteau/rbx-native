//! The MCP tools on a Local Run, as on Studio's own playtest: the Client
//! and Server trees for the tree tools, `execute_luau` on either side, and
//! the input tools playing the player's client. The legacy client's
//! equivalents go through its probe (`shell::play`).

use std::sync::mpsc;

use gpui_kit::Context;
use rbx_dom::WeakDom;
use rbx_play::protocol::CommandBody;
use rbx_sim::Peer;

use super::super::Shell;
use crate::mcp::{LocalAsk, LocalProbe, LocalStep, PlayInput, PlayState};

/// `tostring` of a probe question's answer.
const TOSTRING: &str = "return function(value) return tostring(value) end";

/// The probe's input questions, run in the client by its own module.
fn input_source(body: &CommandBody) -> Result<String, String> {
    let json = serde_json::to_string(body).map_err(|err| err.to_string())?;
    let mut level = String::new();
    while json.contains(&format!("]{level}]")) {
        level.push('=');
    }
    Ok(format!(
        "(function()\n{}\nend)().handle(game:GetService(\"HttpService\"):JSONDecode([{level}[{json}]{level}]))",
        rbx_play::inject::PROBE_INPUT
    ))
}

/// The input tools' steps waiting on the client's scripts.
#[derive(Default)]
pub(in crate::shell) struct Mcp {
    asks: Option<(mpsc::Sender<LocalAsk>, mpsc::Receiver<LocalAsk>)>,
    waiting: Vec<(rbx_lua::Reported, mpsc::Sender<Result<String, String>>)>,
}

impl Shell {
    /// What MCP sees of the Local Run in this window, if one runs.
    pub(in crate::shell) fn local_run_mcp_state(&self) -> Option<PlayState> {
        if self.play.live.local.starting {
            return Some(PlayState::Starting);
        }
        let run = self.play.live.local.running.as_ref()?;
        Some(match (run.playing, run.windowed) {
            (false, _) => PlayState::Run,
            // Server & Clients keeps the edited place in this window.
            (true, true) => PlayState::Playing,
            (true, false) => PlayState::ShowingLive,
        })
    }

    /// The last run is still shutting down: a start asked for now would be
    /// refused.
    pub(in crate::shell) fn local_run_stopping(&self) -> bool {
        self.play.live.local.stopping
    }

    /// Play's players are still on their way in.
    pub(in crate::shell) fn local_run_joining(&self) -> bool {
        self.play
            .live
            .local
            .running
            .as_ref()
            .is_some_and(|run| run.playing && run.joining)
    }

    /// The peer MCP's Client means: the shown player, else the first.
    fn local_run_mcp_client(&self) -> Option<Peer> {
        let run = self.play.live.local.running.as_ref()?;
        if !run.playing || run.status.clients.is_empty() {
            return None;
        }
        Some(match run.view {
            Peer::Client(i) if !run.windowed => Peer::Client(i),
            _ => Peer::Client(0),
        })
    }

    /// The Client (`client`) or Server tree of the Local Run, for the tree
    /// tools: the one this window shows, else the session's copy of it as
    /// of the last frame.
    pub(in crate::shell) fn local_run_mcp_dom(&self, client: bool) -> Option<&WeakDom> {
        let peer = match client {
            true => self.local_run_mcp_client()?,
            false => Peer::Server,
        };
        let run = self.play.live.local.running.as_ref()?;
        if !run.windowed && run.view == peer {
            return Some(&self.dom);
        }
        run.mcp.iter().find(|(p, _)| *p == peer).map(|(_, dom)| dom)
    }

    /// execute_luau on the Local Run's client or server.
    pub(in crate::shell) fn local_run_mcp_exec(
        &mut self,
        client: bool,
        code: &str,
        cx: &mut Context<Self>,
    ) -> Result<rbx_lua::Reported, String> {
        let peer = match client {
            true => self.local_run_mcp_client(),
            false => Some(Peer::Server),
        };
        let peer = peer.ok_or_else(|| "the game is not running".to_owned())?;
        self.local_run_start_reported(peer, code, rbx_play::exec::PROBE_SERIALIZE, cx)
            .ok_or_else(|| "the game is not running".to_owned())
    }

    /// Starts `code` in `peer` on the session's thread; what it reports
    /// lands in the returned slot, now if it finished at once, else with
    /// the frame it finishes on.
    fn local_run_start_reported(
        &mut self,
        peer: Peer,
        code: &str,
        serialize: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<rbx_lua::Reported> {
        let run = self.play.live.local.running.as_mut()?;
        let reported = rbx_lua::Reported::default();
        let id = run.next_ask;
        run.next_ask += 1;
        run.asks.insert(id, reported.clone());
        let code = code.to_owned();
        let started = run
            .worker
            .ask(move |side| side.start_reported(id, peer, &code, serialize));
        cx.spawn(async move |this, cx| {
            if let Ok(Some(answer)) = started.await {
                let _ = this.update(cx, |shell, _| {
                    let run = shell.play.live.local.running.as_mut();
                    if let Some(reported) = run.and_then(|run| run.asks.remove(&id)) {
                        *reported.borrow_mut() = Some(answer);
                    }
                });
            }
        })
        .detach();
        Some(reported)
    }

    /// The input tools' way into the player shown in this window's 3D view.
    pub(in crate::shell) fn local_run_mcp_input(&mut self) -> Option<PlayInput> {
        let run = self.play.live.local.running.as_ref()?;
        if !run.playing || run.windowed || run.replay.is_some() {
            return None;
        }
        let (sender, _) = self
            .play
            .live
            .local
            .mcp
            .asks
            .get_or_insert_with(mpsc::channel);
        Some(PlayInput::LocalRun(LocalProbe(sender.clone())))
    }

    /// Answers the input tools' steps (called on every MCP drain): mouse and
    /// keys go to the game as the 3D view sends a person's, questions run
    /// in the client and answer once its scripts did.
    pub(in crate::shell) fn local_run_mcp_poll(&mut self, cx: &mut Context<Self>) {
        let asks: Vec<LocalAsk> = match &self.play.live.local.mcp.asks {
            Some((_, receiver)) => receiver.try_iter().collect(),
            None => Vec::new(),
        };
        for ask in asks {
            if let Some(result) = self.local_run_mcp_step(ask.step, cx) {
                match result {
                    Ok(Some(reported)) => self
                        .play
                        .live
                        .local
                        .mcp
                        .waiting
                        .push((reported, ask.answer)),
                    Ok(None) => {
                        let _ = ask.answer.send(Ok(String::new()));
                    }
                    Err(err) => {
                        let _ = ask.answer.send(Err(err));
                    }
                }
            } else {
                let _ = ask.answer.send(Err("the playtest ended".to_owned()));
            }
        }
        self.play
            .live
            .local
            .mcp
            .waiting
            .retain(|(reported, answer)| match reported.borrow_mut().take() {
                Some(result) => {
                    let _ = answer.send(result);
                    false
                }
                None => true,
            });
        if self.play.live.local.running.is_none() {
            // Dropping the senders ends every wait with "the playtest ended".
            self.play.live.local.mcp = Mcp::default();
        }
    }

    /// One step; `None` once no Local Run takes input here.
    #[allow(clippy::type_complexity)]
    fn local_run_mcp_step(
        &mut self,
        step: LocalStep,
        cx: &mut Context<Self>,
    ) -> Option<Result<Option<rbx_lua::Reported>, String>> {
        self.local_run_mcp_client()?;
        if let LocalStep::Ask(body) = step {
            // The chat bar is the editor's: the text goes in as typed.
            if let CommandBody::TypeText { text, .. } = &body {
                let typed = self
                    .viewport
                    .update(cx, |viewport, cx| viewport.mcp_chat_text(text, cx));
                if typed {
                    return Some(Ok(Some(std::rc::Rc::new(std::cell::RefCell::new(Some(
                        Ok("typed".to_owned()),
                    ))))));
                }
            }
            let source = match input_source(&body) {
                Ok(source) => source,
                Err(err) => return Some(Err(err)),
            };
            let peer = self.local_run_mcp_client()?;
            let reported = self.local_run_start_reported(peer, &source, TOSTRING, cx)?;
            return Some(Ok(Some(reported)));
        }
        let answer = self.viewport.update(cx, |viewport, cx| match step {
            LocalStep::Size => {
                let [w, h] = viewport.play_viewport_size();
                Some(format!("{}x{}", w.round(), h.round()))
            }
            LocalStep::Move(x, y) => {
                viewport.mcp_pointer(x as f32, y as f32);
                None
            }
            LocalStep::Button(button, down) => {
                viewport.mcp_button(button, down);
                None
            }
            LocalStep::Scroll(up) => {
                viewport.mcp_wheel(if up { 1.0 } else { -1.0 });
                None
            }
            LocalStep::Key(code, down) => {
                viewport.mcp_key(code, down, cx);
                None
            }
            LocalStep::Type(text) => {
                viewport.mcp_chat_text(&text, cx);
                None
            }
            LocalStep::Ask(_) => None,
        });
        let reported = answer.map(|text| std::rc::Rc::new(std::cell::RefCell::new(Some(Ok(text)))));
        Some(Ok(reported))
    }
}

#[cfg(test)]
mod tests {
    use super::input_source;
    use rbx_play::protocol::CommandBody;

    /// The probe's own input module answers the question in a Local Run's
    /// client, as it does in the real one.
    #[test]
    fn locate_runs_the_probe_input_module_in_the_client() {
        let source = input_source(&CommandBody::Locate { path: None }).unwrap();
        let mut session =
            rbx_sim::Session::new(rbx_sim::conformance::bare_place()).expect("the place runs");
        session.start();
        session.join("Player1", -1, None).expect("joins");
        session.run_for(0.5);
        let sim = session.sim(rbx_sim::Peer::Client(0)).unwrap();
        let reported = sim.vm().start_reported(&source, super::TOSTRING);
        session.run_for(0.1);
        let answer = reported.borrow().clone().expect("answered").expect("ok");
        let located: rbx_play::protocol::Located = serde_json::from_str(&answer).unwrap();
        assert!(located.x.is_none());
        assert!(located.width > 0.0 && located.height > 0.0, "{answer}");
    }

    /// A JSON body holding `]]` still makes one long string.
    #[test]
    fn the_long_string_level_steps_past_the_body() {
        let body = CommandBody::TypeText {
            text: "a]]b]=]c".to_owned(),
            path: None,
        };
        let source = input_source(&body).unwrap();
        assert!(source.contains("[==[{"), "{source}");
    }
}
