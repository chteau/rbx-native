//! `TextGenerator` in a game somebody runs a server for: what the script
//! asks gets to whoever writes the text, and the answer or the error back,
//! while the game goes on.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_lua::server::{Services, TextAnswer, TextAsk, TextModel};
use rbx_sim::{conformance, Session};

#[derive(Debug, Default)]
struct Echo(Mutex<Vec<TextAsk>>);

impl TextModel for Echo {
    fn write(&self, ask: &TextAsk) -> Result<TextAnswer, String> {
        self.0.lock().unwrap().push(ask.clone());
        if ask.prompt == "too much" {
            return Err("that was a lot of requests".into());
        }
        Ok(TextAnswer {
            text: format!("You said {}", ask.prompt),
            context: "token".into(),
            model: "echo-1".into(),
        })
    }
}

fn scripts(dom: &WeakDom) -> Ref {
    let mut roots = dom.root_refs().iter().copied();
    let found = roots.find(|r| {
        dom.get(*r)
            .is_some_and(|i| i.class() == "ServerScriptService")
    });
    found.expect("a ServerScriptService")
}

/// Runs `source` on the server until it has printed `count` lines.
fn run(source: &str, text: Option<Arc<Echo>>, count: usize) -> Vec<String> {
    let mut dom = conformance::bare_place();
    let parent = scripts(&dom);
    let script = dom.new_instance("Script", "Script", Some(parent));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.set_services(Services {
        text: text.map(|echo| echo as Arc<dyn TextModel>),
        ..Services::default()
    });
    session.start();
    let mut lines = Vec::new();
    let until = Instant::now() + Duration::from_secs(20);
    while lines.len() < count && Instant::now() < until {
        session.step();
        for (_, output) in session.take_output() {
            lines.extend(output.lines().iter().cloned());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    lines
}

#[test]
fn what_a_script_asks_is_written_by_the_host() {
    let echo = Arc::new(Echo::default());
    let lines = run(
        "local writer = Instance.new('TextGenerator')
        writer.SystemPrompt = 'You are a shopkeeper'
        writer.Temperature = 9
        writer:SetAttribute('Player', 7)
        local answer = writer:GenerateTextAsync({ UserPrompt = 'hello', MaxTokens = 50 })
        print(answer.GeneratedText, answer.ContextToken, answer.Model)
        writer:SetAttribute('Player', 0)
        writer:GenerateTextAsync({ UserPrompt = 'nobody wrote this', ContextToken = answer.ContextToken })
        print(pcall(writer.GenerateTextAsync, writer, { UserPrompt = 'too much' }))",
        Some(echo.clone()),
        2,
    );
    assert_eq!(lines[0], "You said hello token echo-1");
    assert!(lines[1].starts_with("false") && lines[1].contains("a lot of requests"));
    let asks = echo.0.lock().unwrap();
    assert_eq!(asks[0].players, [7]);
    assert_eq!(asks[0].system, "You are a shopkeeper");
    assert_eq!((asks[0].most, asks[0].temperature), (50, 1.0));
    assert!(asks[1].players.is_empty());
    assert_eq!(asks[1].context, "token");
}

#[test]
fn wrong_requests_and_games_without_it_get_an_error() {
    let lines = run(
        "local writer = Instance.new('TextGenerator')
        print(pcall(writer.GenerateTextAsync, writer, { UserPrompt = 3 }))
        print(pcall(writer.GenerateTextAsync, writer, {}))
        print(pcall(writer.GenerateTextAsync, writer, { UserPrompt = 'hi' }))",
        None,
        3,
    );
    assert!(lines.iter().all(|l| l.starts_with("false")), "{lines:?}");
    assert!(lines[0].contains("UserPrompt must be a string"));
    assert!(lines[2].contains("isn't available"));
}
