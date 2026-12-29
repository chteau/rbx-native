//! An invite: who the host is (their key) and where they might be reached.
//! One line of letters and digits to paste in a chat, or by hand
//! `key@address:port` for a server with a name.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::str::FromStr;

use iroh::{EndpointAddr, PublicKey, RelayUrl};

use crate::Reason;

/// What every invite starts with, the version in it.
const START: &str = "play1";
/// Places to look for one host.
const MOST: usize = 12;
const LONGEST: usize = 2000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub(crate) host: PublicKey,
    pub(crate) addresses: Vec<SocketAddr>,
    /// `name:port`, looked up when joining.
    pub(crate) names: Vec<String>,
    pub(crate) relays: Vec<RelayUrl>,
}

impl Ticket {
    pub(crate) fn of(address: &EndpointAddr) -> Ticket {
        Ticket {
            host: address.id,
            addresses: address.ip_addrs().copied().take(MOST).collect(),
            names: Vec::new(),
            relays: address.relay_urls().take(MOST).cloned().collect(),
        }
    }

    /// The same invite with another place to look, tried like the rest.
    #[must_use]
    pub fn with_address(mut self, address: SocketAddr) -> Ticket {
        if !self.addresses.contains(&address) {
            self.addresses.insert(0, address);
        }
        self
    }

    /// The host's key alone: what a guest checks it reached.
    pub fn host(&self) -> String {
        base32(self.host.as_bytes())
    }
}

/// Crockford's alphabet: nothing in it is mistaken for something else.
const LETTERS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

