//! Roblox's web APIs (develop, games, groups, ...) called as the signed-in
//! user, each reply reduced to its body or a `Refused` error. Signing and
//! the CSRF dance are [`crate::session`]'s.

use crate::error::CloudError;
use crate::heartbeats::SessionCookie;
use crate::session::sign;

pub(crate) const DEVELOP: &str = "https://develop.roblox.com";

pub(crate) enum Method<'a> {
    Get,
    Patch(&'a serde_json::Value),
    Post(&'a serde_json::Value),
    /// A POST with no body.
    Touch,
    Delete,
    /// A DELETE carrying a JSON body.
    DeleteJson(&'a serde_json::Value),
    /// A multipart POST of one image, as the website's upload forms send it.
    Image(&'a Image<'a>),
    /// A multipart PATCH of plain text fields, as the Creator Hub's
    /// pass and product forms send them.
    Form(&'a [(&'a str, String)]),
}

/// `fields` as a `multipart/form-data` body between `boundary` lines.
pub(crate) fn form(fields: &[(&str, String)], boundary: &str) -> Vec<u8> {
    let mut body = String::new();
    for (name, value) in fields {
        body.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        ));
    }
    body.push_str(&format!("--{boundary}--\r\n"));
    body.into_bytes()
}

/// One file part of a multipart upload.
pub(crate) struct Image<'a> {
    /// The form field Roblox reads the file from.
    pub(crate) field: &'a str,
    pub(crate) bytes: &'a [u8],
}

impl Image<'_> {
    /// PNG or JPEG by the bytes' signature; anything else goes as PNG and
    /// Roblox's answer says what is wrong with it.
    fn content_type(&self) -> &'static str {
        if self.bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg"
        } else {
            "image/png"
        }
    }

    pub(crate) fn multipart(&self, boundary: &str) -> Vec<u8> {
        let (kind, ext) = match self.content_type() {
            "image/jpeg" => ("image/jpeg", "jpg"),
            _ => ("image/png", "png"),
        };
        let mut body = Vec::with_capacity(self.bytes.len() + 256);
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"image.{ext}\"\r\n\
                 Content-Type: {kind}\r\n\r\n",
                self.field
            )
            .as_bytes(),
        );
        body.extend_from_slice(self.bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        body
    }
}

pub(crate) fn agent() -> ureq::Agent {
    rbx_net::config()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .build()
        .into()
}

/// Sends `method` to `url` (plus `query`, encoded) signed with `cookie` and
/// hands back a 2xx reply's body. Anything else is `Refused`, with Roblox's
/// own message when the body has one. The signing, the CSRF retry and the
/// expiry report are [`crate::session`]'s.
pub(crate) fn send(
    cookie: &SessionCookie,
    method: Method,
    url: &str,
    query: &[(&str, &str)],
) -> Result<Vec<u8>, CloudError> {
    let agent = agent();
    let mut retried = false;
    loop {
        let sent = crate::session::token(cookie);
        let mut response = match method {
            Method::Get => sign(cookie, &sent, url, agent.get(url))?
                .query_pairs(query.iter().copied())
                .call(),
            Method::Patch(body) => sign(cookie, &sent, url, agent.patch(url))?
                .query_pairs(query.iter().copied())
                .send_json(body),
            Method::Post(body) => sign(cookie, &sent, url, agent.post(url))?
                .query_pairs(query.iter().copied())
                .send_json(body),
            Method::Touch => sign(cookie, &sent, url, agent.post(url))?
                .query_pairs(query.iter().copied())
                .send_empty(),
            Method::Delete => sign(cookie, &sent, url, agent.delete(url))?
                .query_pairs(query.iter().copied())
                .call(),
            Method::DeleteJson(body) => {
                sign(cookie, &sent, url, agent.delete(url).force_send_body())?
                    .query_pairs(query.iter().copied())
                    .send_json(body)
            }
            Method::Image(image) => {
                let boundary = crate::create_asset::boundary(image.bytes);
                sign(cookie, &sent, url, agent.post(url))?
                    .query_pairs(query.iter().copied())
                    .header(
                        "Content-Type",
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .send(&image.multipart(&boundary)[..])
            }
            Method::Form(fields) => {
                let body = fields
                    .iter()
                    .map(|(_, v)| v.as_bytes())
                    .collect::<Vec<_>>()
                    .concat();
                let boundary = crate::create_asset::boundary(&body);
                sign(cookie, &sent, url, agent.patch(url))?
                    .query_pairs(query.iter().copied())
                    .header(
                        "Content-Type",
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .send(&form(fields, &boundary)[..])
            }
        }
        .map_err(|err| CloudError::Transport(err.to_string()))?;
        let status = response.status().as_u16();
        let again = crate::session::after(cookie, &sent, status, response.headers());
        let body = response.body_mut().read_to_vec().unwrap_or_default();
        if (200..300).contains(&status) {
            return Ok(body);
        }
        if again && !retried {
            retried = true;
            continue;
        }
        let what = url.split('?').next().unwrap_or(url);
        let message = serde_json::from_slice(&body)
            .ok()
            .as_ref()
            .and_then(crate::assets::complaint)
            .unwrap_or_else(|| format!("HTTP {status} from {what}"));
        return Err(CloudError::Refused { status, message });
    }
}

/// A loopback server for the web calls' tests.
#[cfg(test)]
pub(crate) mod serve {
    use std::io::{Read, Write};

    /// Answers one request per reply (`status`, extra headers, body), each
    /// on its own connection, handing back every request it was sent.
    pub(crate) fn serve(
        replies: Vec<(u16, &'static str, &'static str)>,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, headers, body) in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut seen = Vec::new();
                let mut buf = [0u8; 4096];
                while !request_done(&seen) {
                    let read = stream.read(&mut buf).unwrap();
                    seen.extend_from_slice(&buf[..read]);
                }
                let reply = format!(
                    "HTTP/1.1 {status} X\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(reply.as_bytes()).unwrap();
                requests.push(String::from_utf8_lossy(&seen).into_owned());
            }
            requests
        });
        (root, served)
    }

    /// Whether `seen` holds the whole head and as much body as it announced,
    /// or the last chunk of one sent in chunks (an upload's form), which
    /// can come in after the head.
    fn request_done(seen: &[u8]) -> bool {
        let text = String::from_utf8_lossy(seen);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return false;
        };
        if head
            .to_lowercase()
            .contains("\r\ntransfer-encoding: chunked")
        {
            return body.ends_with("0\r\n\r\n");
        }
        let length = head
            .lines()
            .find_map(|line| {
                line.to_lowercase()
                    .strip_prefix("content-length:")
                    .map(|n| n.trim().parse().unwrap_or(0))
            })
            .unwrap_or(0);
        body.len() >= length
    }
}
