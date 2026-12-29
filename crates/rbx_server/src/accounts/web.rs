//! The server's own small web page: just enough HTTP for a browser to go
//! through a login, and for a person to delete an account. Every size and
//! every wait has an end.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::tls::Current;

const MOST_HEAD: usize = 16 << 10;
const MOST_BODY: usize = 4 << 10;
/// Browsers being answered at once, and from one address.
const MOST_AT_ONCE: usize = 64;
const MOST_FROM_ONE: usize = 8;
/// For all of what a browser sends, and for one read or write.
const PATIENCE: Duration = Duration::from_secs(10);
const STALL: Duration = Duration::from_secs(5);

/// What a browser asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub post: bool,
    /// Without what follows a `?`.
    pub path: String,
    pub query: String,
    /// The `rbxn` cookie.
    pub cookie: String,
    pub body: String,
    pub from: IpAddr,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub kind: &'static str,
    pub body: String,
    /// Where to send the browser.
    pub to: Option<String>,
    /// What to have it remember.
    pub cookie: Option<String>,
}

impl Reply {
    pub fn page(status: u16, body: String) -> Reply {
        Reply {
            status,
            kind: "text/html; charset=utf-8",
            body,
            ..Reply::default()
        }
    }

    fn write(&self, secure: bool) -> String {
        let reason = match self.status {
            200 => "OK",
            302 => "Found",
            400 => "Bad Request",
            404 => "Not Found",
            405 => "Method Not Allowed",
            413 => "Content Too Large",
            429 => "Too Many Requests",
            _ => "Error",
        };
        let mut head = format!(
            "HTTP/1.1 {} {reason}\r\ncontent-length: {}\r\nconnection: close\r\n\
             cache-control: no-store\r\nreferrer-policy: no-referrer\r\n\
             x-content-type-options: nosniff\r\nx-frame-options: DENY\r\n\
             content-security-policy: default-src 'none'; style-src 'self'; \
             form-action 'self'; frame-ancestors 'none'; base-uri 'none'\r\n",
            self.status,
            self.body.len()
        );
        if !self.kind.is_empty() {
            head.push_str(&format!("content-type: {}\r\n", self.kind));
        }
        if let Some(to) = &self.to {
            head.push_str(&format!("location: {to}\r\n"));
        }
        if let Some(cookie) = &self.cookie {
            // Lax: it has to come along when the company sends the browser
            // back.
            let secure = if secure { "; Secure" } else { "" };
            head.push_str(&format!(
                "set-cookie: rbxn={cookie}; Path=/; Max-Age=600; HttpOnly; SameSite=Lax{secure}\r\n"
            ));
        }
        head + "\r\n" + &self.body
    }
}

/// Who answers.
pub trait Pages: Send + Sync + 'static {
    fn answer(&self, asked: &Asked) -> Reply;
}

pub struct Door {
    pub listen: SocketAddr,
    pub certificate: Option<Current>,
    /// A web server in front says who asks (`X-Forwarded-For`).
    pub proxy: bool,
    /// Browsers see it as `https://`.
    pub secure: bool,
}

/// The page, there until this is dropped.
pub struct Open {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub at: SocketAddr,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

type Busy = Arc<Mutex<HashMap<IpAddr, usize>>>;

/// A browser being answered.
struct Place(Busy, IpAddr);

impl Place {
    fn take(busy: &Busy, from: IpAddr, alone: bool) -> Option<Place> {
        let mut all = busy.lock().unwrap_or_else(PoisonError::into_inner);
        let there = all.get(&from).copied().unwrap_or(0);
        let most = if alone { MOST_FROM_ONE } else { MOST_AT_ONCE };
        if there >= most || all.values().sum::<usize>() >= MOST_AT_ONCE {
            return None;
        }
        all.insert(from, there + 1);
        Some(Place(Arc::clone(busy), from))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(there) = all.get_mut(&self.1) {
            *there -= 1;
            if *there == 0 {
                all.remove(&self.1);
            }
        }
    }
}

/// One household has a whole /64 of IPv6 addresses to itself.
fn household(from: IpAddr) -> IpAddr {
    match from {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let s = v6.segments();
                IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        },
        v4 => v4,
    }
}

