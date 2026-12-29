//! The two ways there are to ask a model for text, written from OpenAI's
//! and Anthropic's own references. Plain HTTP for both: the server only ever
//! asks for one answer and waits for it.

use serde_json::{json, Value};

use super::settings::{Kind, Settings};
use crate::outside::{Answer, Call};

/// Models that think first count it as part of the answer. Without room for
/// that, a short answer would be used up before its first word.
const THINKING: u32 = 4_096;
/// The API version its reference describes.
const ANTHROPIC_VERSION: &str = "2026-10-21";
const MOST_ANSWER: u64 = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Player,
    Model,
}

/// What a request is made of.
pub struct Request<'a> {
    pub system: &'a str,
    /// The conversation so far, ending with what is asked now.
    pub said: &'a [(By, String)],
    pub schema: Option<Value>,
    /// The longest answer, in tokens.
    pub most: u32,
    pub temperature: f64,
    pub top: f64,
    pub seed: i64,
}

pub struct Said {
    pub text: String,
    pub model: String,
}

pub fn call(settings: &Settings, key: Option<&str>, request: &Request) -> Option<Call> {
    let kind = settings.kind()?;
    let mut headers = vec![("content-type", "application/json".to_owned())];
    let (end, body) = match kind {
        Kind::OpenAi => {
            if let Some(key) = key {
                headers.push(("authorization", format!("Bearer {key}")));
            }
            ("chat/completions", openai(settings, request))
        }
        Kind::Anthropic => {
            if let Some(key) = key {
                headers.push(("x-api-key", key.to_owned()));
            }
            headers.push(("anthropic-version", ANTHROPIC_VERSION.to_owned()));
            ("messages", anthropic(settings, request))
        }
    };
    Some(Call {
        url: format!("{}/{end}", settings.base()),
        headers,
        body: Some(body.to_string()),
        most: MOST_ANSWER,
    })
}

fn turns(said: &[(By, String)]) -> Vec<Value> {
    let role = |by: &By| match by {
        By::Player => "user",
        By::Model => "assistant",
    };
    (said.iter())
        .map(|(by, text)| json!({ "role": role(by), "content": text }))
        .collect()
}

/// The answer's length in words, for models whose limit includes thinking.
fn short(system: &str, most: u32) -> String {
    let words = (most / 4 * 3).max(1);
    format!("{system}\n\nKeep the answer under {words} words.")
        .trim_start()
        .to_owned()
}

fn openai(settings: &Settings, request: &Request) -> Value {
    // OpenAI's own models take the new name for the limit, with thinking
    // counted in it. The servers that copy the API mostly know the old one.
    let theirs = settings.base().starts_with("https://api.openai.com/");
    let mut messages = turns(request.said);
    let system = match theirs {
        true => short(request.system, request.most),
        false => request.system.to_owned(),
    };
    if !system.is_empty() {
        messages.insert(0, json!({ "role": "system", "content": system }));
    }
    let mut body = json!({ "model": settings.model, "messages": messages });
    match theirs {
        true => body["max_completion_tokens"] = request.most.saturating_add(THINKING).into(),
        false => body["max_tokens"] = request.most.into(),
    }
    if !settings.effort.is_empty() {
        body["reasoning_effort"] = settings.effort.as_str().into();
    }
    if settings.sampling {
        body["temperature"] = request.temperature.into();
        body["top_p"] = request.top.into();
        if request.seed != 0 {
            body["seed"] = request.seed.into();
        }
    }
    if let Some(schema) = &request.schema {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": { "name": "answer", "schema": schema, "strict": true },
        });
    }
    body
}

/// Never with `temperature` or `top_p`: this version of the API refuses
/// them, whatever the model.
fn anthropic(settings: &Settings, request: &Request) -> Value {
    let mut body = json!({
        "model": settings.model,
        "max_tokens": request.most.saturating_add(THINKING),
        "system": short(request.system, request.most),
        "messages": turns(request.said),
    });
    let mut output = json!({});
    if !settings.effort.is_empty() {
        output["effort"] = settings.effort.as_str().into();
    }
    if let Some(schema) = &request.schema {
        output["format"] = json!({ "type": "json_schema", "schema": schema });
    }
    if output != json!({}) {
        body["output_config"] = output;
    }
    body
}

/// Why there is no text: for the script, and for the server's log. The log's
/// has more in it, and neither has what was sent.
#[derive(Debug, PartialEq, Eq)]
pub struct Failed {
    pub script: &'static str,
    pub log: String,
}

fn failed<T>(script: &'static str, log: impl Into<String>) -> Result<T, Failed> {
    Err(Failed {
        script,
        log: log.into(),
    })
}