pub(crate) fn base32(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 8 / 5 + 1);
    let (mut held, mut bits) = (0u32, 0);
    for byte in bytes {
        held = held << 8 | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(LETTERS[(held >> bits & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(LETTERS[(held << (5 - bits) & 31) as usize] as char);
    }
    out
}

fn from_base32(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let (mut held, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let c = match c.to_ascii_lowercase() {
            b'o' => b'0',
            b'i' | b'l' => b'1',
            c => c,
        };
        let value = LETTERS.iter().position(|l| *l == c)?;
        held = held << 5 | value as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    Some(out)
}

/// Two bytes that catch a letter lost in copying.
fn check(bytes: &[u8]) -> [u8; 2] {
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    [digest.as_ref()[0], digest.as_ref()[1]]
}

impl fmt::Display for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut bytes = self.host.as_bytes().to_vec();
        let addresses = &self.addresses[..self.addresses.len().min(MOST)];
        bytes.push(addresses.len() as u8);
        for address in addresses {
            match address.ip() {
                IpAddr::V4(ip) => {
                    bytes.push(4);
                    bytes.extend(ip.octets());
                }
                IpAddr::V6(ip) => {
                    bytes.push(6);
                    bytes.extend(ip.octets());
                }
            }
            bytes.extend(address.port().to_be_bytes());
        }
        let texts = (self.relays.iter().map(|relay| (b'r', relay.to_string())))
            .chain(self.names.iter().map(|name| (b'n', name.clone())))
            .filter(|(_, text)| text.len() < 256)
            .take(MOST);
        for (kind, text) in texts {
            bytes.push(kind);
            bytes.push(text.len() as u8);
            bytes.extend(text.as_bytes());
        }
        bytes.extend(check(&bytes));
        write!(f, "{START}{}", base32(&bytes))
    }
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
}

fn read(text: &str) -> Option<Ticket> {
    let bytes = from_base32(text)?;
    let (body, sum) = bytes.split_at_checked(bytes.len().checked_sub(2)?)?;
    if check(body) != sum {
        return None;
    }
    let mut body = Bytes(body);
    let host = PublicKey::from_bytes(&body.array()?).ok()?;
    let count = body.array::<1>()?[0];
    if usize::from(count) > MOST {
        return None;
    }
    let mut addresses = Vec::new();
    for _ in 0..count {
        let ip = match body.array::<1>()?[0] {
            4 => IpAddr::V4(Ipv4Addr::from(body.array::<4>()?)),
            6 => IpAddr::V6(Ipv6Addr::from(body.array::<16>()?)),
            _ => return None,
        };
        addresses.push(SocketAddr::new(ip, u16::from_be_bytes(body.array()?)));
    }
    let (mut relays, mut names) = (Vec::new(), Vec::new());
    while !body.0.is_empty() {
        let [kind, length] = body.array()?;
        let text = std::str::from_utf8(body.take(length.into())?).ok()?;
        match kind {
            b'r' => relays.push(text.parse().ok()?),
            b'n' => names.push(text.to_owned()),
            _ => return None,
        }
    }
    Some(Ticket {
        host,
        addresses,
        names,
        relays,
    })
}

/// `key@host:port`, with more `host:port` after commas.
fn read_address(text: &str) -> Option<Ticket> {
    let (key, places) = text.split_once('@')?;
    let host: [u8; 32] = from_base32(key.trim())?.try_into().ok()?;
    let mut ticket = Ticket {
        host: PublicKey::from_bytes(&host).ok()?,
        addresses: Vec::new(),
        names: Vec::new(),
        relays: Vec::new(),
    };
    for place in places.split(',').map(str::trim).take(MOST) {
        match place.parse::<SocketAddr>() {
            Ok(address) => ticket.addresses.push(address),
            Err(_) => {
                let (name, port) = place.rsplit_once(':')?;
                port.parse::<u16>().ok()?;
                let letter = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
                if name.is_empty() || !name.chars().all(letter) {
                    return None;
                }
                ticket.names.push(place.to_owned());
            }
        }
    }
    Some(ticket)
}

impl FromStr for Ticket {
    type Err = Reason;

    /// Either form, whatever spaces and line breaks a chat put in it.
    fn from_str(text: &str) -> Result<Ticket, Reason> {
        if text.len() > LONGEST {
            return Err(Reason::BadInvite);
        }
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let start = text.get(..START.len());
        match start.filter(|start| start.eq_ignore_ascii_case(START)) {
            Some(_) => read(&text[START.len()..]),
            None => read_address(&text),
        }
        .ok_or(Reason::BadInvite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Identity;

    fn ticket() -> Ticket {
        Ticket {
            host: Identity::fleeting().0.public(),
            addresses: vec![
                "192.168.1.20:7777".parse().unwrap(),
                "[2001:db8::1]:7777".parse().unwrap(),
            ],
            names: vec!["play.example.com:7777".into()],
            relays: vec!["https://relay.example.com/".parse().unwrap()],
        }
    }

    #[test]
    fn an_invite_reads_back_however_a_chat_mangled_it() {
        let ticket = ticket();
        let text = ticket.to_string();
        assert_eq!(text.parse::<Ticket>().unwrap(), ticket);
        let shouted = format!(" {}\n{} ", text[..30].to_uppercase(), &text[30..]);
        assert_eq!(shouted.parse::<Ticket>().unwrap(), ticket);
    }

    #[test]
    fn a_wrong_letter_or_nonsense_is_no_invite() {
        let text = ticket().to_string();
        let mut wrong = text.clone().into_bytes();
        wrong[20] = if wrong[20] == b'x' { b'y' } else { b'x' };
        let wrong = String::from_utf8(wrong).unwrap();
        for bad in [
            wrong.as_str(),
            &text[..text.len() - 3],
            "",
            "play1",
            "hello",
            "a@b",
            "\u{e9}@x:1",
        ] {
            assert_eq!(bad.parse::<Ticket>(), Err(Reason::BadInvite), "{bad}");
        }
        assert!("9".repeat(5000).parse::<Ticket>().is_err());
    }

    #[test]
    fn a_server_with_a_name_can_be_typed() {
        let key = ticket().host();
        let read: Ticket = format!("{key}@play.example.com:7777, 10.0.0.5:7000")
            .parse()
            .unwrap();
        assert_eq!(read.names, ["play.example.com:7777"]);
        assert_eq!(read.addresses, ["10.0.0.5:7000".parse().unwrap()]);
        assert_eq!(read.host(), key);
    }
}
