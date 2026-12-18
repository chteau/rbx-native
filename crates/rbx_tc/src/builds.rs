//! What the Team Create server checks that changes with each Roblox client
//! build: the ClientHello capability block, the synced flag list and digest
//! in `0x90`, the key string in `0x8a` and the `0x92` mask. None of it can be
//! worked out from public data (see `docs/research/team-create/README.md`),
//! so it lives in `builds.json`: compiled in, and fetched from the
//! repository's `dev` branch at join time, so a new Studio release only
//! needs an entry there, not an app release.

use crate::{handshake::put_varstr, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// Where the editor looks for entries newer than the ones it was built with.
pub const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/chteau/rbx-native/dev/crates/rbx_tc/builds.json";
/// Points the join at another manifest: a URL or a file path.
pub const URL_ENV: &str = "RBX_TC_BUILDS_URL";
const COMPILED: &str = include_str!("../builds.json");
const CACHE_FILE: &str = "team-create-builds.json";
const FETCH_TIMEOUT: Duration = Duration::from_secs(4);

/// The protocol version `0x90` and `0x8a` both carry. Same on every build
/// seen so far; a capture with another one is refused, not guessed at.
const PROTOCOL: [u8; 4] = 36u32.to_le_bytes();
const SYNC_PREFIX: [u8; 8] = [
    0x90,
    0x01,
    PROTOCOL[0],
    PROTOCOL[1],
    PROTOCOL[2],
    PROTOCOL[3],
    0x03,
    0x0e,
];
const PLATFORM: &[u8] = b"Win32";
const TICKET_END: [u8; 2] = [0x01, 0x3f];
pub const TICKET_TAIL: [u8; 4] = [0, 0, 0, 0x40];

/// One Studio release's values.
#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    /// The Studio release they were captured from, `0.<minor>`.
    pub version: String,
    /// The synced flag names `0x90` lists, in Studio's order.
    pub flags: Vec<String>,
    /// `0x90` after the player JSON (20 bytes on 0.749, 24 on 0.750).
    pub sync_tail: Vec<u8>,
    /// The `<40 hex>!<32 hex>.` string in `0x8a`.
    pub key: String,
    /// `0x92` mask.
    pub mask: u32,
    /// The ClientHello's `0xff02` block; its first 8 bytes are also `0xff00`.
    pub hello: [u8; 58],
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn unhex(s: &str) -> Result<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return Err(format!("odd-length hex `{s}`"));
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

impl Build {
    /// `0x90` before the player JSON: header, flag count, flag names.
    pub fn sync_head(&self) -> Vec<u8> {
        let mut m = SYNC_PREFIX.to_vec();
        m.extend_from_slice(&(self.flags.len() as u16).to_le_bytes());
        for f in &self.flags {
            m.push(f.len() as u8);
            m.extend_from_slice(f.as_bytes());
        }
        m
    }

    /// `0x8a` between the ticket and the session JSON.
    pub fn ticket_mid(&self) -> Vec<u8> {
        let mut m = PROTOCOL.to_vec();
        put_varstr(&mut m, self.key.as_bytes());
        put_varstr(&mut m, PLATFORM);
        m.extend_from_slice(&TICKET_END);
        m
    }

    pub fn caps(&self) -> &[u8] {
        &self.hello[..8]
    }

    /// Reads one `builds.json` entry, checking it rebuilds into messages.
    pub fn from_entry(v: &Value) -> Result<Build> {
        let s = |k: &str| v[k].as_str().ok_or(format!("entry without `{k}`"));
        let version = s("version")?.to_string();
        release(&version).ok_or(format!("bad release `{version}`"))?;
        let flags = v["flags"]
            .as_array()
            .ok_or("entry without `flags`")?
            .iter()
            .map(|f| match f.as_str() {
                Some(f) if !f.is_empty() && f.len() < 128 => Ok(f.to_string()),
                _ => Err(format!("bad flag {f}")),
            })
            .collect::<Result<Vec<_>>>()?;
        let key = s("key")?.to_string();
        if key.len() >= 128 {
            return Err("key too long".into());
        }
        let hello = unhex(s("hello")?)?
            .try_into()
            .map_err(|_| "`hello` is not 58 bytes")?;
        Ok(Build {
            version,
            flags,
            sync_tail: unhex(s("sync_tail")?)?,
            key,
            mask: u32::from_str_radix(s("mask")?, 16).map_err(|e| e.to_string())?,
            hello,
        })
    }

    /// The `builds.json` entry for these values.
    pub fn entry(&self) -> Value {
        json!({
            "version": self.version,
            "flags": self.flags,
            "sync_tail": hex(&self.sync_tail),
            "key": self.key,
            "mask": format!("{:08x}", self.mask),
            "hello": hex(&self.hello),
        })
    }

    /// Splits a real Studio's opening messages (`0x90`, `0x8a`, `0x92`) and
    /// ClientHello block into a build. Fails if a message's framing isn't
    /// the one every build so far had, since then code has to change too.
    pub fn from_messages(
        version: &str,
        sync: &[u8],
        ticket: &[u8],
        verification: &[u8],
        hello: [u8; 58],
    ) -> Result<Build> {
        let (head_end, json_end) = json_bounds(sync, b"{\"AccountAge")?;
        let head = &sync[..head_end];
        let names = head
            .strip_prefix(&SYNC_PREFIX[..])
            .ok_or("0x90 header changed")?;
        let (count, mut rest) = names.split_at_checked(2).ok_or("0x90 too short")?;
        let mut flags = vec![];
        while let Some((&n, r)) = rest.split_first() {
            let (name, r) = r.split_at_checked(n as usize).ok_or("0x90 flag cut off")?;
            flags.push(String::from_utf8(name.to_vec()).map_err(|e| e.to_string())?);
            rest = r;
        }
        if u16::from_le_bytes([count[0], count[1]]) as usize != flags.len() {
            return Err("0x90 flag count doesn't match its names".into());
        }

        let mut p = 1;
        crate::handshake::get_varint(ticket, &mut p).ok_or("0x8a too short")?;
        let n = crate::handshake::get_varint(ticket, &mut p).ok_or("0x8a too short")? as usize;
        let (mid_end, sid_end) = json_bounds(ticket, b"{\"SessionId")?;
        let mid = ticket.get(p + n..mid_end).ok_or("0x8a too short")?;
        if ticket[sid_end..] != TICKET_TAIL {
            return Err("0x8a tail changed".into());
        }
        let mut o = PROTOCOL.len();
        let key_len =
            crate::handshake::get_varint(mid, &mut o).ok_or("0x8a block too short")? as usize;
        let key = mid.get(o..o + key_len).ok_or("0x8a key cut off")?;

        let z = crate::handshake::get_varint(verification, &mut 1).ok_or("0x92 too short")?;
        let v = (z >> 1) ^ (z & 1).wrapping_neg();
        let build = Build {
            version: version.to_string(),
            flags,
            sync_tail: sync[json_end..].to_vec(),
            key: String::from_utf8(key.to_vec()).map_err(|e| e.to_string())?,
            mask: ((v >> 32) ^ v) as u32,
            hello,
        };
        if build.sync_head() != head || build.ticket_mid() != mid {
            return Err("0x90 or 0x8a doesn't rebuild from its parts; the framing changed".into());
        }
        Ok(build)
    }
}

/// Where the JSON object starting with `key` begins (after its varint
/// length) and ends, by the length that varint gives. Exactly one of the
/// one-to-three-byte varints in front of it must give valid JSON.
pub fn json_bounds(m: &[u8], key: &[u8]) -> Result<(usize, usize)> {
    let j = m
        .windows(key.len())
        .position(|w| w == key)
        .ok_or("no JSON in message")?;
    let found: Vec<_> = (1..=3.min(j))
        .filter_map(|k| {
            let mut p = j - k;
            let end = j + crate::handshake::get_varint(m, &mut p)? as usize;
            (p == j && end <= m.len() && serde_json::from_slice::<Value>(&m[j..end]).is_ok())
                .then_some((j - k, end))
        })
        .collect();
    match found[..] {
        [one] => Ok(one),
        _ => Err("JSON length prefix is ambiguous".into()),
    }
}

/// `0.749.0.7491426` (or `0.749`) as `(0, 749)`.
fn release(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// Every build there are values for, oldest first, never empty.
#[derive(Clone, Debug)]
pub struct Builds(Vec<Build>);

fn parse(text: &str) -> Result<Vec<Build>> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    v["builds"]
        .as_array()
        .ok_or("no `builds` list")?
        .iter()
        .map(Build::from_entry)
        .collect()
}

fn fetch(url: &str) -> Result<String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        let path = url.strip_prefix("file://").unwrap_or(url);
        return std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(FETCH_TIMEOUT))
        .build()
        .into();
    agent
        .get(url)
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(1 << 20).read_to_string())
        .map_err(|e| format!("{url}: {e}"))
}