pub fn open(door: Door, pages: Arc<dyn Pages>) -> io::Result<Open> {
    let listener = TcpListener::bind(door.listen)?;
    listener.set_nonblocking(true)?;
    let at = listener.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let door = Arc::new(door);
    let thread = std::thread::Builder::new()
        .name("accounts page".into())
        .spawn(move || {
            let busy = Busy::default();
            while !stopped.load(Ordering::Relaxed) {
                let Ok((stream, from)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                };
                let Some(place) = Place::take(&busy, household(from.ip()), !door.proxy) else {
                    continue;
                };
                let (door, pages) = (Arc::clone(&door), Arc::clone(&pages));
                // Without a thread for them they are cut off, and may try
                // again.
                let _ = std::thread::Builder::new()
                    .name("accounts browser".into())
                    .spawn(move || {
                        let _place = place;
                        let _ = serve(&door, &*pages, stream, from.ip());
                    });
            }
        })?;
    Ok(Open {
        stop,
        thread: Some(thread),
        at,
    })
}

fn serve(door: &Door, pages: &dyn Pages, stream: TcpStream, from: IpAddr) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(STALL))?;
    stream.set_write_timeout(Some(STALL))?;
    match &door.certificate {
        None => talk(door, pages, stream, from).map(|_| ()),
        Some(certificate) => {
            let tls = rustls::ServerConnection::new(certificate.config());
            let tls = rustls::StreamOwned::new(tls.map_err(io::Error::other)?, stream);
            let mut tls = talk(door, pages, tls, from)?;
            tls.conn.send_close_notify();
            tls.flush()
        }
    }
}

fn talk<S: Read + Write>(
    door: &Door,
    pages: &dyn Pages,
    mut stream: S,
    from: IpAddr,
) -> io::Result<S> {
    let reply = match read(&mut stream, from, door.proxy)? {
        Ok(asked) => pages.answer(&asked),
        Err(status) => Reply::page(status, String::new()),
    };
    stream.write_all(reply.write(door.secure).as_bytes())?;
    stream.flush()?;
    Ok(stream)
}

/// What the browser asks for, or the status that says why not.
fn read(stream: &mut impl Read, from: IpAddr, proxy: bool) -> io::Result<Result<Asked, u16>> {
    let began = Instant::now();
    let mut bytes = Vec::new();
    let mut more = |bytes: &mut Vec<u8>| -> io::Result<()> {
        if began.elapsed() > PATIENCE {
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        let mut part = [0; 2048];
        match stream.read(&mut part)? {
            0 => Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            n => {
                bytes.extend_from_slice(&part[..n]);
                Ok(())
            }
        }
    };
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|four| four == b"\r\n\r\n") {
            break at + 4;
        }
        if bytes.len() > MOST_HEAD {
            return Ok(Err(413));
        }
        more(&mut bytes)?;
    };
    let head = match head(&bytes[..end], from, proxy) {
        Ok(head) => head,
        Err(status) => return Ok(Err(status)),
    };
    let (mut asked, length) = head;
    if length > MOST_BODY {
        return Ok(Err(413));
    }
    while bytes.len() < end + length {
        more(&mut bytes)?;
    }
    match String::from_utf8(bytes[end..end + length].to_vec()) {
        Ok(body) => asked.body = body,
        Err(_) => return Ok(Err(400)),
    }
    Ok(Ok(asked))
}