pub fn answer(kind: Kind, answer: &Answer) -> Result<Said, Failed> {
    let value: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    if !(200..=299).contains(&answer.status) {
        let status = answer.status;
        // Both name the kind of error in `error.type`. The message can have
        // a player's words in it.
        let name = value["error"]["type"].as_str().unwrap_or_default();
        let name = name.get(..60).unwrap_or(name);
        let script = match status {
            429 | 503 | 529 => "GenerateTextAsync: too many requests, try again later",
            _ => "GenerateTextAsync: the text couldn't be written",
        };
        return failed(script, format!("it answered {status} {name}"));
    }
    let model = value["model"].as_str().unwrap_or_default().to_owned();
    let (text, stop) = match kind {
        Kind::OpenAi => {
            let choice = &value["choices"][0];
            if choice["message"]["refusal"].is_string() {
                return failed(REFUSED, "the model refused");
            }
            let text = choice["message"]["content"].as_str().unwrap_or_default();
            (text.to_owned(), choice["finish_reason"].as_str())
        }
        Kind::Anthropic => {
            let blocks = value["content"].as_array();
            let text = (blocks.into_iter().flatten())
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect::<String>();
            (text, value["stop_reason"].as_str())
        }
    };
    match stop {
        Some("refusal" | "content_filter") => failed(REFUSED, "the model refused"),
        // What there is of it doesn't follow the schema.
        Some("schema_enforcement_failed") => failed(
            "GenerateTextAsync: the answer doesn't follow the JsonSchema, try again",
            "the answer didn't follow the schema",
        ),
        _ if text.trim().is_empty() => failed(
            "GenerateTextAsync: the model wrote nothing",
            format!("an empty answer ({})", stop.unwrap_or("no reason given")),
        ),
        _ => Ok(Said { text, model }),
    }
}

const REFUSED: &str = "GenerateTextAsync: the model wouldn't answer that";

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(provider: &str, url: &str) -> Settings {
        Settings {
            provider: provider.into(),
            model: "a-model".into(),
            url: url.into(),
            ..Settings::default()
        }
    }

    fn sent(settings: &Settings) -> (Call, Value) {
        let said = [
            (By::Player, "hi".to_owned()),
            (By::Model, "Hello!".to_owned()),
            (By::Player, "who are you?".to_owned()),
        ];
        let request = Request {
            system: "Be a troll.",
            said: &said,
            schema: Some(json!({ "type": "object" })),
            most: 100,
            temperature: 0.7,
            top: 0.9,
            seed: 3,
        };
        let call = call(settings, Some("hunter2"), &request).unwrap();
        let body = serde_json::from_str(call.body.as_deref().unwrap()).unwrap();
        (call, body)
    }

    fn header<'a>(call: &'a Call, name: &str) -> Option<&'a str> {
        let mut all = call.headers.iter();
        all.find(|h| h.0 == name).map(|h| h.1.as_str())
    }

    #[test]
    fn openai_and_its_copies_are_asked_their_way() {
        let (call, body) = sent(&settings("openai", ""));
        assert_eq!(call.url, "https://api.openai.com/v1/chat/completions");
        assert_eq!(header(&call, "authorization"), Some("Bearer hunter2"));
        assert!(body["max_completion_tokens"].as_u64() > Some(100));
        assert!(
            body.get("temperature").is_none(),
            "not every model takes it"
        );
        assert_eq!(body["messages"].as_array().unwrap().len(), 4);
        assert_eq!(body["response_format"]["type"], "json_schema");

        let mut own = settings("openai", "http://localhost:11434/v1/");
        own.sampling = true;
        let (call, body) = sent(&own);
        assert_eq!(call.url, "http://localhost:11434/v1/chat/completions");
        assert_eq!(
            (&body["max_tokens"], &body["seed"]),
            (&json!(100), &json!(3))
        );
        assert_eq!(body["messages"][0]["content"], "Be a troll.");
    }

    #[test]
    fn anthropic_is_asked_its_way() {
        let mut settings = settings("anthropic", "");
        settings.sampling = true;
        settings.effort = "low".into();
        let (call, body) = sent(&settings);
        assert_eq!(call.url, "https://api.anthropic.com/v1/messages");
        assert_eq!(header(&call, "x-api-key"), Some("hunter2"));
        assert_eq!(header(&call, "anthropic-version"), Some(ANTHROPIC_VERSION));
        assert!(body["max_tokens"].as_u64() > Some(100));
        assert!(body["system"].as_str().unwrap().starts_with("Be a troll."));
        assert_eq!(body["messages"].as_array().unwrap().len(), 3);
        assert_eq!(body["output_config"]["effort"], "low");
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        assert!(body.get("temperature").is_none() && body.get("top_p").is_none());
    }

    fn read(kind: Kind, status: u16, body: Value) -> Result<String, Failed> {
        let body = body.to_string().into_bytes();
        answer(kind, &Answer { status, body }).map(|said| said.text)
    }

    #[test]
    fn answers_are_read_and_failures_dont_repeat_what_was_said() {
        let good = json!({ "model": "m", "choices": [{
            "message": { "content": "Hi!" }, "finish_reason": "length" }] });
        assert_eq!(read(Kind::OpenAi, 200, good).unwrap(), "Hi!");
        let no = json!({ "choices": [{ "message": { "refusal": "No.", "content": null } }] });
        assert_eq!(read(Kind::OpenAi, 200, no).unwrap_err().script, REFUSED);

        let thought = json!({ "stop_reason": "end_turn", "content": [
            { "type": "thinking", "thinking": "Hmm" },
            { "type": "text", "text": "Hi " }, { "type": "text", "text": "there" }] });
        assert_eq!(read(Kind::Anthropic, 200, thought).unwrap(), "Hi there");
        for stop in ["refusal", "schema_enforcement_failed", "max_tokens"] {
            let empty = json!({ "stop_reason": stop, "content": [] });
            assert!(read(Kind::Anthropic, 200, empty).is_err(), "{stop}");
        }
        let error = json!({ "error": { "type": "rate_limit_error", "message": "secret words" } });
        let failed = read(Kind::Anthropic, 429, error).unwrap_err();
        assert!(failed.script.contains("too many requests"));
        assert_eq!(failed.log, "it answered 429 rate_limit_error");
        assert!(read(Kind::OpenAi, 200, json!("odd")).is_err());
    }
}
