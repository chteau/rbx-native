//! A thousand small questions a script can ask (`Vector2.new(1, 2) + 1`,
//! `workspace.Parent == game`, `Instance.new("Hint").Name`), each with the
//! answer real Studio 0.751's command bar gave: values, their types and the
//! text of the errors. Ours has to say the same in Edit and in a Local Run.
//!
//! `data/studio_answers.txt` holds them: a `? ` line, then its `= ` answer.
//! `?edit ` marks one that only means something in Edit, or that a running
//! game is answered differently (the goldens have those), `?known ` one we
//! answer differently and say why above it. Numbers may differ in their
//! last digits. `RBXN_ANSWERS=1` prints every wrong one, not the first few.

use rbx_dom::{Variant, WeakDom};
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;
use rbx_sim::session::Session;

const ASK: &str = include_str!("data/studio_answers.luau");
const ANSWERS: &str = include_str!("data/studio_answers.txt");
const PLACE: &[u8] = include_bytes!("../../../assets/tests/TestPlace.rbxl");
/// Questions one script asks: some change the place, so they run in order,
/// but a script has a time limit.
const CHUNK: usize = 60;

struct Question {
    edit_only: bool,
    ask: &'static str,
    answer: &'static str,
}

fn questions() -> Vec<Question> {
    let mut found = Vec::new();
    let mut lines = ANSWERS.lines().filter(|l| l.starts_with(['?', '=']));
    while let Some(line) = lines.next() {
        if line.starts_with("?known ") {
            lines.next();
            continue;
        }
        let (edit_only, ask) = match line.strip_prefix("?edit ") {
            Some(ask) => (true, ask),
            None => (false, line.strip_prefix("? ").expect("a question")),
        };
        let answer = lines.next().and_then(|l| l.strip_prefix('='));
        found.push(Question {
            edit_only,
            ask,
            answer: answer.expect("an answer").trim_start_matches(' '),
        });
    }
    found
}

/// A Luau long string around `text`, whatever brackets it holds.
fn quoted(text: &str) -> String {
    let mut level = String::from("===");
    while text.contains(&format!("]{level}]")) {
        level.push('=');
    }
    format!("[{level}[{text}]{level}]")
}

fn script(questions: &[&Question]) -> String {
    let lines: Vec<String> = questions.iter().map(|q| quoted(q.ask)).collect();
    format!("local LINES = {{{}}} {ASK}", lines.join(","))
}

/// Addresses differ from run to run.
fn plain(answer: &str) -> String {
    let mut out = String::new();
    let mut rest = answer;
    while let Some(at) = rest.find("0x") {
        let digits = rest[at + 2..]
            .find(|c: char| !c.is_ascii_hexdigit())
            .unwrap_or(rest.len() - at - 2);
        if digits >= 8 {
            out.push_str(&rest[..at]);
            out.push_str("0xADDR");
        } else {
            out.push_str(&rest[..at + 2 + digits]);
        }
        rest = &rest[at + 2 + digits..];
    }
    out + rest
}

/// Whether two answers say the same: the same text around the same numbers,
/// `-0` being `0` and a float's last digit its rounding.
fn same(ours: &str, studio: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '+' | '_');
    let mut ours = ours.trim_end().split_inclusive(|c: char| !word(c));
    let mut studio = studio.trim_end().split_inclusive(|c: char| !word(c));
    loop {
        match (ours.next(), studio.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) => {
                let (a, end) = a.split_at(a.trim_end_matches(|c| !word(c)).len());
                let (b, other) = b.split_at(b.trim_end_matches(|c| !word(c)).len());
                let near = match (a.parse::<f64>(), b.parse::<f64>()) {
                    (Ok(a), Ok(b)) => (a - b).abs() <= 1e-6 * a.abs().max(1.0),
                    _ => false,
                };
                if !near || end != other {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

fn check(questions: &[&Question], output: &[String]) {
    let mut wrong = Vec::new();
    for (index, question) in questions.iter().enumerate() {
        let tag = format!("@@{}@@", index + 1);
        let got = output.iter().find_map(|line| line.strip_prefix(&tag));
        let got = plain(got.unwrap_or("NO ANSWER"));
        if !same(&got, &plain(question.answer)) {
            wrong.push(format!(
                "{}\n  Studio: {}\n  ours:   {got}",
                question.ask, question.answer
            ));
        }
    }
    let shown = match std::env::var_os("RBXN_ANSWERS") {
        Some(_) => wrong.len(),
        None => 10,
    };
    let list: Vec<&str> = wrong.iter().take(shown).map(String::as_str).collect();
    assert!(
        wrong.is_empty(),
        "{} of {} answers differ from Studio's:\n{}",
        wrong.len(),
        questions.len(),
        list.join("\n")
    );
}

#[test]
fn the_command_bar_answers_as_studio_does() {
    rbx_sim::edit_world::serve();
    let dom = rbx_binary::deserialize(PLACE).expect("the fixture opens");
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).expect("a VM");
    let questions = questions();
    let mut asked = Vec::new();
    let mut output = Vec::new();
    for chunk in questions.chunks(CHUNK) {
        let chunk: Vec<&Question> = chunk.iter().collect();
        let answers = runtime.run(&script(&chunk)).expect("the script runs");
        let first = asked.len();
        for line in answers.lines() {
            if let Some((index, answer)) = numbered(line) {
                output.push(format!("@@{}@@{answer}", first + index));
            }
        }
        asked.extend(chunk);
    }
    check(&asked, &output);
}

/// The same place played: a server script asks.
#[test]
fn a_local_run_answers_as_studio_does() {
    let mut dom = rbx_binary::deserialize(PLACE).expect("the fixture opens");
    let service = |dom: &WeakDom, class: &str| {
        let mut roots = dom.root_refs().iter().copied();
        roots.find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
    };
    let home = service(&dom, "ServerScriptService").expect("the fixture has one");
    let questions = questions();
    let asked: Vec<&Question> = questions.iter().filter(|q| !q.edit_only).collect();
    // A script each, one after the other: a run has a time limit.
    let mut source = String::from("local ASKED = {}\n");
    for (index, chunk) in asked.chunks(CHUNK).enumerate() {
        source += &format!(
            "ASKED[{}] = function(print) {} end\n",
            index + 1,
            script(chunk)
        );
    }
    source += &format!(
        "for i, ask in ASKED do ask(function(line) \
           local n, answer = string.match(line, '^@@(%d+)@@(.*)$') \
           print('@@' .. (i - 1) * {CHUNK} + n .. '@@' .. answer) end) task.wait() end \
         print('ALL ASKED')"
    );
    dom.set_property(home, "LoadStringEnabled", Variant::Bool(true))
        .expect("the service takes it");
    let script = dom.new_instance("Script", "Asker", Some(home));
    dom.set_property(script, "Source", Variant::String(source))
        .expect("a script has a source");
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    let mut output = Vec::new();
    for _ in 0..60 {
        session.run_for(1.0);
        for (_, printed) in session.take_output() {
            output.extend(printed.lines().to_vec());
        }
        if output.iter().any(|line| line == "ALL ASKED") {
            break;
        }
    }
    assert!(
        output.iter().any(|line| line == "ALL ASKED"),
        "the script never got through:\n{}",
        output.join("\n")
    );
    check(&asked, &output);
}

fn numbered(line: &str) -> Option<(usize, &str)> {
    let (index, answer) = line.strip_prefix("@@")?.split_once("@@")?;
    Some((index.parse().ok()?, answer))
}