/// The request in `bytes`, and how long what follows it is.
fn head(bytes: &[u8], from: IpAddr, proxy: bool) -> Result<(Asked, usize), u16> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut headers);
    match request.parse(bytes) {
        Ok(httparse::Status::Complete(_)) => {}
        _ => return Err(400),
    }
    let post = match request.method {
        Some("GET") => false,
        Some("POST") => true,
        _ => return Err(405),
    };
    let target = request.path.unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let named = |name: &'static str| {
        let all = request.headers.iter();
        all.filter(move |h| h.name.eq_ignore_ascii_case(name))
            .filter_map(|h| std::str::from_utf8(h.value).ok())
    };
    // Two servers that count a body differently can be played against each
    // other. Nobody's browser sends these.
    if named("transfer-encoding").next().is_some() {
        return Err(400);
    }
    let mut lengths = named("content-length");
    let length = match (lengths.next(), lengths.next()) {
        (None, _) => 0,
        (Some(length), None) => length.trim().parse::<usize>().map_err(|_| 400u16)?,
        _ => return Err(400),
    };
    let cookie = named("cookie")
        .flat_map(|line| line.split(';'))
        .find_map(|pair| pair.trim().strip_prefix("rbxn="));
    // The last one is what the web server in front saw. Those before are
    // whatever the browser wrote.
    let forwarded = named("x-forwarded-for").next_back();
    let forwarded = forwarded.and_then(|line| line.rsplit(',').next()?.trim().parse().ok());
    let from = forwarded.filter(|_| proxy).unwrap_or(from);
    Ok((
        Asked {
            post,
            path: path.to_owned(),
            query: query.to_owned(),
            cookie: cookie.unwrap_or_default().to_owned(),
            body: String::new(),
            from: household(from),
        },
        length,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    fn asked(text: &str, proxy: bool) -> Result<Asked, u16> {
        read(&mut text.as_bytes(), HOME, proxy).unwrap()
    }

    #[test]
    fn a_browsers_request_is_read_whole() {
        let text = "POST /delete/yes?a=1 HTTP/1.1\r\nHost: x\r\nCookie: other=1; rbxn=abc\r\n\
                    Content-Length: 6\r\nX-Forwarded-For: 9.9.9.9, 10.0.0.7\r\n\r\nword=1 and more";
        let whole = asked(text, false).unwrap();
        assert_eq!(whole.path, "/delete/yes");
        assert_eq!((whole.query.as_str(), whole.post), ("a=1", true));
        assert_eq!(
            (whole.cookie.as_str(), whole.body.as_str()),
            ("abc", "word=1")
        );
        assert_eq!(whole.from, HOME, "anybody can write that header");
        let behind = asked(text, true).unwrap();
        assert_eq!(behind.from.to_string(), "10.0.0.7");
    }

    #[test]
    fn what_no_browser_sends_is_refused() {
        let long = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(MOST_HEAD * 2));
        for (text, status) in [
            ("PUT / HTTP/1.1\r\n\r\n", 405),
            ("nonsense\r\n\r\n", 400),
            ("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", 400),
            (
                "POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n",
                400,
            ),
            ("POST / HTTP/1.1\r\nContent-Length: 99999\r\n\r\n", 413),
            (long.as_str(), 413),
        ] {
            assert_eq!(asked(text, false), Err(status), "{:.40}", text);
        }
        let cut = read(&mut "GET / HTTP/1.1\r\n".as_bytes(), HOME, false);
        assert!(cut.is_err());
    }

    #[test]
    fn neighbours_in_one_ipv6_network_count_as_one() {
        let one: IpAddr = "2001:db8:1:2:3:4:5:6".parse().unwrap();
        let other: IpAddr = "2001:db8:1:2:ffff::1".parse().unwrap();
        assert_eq!(household(one), household(other));
        let mapped: IpAddr = "::ffff:1.2.3.4".parse().unwrap();
        assert_eq!(household(mapped).to_string(), "1.2.3.4");
    }

    #[test]
    fn a_reply_is_for_nobody_elses_page_or_cache() {
        let mut reply = Reply::page(200, "hi".into());
        reply.cookie = Some("abc".into());
        let text = reply.write(true);
        for part in [
            "HTTP/1.1 200 OK\r\n",
            "content-length: 2\r\n",
            "cache-control: no-store\r\n",
            "frame-ancestors 'none'",
            "rbxn=abc; Path=/; Max-Age=600; HttpOnly; SameSite=Lax; Secure\r\n",
            "\r\n\r\nhi",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
    }
}
