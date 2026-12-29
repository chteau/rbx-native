use super::*;
use crate::outside::{Answer, Call};

/// A model that repeats how many messages it was sent.
#[derive(Default)]
struct Echo(Mutex<Vec<Value>>);

impl Outside for Arc<Echo> {
    fn call(&self, call: Call) -> Result<Answer, String> {
        let body: Value = serde_json::from_str(&call.body.unwrap()).unwrap();
        let count = body["messages"].as_array().unwrap().len();
        self.0.lock().unwrap().push(body);
        let said = json!({ "model": "echo-1", "choices": [{
            "message": { "content": format!("{count} messages") },
            "finish_reason": "stop" }] });
        Ok(Answer {
            status: 200,
            body: said.to_string().into_bytes(),
        })
    }
}

fn ai(with: impl FnOnce(&mut Settings)) -> (tempfile::TempDir, Arc<Echo>, Arc<Ai>) {
    let dir = tempfile::tempdir().unwrap();
    let echo = Arc::new(Echo::default());
    let mut settings = Settings {
        provider: "openai".into(),
        company: "Echo Inc.".into(),
        model: "echo".into(),
        url: "http://localhost:1/v1".into(),
        ..Settings::default()
    };
    with(&mut settings);
    let log = Arc::new(Log::open(&dir.path().join("logs")).unwrap());
    let outside = Box::new(Arc::clone(&echo));
    let ai = Ai::with(&settings, None, dir.path(), log, outside).unwrap();
    (dir, echo, Arc::new(ai))
}

fn ask(players: &[i64], prompt: &str) -> TextAsk {
    TextAsk {
        players: players.to_vec(),
        prompt: prompt.into(),
        ..TextAsk::default()
    }
}

#[test]
fn a_players_words_wait_for_their_yes() {
    let (dir, echo, ai) = ai(|_| {});
    let asking = Arc::clone(&ai);
    let answer = std::thread::spawn(move || asking.write(1, &ask(&[7], "hi")));
    let asked = loop {
        let words = ai.heard(1);
        if let Some(word) = words.into_iter().next() {
            break word;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    assert_eq!(asked, json!({ "what": "Ask", "user": 7 }));
    assert!(echo.0.lock().unwrap().is_empty(), "nothing went out");
    ai.agree(1, 7, true);
    assert_eq!(answer.join().unwrap().unwrap().text, "1 messages");
    let words = ai.heard(1);
    assert_eq!(words[0]["yes"], true);
    assert_eq!(words[1]["what"], "Answer");

    // It's kept, and they can take it back.
    ai.save().unwrap();
    let log = Arc::clone(&ai.log);
    let outside = Box::new(Arc::clone(&echo));
    let again = Ai::with(&ai.settings, None, dir.path(), log, outside).unwrap();
    assert!(again.write(1, &ask(&[7], "hi")).is_ok());
    again.agree(1, 7, false);
    let no = again.write(1, &ask(&[7], "hi")).unwrap_err();
    assert!(no.contains("didn't allow"), "{no}");
    assert!(again.write(1, &ask(&[], "a name for a cave")).is_ok());
    again.forget(7);
    assert_eq!(again.came(7)["yes"], Value::Null);
}

#[test]
fn another_company_has_to_ask_again() {
    let (dir, echo, ai) = ai(|_| {});
    ai.agree(1, 7, true);
    ai.save().unwrap();
    let mut settings = ai.settings.clone();
    settings.company = "Other Inc.".into();
    let outside = Box::new(echo);
    let other = Ai::with(&settings, None, dir.path(), Arc::clone(&ai.log), outside);
    assert_eq!(other.unwrap().came(7)["yes"], Value::Null);
}

#[test]
fn requests_run_out_for_a_player_and_for_everybody() {
    let (_dir, echo, ai) = ai(|settings| {
        settings.per_minute = 2;
        settings.day_total = 4;
    });
    for user in [7, 8] {
        ai.agree(1, user, true);
    }
    assert!(ai.write(1, &ask(&[7], "a")).is_ok());
    assert!(ai.write(1, &ask(&[7], "b")).is_ok());
    let more = ai.write(1, &ask(&[7], "c")).unwrap_err();
    assert!(more.contains("in a minute"), "{more}");
    assert!(ai.write(1, &ask(&[8], "a")).is_ok());
    assert!(ai.write(1, &ask(&[], "a")).is_ok());
    let more = ai.write(1, &ask(&[8], "b")).unwrap_err();
    assert!(more.contains("for today"), "{more}");
    assert_eq!(echo.0.lock().unwrap().len(), 4);
}

#[test]
fn a_player_has_a_share_of_the_day() {
    let (_dir, _echo, ai) = ai(|settings| settings.per_day = 1);
    ai.agree(1, 7, true);
    assert!(ai.write(1, &ask(&[7], "a")).is_ok());
    assert!(ai.write(1, &ask(&[7], "b")).unwrap_err().contains("today"));
}

#[test]
fn a_conversation_goes_on_and_sizes_have_an_end() {
    let (_dir, echo, ai) = ai(|settings| {
        settings.longest_prompt = 10;
        settings.longest_answer = 50;
    });
    let first = ai.write(1, &ask(&[], "hi")).unwrap();
    assert_eq!(first.model, "echo-1");
    let next = TextAsk {
        context: first.context.clone(),
        most: 9_999,
        ..ask(&[], "more")
    };
    assert_eq!(ai.write(1, &next).unwrap().text, "3 messages");
    assert_eq!(echo.0.lock().unwrap()[1]["max_tokens"], 50);
    let lost = TextAsk {
        context: "made up".into(),
        ..ask(&[], "more")
    };
    assert_eq!(ai.write(1, &lost).unwrap().text, "1 messages");
    let long = ai.write(1, &ask(&[], "far too long")).unwrap_err();
    assert!(long.contains("UserPrompt"), "{long}");
    let odd = TextAsk {
        schema: "[]".into(),
        ..ask(&[], "hi")
    };
    assert!(ai.write(1, &odd).unwrap_err().contains("JsonSchema"));
}

#[test]
fn a_long_conversation_loses_its_beginning() {
    let mut inner = Inner {
        kept: Kept::default(),
        unsaved: false,
        talks: HashMap::new(),
        minute: Rate::new(1, Duration::from_secs(1)),
        under_way: 0,
        words: Vec::new(),
    };
    let mut turns = vec![(By::Player, "x".repeat(MOST_LETTERS))];
    for n in 0..MOST_TURNS {
        let by = if n % 2 == 0 { By::Model } else { By::Player };
        turns.push((by, n.to_string()));
    }
    let name = inner.remember(turns, "end");
    let kept = &inner.talks[&name].turns;
    assert!(kept.len() <= MOST_TURNS);
    assert_eq!(kept.front().unwrap().0, By::Player);
    assert_eq!(kept.back().unwrap().1, "end");
}
