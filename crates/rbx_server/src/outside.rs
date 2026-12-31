//! Asking the web something: the companies players log in with, and the one
//! that writes text. Behind a trait, so tests ask a made-up one.

use std::time::Duration;

use ureq::http::Request;

/// What to send. Not `Debug`: there are secrets in it.
pub struct Call {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    /// `POST` with it, `GET` without.
    pub body: Option<String>,
    /// The longest answer that is read, in bytes.
    pub most: u64,
}

pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait Outside: Send + Sync {
    /// The error is fit for the log: it never has what was sent in it.
    fn call(&self, call: Call) -> Result<Answer, String>;
}

/// The real one. Not `rbx_net`'s agent, which looks whether Roblox can be
/// reached when anything else can't and refuses everything if not: a game
/// server has nothing to do with either.
pub struct Internet(ureq::Agent);

impl Internet {
    pub fn new(timeout: Duration) -> Internet {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            // An answer from somewhere else isn't theirs, and a key must not
            // follow it there.
            .max_redirects(0)
            .timeout_global(Some(timeout))
            .user_agent("rbxserver");
        Internet(config.build().into())
    }
}

impl Outside for Internet {
    fn call(&self, call: Call) -> Result<Answer, String> {
        let mut request = Request::builder()
            .method(if call.body.is_some() { "POST" } else { "GET" })
            .uri(call.url.as_str());
        for (name, value) in &call.headers {
            request = request.header(*name, value.as_str());
        }
        let broken = |_| "the request can't be made: look for odd characters in the settings";
        let sent = match call.body {
            Some(body) => self.0.run(request.body(body).map_err(broken)?),
            None => self.0.run(request.body(()).map_err(broken)?),
        };
        let mut answer = sent.map_err(|why| why.to_string())?;
        let status = answer.status().as_u16();
        let body = answer.body_mut().with_config().limit(call.most);
        Ok(Answer {
            status,
            body: body.read_to_vec().map_err(|why| why.to_string())?,
        })
    }
}

/// `pairs` as a form's body, or what follows a link's `?`.
pub fn form(pairs: &[(&str, &str)]) -> String {
    let escaped = |text: &str| {
        let mut out = String::with_capacity(text.len());
        for byte in text.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    out.push(byte as char);
                }
                _ => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    };
    let pairs = pairs.iter();
    let written = pairs.map(|(name, value)| format!("{name}={}", escaped(value)));
    written.collect::<Vec<_>>().join("&")
}

/// The value of `name` in `text`, written as [`form`] does or with `+` for
/// spaces. Twice the same name is nobody's honest link: then there is none.
pub fn field(text: &str, name: &str) -> Option<String> {
    let mut found = text.split('&').filter_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then_some(value)
    });
    let value = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let mut out = Vec::with_capacity(value.len());
    let mut bytes = value.bytes();
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'+' => b' ',
            b'%' => {
                let high = char::from(bytes.next()?).to_digit(16)?;
                let low = char::from(bytes.next()?).to_digit(16)?;
                (high * 16 + low) as u8
            }
            byte => byte,
        });
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_read_back_whatever_is_in_them() {
        let odd = "a b&c=d/\u{e9}+%";
        let text = form(&[("one", odd), ("two", "2")]);
        assert_eq!(field(&text, "one").as_deref(), Some(odd));
        assert_eq!(field(&text, "two").as_deref(), Some("2"));
        assert_eq!(field(&text, "three"), None);
        assert_eq!(field("a=1&a=2", "a"), None, "which one is meant?");
        assert_eq!(field("a=%4", "a"), None);
        assert_eq!(field("a=%zz", "a"), None);
        assert_eq!(field("a=b+c", "a").as_deref(), Some("b c"));
    }
}