impl Builds {
    /// The values this binary was built with.
    pub fn compiled() -> Builds {
        Builds::from(parse(COMPILED).expect("builds.json"))
    }

    fn from(mut list: Vec<Build>) -> Builds {
        list.sort_by_key(|b| release(&b.version));
        list.dedup_by(|b, a| release(&a.version) == release(&b.version));
        Builds(list)
    }

    /// The compiled values plus the published manifest's (`URL_ENV`, else
    /// [`MANIFEST_URL`]), the published ones winning for a release both
    /// have. A good fetch is saved to `cache` and used whenever the next one
    /// fails or `online` is false; a local manifest is read even offline.
    pub fn load(cache: Option<&Path>, online: bool) -> Builds {
        let url = std::env::var(URL_ENV).unwrap_or_else(|_| MANIFEST_URL.into());
        let cache = cache.map(|d| d.join(CACHE_FILE));
        let remote = (online || !url.starts_with("http"))
            .then(|| fetch(&url).and_then(|t| Ok((parse(&t)?, t))));
        let published = match remote {
            Some(Ok((list, text))) => {
                if let Some(path) = &cache {
                    let _ = path.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(path, text);
                }
                list
            }
            other => {
                if let Some(Err(e)) = other {
                    eprintln!("team create: handshake manifest: {e}");
                }
                cache
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .and_then(|t| parse(&t).ok())
                    .unwrap_or_default()
            }
        };
        let mut list = published;
        list.extend(Builds::compiled().0);
        Builds::from(list)
    }

    pub fn newest(&self) -> &Build {
        &self.0[self.0.len() - 1]
    }

    pub fn get(&self, version: &str) -> Option<&Build> {
        self.0
            .iter()
            .find(|b| release(&b.version) == release(version))
    }

    pub fn all(&self) -> &[Build] {
        &self.0
    }

    /// The values to join with while live Studio is `live` (its release
    /// number, `0.749.0.7491426`, from clientsettings): that release's if
    /// known, else the newest (a newer release often still takes them).
    pub fn for_live(&self, live: Option<&str>) -> &Build {
        live.and_then(|v| self.get(v))
            .unwrap_or_else(|| self.newest())
    }

    /// What to join with, in order: [`Self::for_live`], then the newest
    /// values if those are different, for when the server refuses the first.
    pub fn attempts(&self, live: Option<&str>) -> Vec<Build> {
        let first = self.for_live(live);
        let mut v = vec![first.clone()];
        if self.newest() != first {
            v.push(self.newest().clone());
        }
        v
    }

    /// Whether Studio release `live` is newer than every build known here.
    pub fn newer_than_known(&self, live: &str) -> bool {
        let newest = release(&self.newest().version);
        release(live).is_some_and(|v| Some(v) > newest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(b: &[u8]) -> String {
        hex(ring::digest::digest(&ring::digest::SHA256, b).as_ref())
    }

    /// The manifest rebuilds byte for byte the values PR #553 joined the
    /// live server with (hashes of its `builds/<ver>/*.bin` and the hello
    /// blocks from `transport.rs`).
    #[test]
    fn manifest_entries_are_the_values_verified_live() {
        let b = Builds::compiled();
        for (v, head, tail, mid, hello) in [
            (
                "0.749",
                "466159a5f258d1ed420a2729e2fb9e086c257e751519b7e2077cf94a5f25ff6b",
                "d5bbc5d8fee7da22886d9a19c7158c0e9ccc9e946b89d9d57e989f58287eb6c8",
                "d60cce0902804460048b7a0ba3709511792b86f51744e695ade6ca4dd4db381f",
                "06280e96d980400cfb35c4edfb3d42750d73d17dbf58bd591b1c36882f67a1b6",
            ),
            (
                "0.750",
                "cffe11de1433bd4dbfb7e9125c1c646342d31578a0dce1a4de03c4d2cb92eb70",
                "aeb351106bcdfc187163ef8d201bd00544debf40b60f1bea35e0b9988ad436f3",
                "13e69104bc31727d8bdcd7842ee22b7ef7304cc8a246e833a9293d5b9646b9e2",
                "0103762c1d5089f30d6c895125116705fe8818678fd696c8cd7a57c6517a28f3",
            ),
        ] {
            let b = b.get(v).unwrap();
            assert_eq!(sha(&b.sync_head()), head, "{v} 0x90 head");
            assert_eq!(sha(&b.sync_tail), tail, "{v} 0x90 tail");
            assert_eq!(sha(&b.ticket_mid()), mid, "{v} 0x8a block");
            assert_eq!(sha(&b.hello), hello, "{v} hello");
        }
        assert_eq!(b.get("0.749").unwrap().mask, 0x263d_fb6f);
        assert_eq!(b.get("0.750").unwrap().mask, 0x0b6c_0838);
    }

    #[test]
    fn entries_round_trip() {
        for b in Builds::compiled().all() {
            assert_eq!(&Build::from_entry(&b.entry()).unwrap(), b);
        }
        let mut e = Builds::compiled().newest().entry();
        e["hello"] = "00".into();
        assert!(Build::from_entry(&e).is_err());
    }

    /// Finding from both captures: rows 0..2 of the digest after the player
    /// JSON are the md5 half of the `0x8a` key, transposed as a 4x4 byte
    /// matrix. Row 3 and the last 4 bytes don't follow from anything public.
    #[test]
    fn the_sync_digest_shares_bytes_with_the_key() {
        for v in ["0.749", "0.750"] {
            let b = Builds::compiled().get(v).unwrap().clone();
            let md5 = unhex(&b.key[41..73]).unwrap();
            let d = &b.sync_tail[b.sync_tail.len() - 20..];
            for r in 0..3 {
                for c in 0..4 {
                    assert_eq!(d[4 * r + c], md5[4 * c + r], "{v} row {r} col {c}");
                }
            }
        }
    }

    #[test]
    fn a_known_release_gets_its_own_values_and_others_the_newest() {
        let b = Builds::compiled();
        assert_eq!(b.for_live(Some("0.749.0.7491426")).version, "0.749");
        assert_eq!(b.for_live(Some("0.750.0.7502041")).version, "0.750");
        assert_eq!(b.for_live(Some("0.751.0.7511587")).version, "0.751");
        assert_eq!(b.for_live(Some("0.752.0.1")), b.newest());
        assert_eq!(b.for_live(None), b.newest());
        assert_eq!(b.attempts(Some("0.752.0.1")).len(), 1);
        let a = b.attempts(Some("0.749.0.7491426"));
        assert_eq!(
            (a[0].version.as_str(), a[1].version.as_str()),
            ("0.749", "0.751")
        );
    }

    #[test]
    fn only_a_release_past_the_newest_build_is_newer() {
        let b = Builds::compiled();
        assert!(b.newer_than_known("0.752.0.7521234"));
        assert!(b.newer_than_known("1.0.0.0"));
        assert!(!b.newer_than_known("0.751.0.7511587"));
        assert!(!b.newer_than_known("0.750.0.7502041"));
        assert!(!b.newer_than_known("0.749.0.7491426"));
        assert!(!b.newer_than_known("0.748.1.2"));
        assert!(!b.newer_than_known("garbage"));
    }

    /// A published entry for a new release joins the compiled ones and a
    /// published fix replaces the compiled values of its release; with the
    /// manifest gone, the cached copy still counts, and garbage is ignored.
    #[test]
    fn published_entries_merge_and_are_cached() {
        let dir = std::env::temp_dir().join(format!("rbx-tc-builds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut next = Builds::compiled().newest().clone();
        next.version = "0.752".into();
        next.mask = 1;
        let mut fix = Builds::compiled().get("0.749").unwrap().clone();
        fix.mask = 2;
        let manifest = dir.join("builds.json");
        std::fs::write(
            &manifest,
            json!({ "builds": [fix.entry(), next.entry()] }).to_string(),
        )
        .unwrap();
        let cache = dir.join("cache");
        let load = |url: &Path| {
            // Only this test sets the variable.
            std::env::set_var(URL_ENV, url);
            let b = Builds::load(Some(&cache), false);
            std::env::remove_var(URL_ENV);
            b
        };
        let b = load(&manifest);
        assert_eq!(b.newest(), &next);
        assert_eq!(b.get("0.749").unwrap().mask, 2);
        assert_eq!(b.get("0.750"), Builds::compiled().get("0.750"));
        assert!(b.newer_than_known("0.753.0.1") && !b.newer_than_known("0.752.0.1"));

        let b = load(&dir.join("gone.json"));
        assert_eq!(b.newest(), &next, "cached copy");
        std::fs::write(&manifest, "not json").unwrap();
        std::fs::remove_dir_all(&cache).unwrap();
        let b = load(&manifest);
        assert_eq!(b.newest(), Builds::compiled().newest());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
