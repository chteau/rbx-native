//! The client's opening messages on the replication lane (channel 4, lane 1),
//! each built from the join script:
//!
//! | id | what |
//! |---|---|
//! | `0xa8` | session-crypto hello, from the `ClientTicket` |
//! | `0x90` | protocol sync: synced flag names, the player JSON, a 20-byte digest |
//! | `0x92` | place verification nonce |
//! | `0x8a` | submit ticket |
//! | `0x8f` | preferred spawn name (empty) |

use crate::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{Map, Value};

pub fn put_varint(v: &mut Vec<u8>, mut x: u64) {
    loop {
        let b = (x & 0x7f) as u8;
        x >>= 7;
        if x == 0 {
            v.push(b);
            return;
        }
        v.push(b | 0x80);
    }
}

pub fn get_varint(b: &[u8], o: &mut usize) -> Option<u64> {
    let (mut v, mut s) = (0u64, 0);
    loop {
        let x = *b.get(*o)?;
        *o += 1;
        v |= ((x & 0x7f) as u64) << s;
        if x & 0x80 == 0 {
            return Some(v);
        }
        s += 7;
        if s > 63 {
            return None;
        }
    }
}

pub fn put_varstr(v: &mut Vec<u8>, s: &[u8]) {
    put_varint(v, s.len() as u64);
    v.extend_from_slice(s);
}

fn zigzag(x: i64) -> u64 {
    ((x << 1) ^ (x >> 63)) as u64
}

/// The session-crypto hello. The `ClientTicket` is five `;`-separated fields;
/// the third and fourth are base64 key material, the last the suite byte.
pub fn hello(client_ticket: &str) -> Result<Vec<u8>> {
    let f: Vec<&str> = client_ticket.split(';').collect();
    if f.len() < 5 {
        return Err("ClientTicket has fewer than five fields".into());
    }
    let suite: u8 = f[4]
        .parse()
        .map_err(|_| "ClientTicket suite is not a number")?;
    let (a, b) = (
        B64.decode(f[2]).map_err(|e| e.to_string())?,
        B64.decode(f[3]).map_err(|e| e.to_string())?,
    );
    let (la, lb) = (
        u8::try_from(a.len()).map_err(|_| "hello field too long")?,
        u8::try_from(b.len()).map_err(|_| "hello field too long")?,
    );
    let mut m = vec![0xa8, suite, la];
    m.extend_from_slice(&a);
    m.push(lb);
    m.extend_from_slice(&b);
    Ok(m)
}

/// `0x92`: `random` in both halves, the low one masked with a per-build
/// constant, as a zigzag varint.
pub fn place_verification(random: u32, build_mask: u32) -> Vec<u8> {
    let combined = ((random as u64) << 32) | (random ^ build_mask) as u64;
    let mut m = vec![0x92];
    put_varint(&mut m, zigzag(combined as i64));
    m
}

pub const PREFERRED_SPAWN: [u8; 2] = [0x8f, 0x00];

/// The player JSON of `0x90`, in the key order Studio writes it.
pub fn player_json(s: &Value) -> String {
    let g = |k: &str| s.get(k).cloned().unwrap_or(Value::Null);
    let under13 = g("IsUnknownOrUnder13");
    let age_checked = match g("AgeChecked") {
        Value::Number(n) => Value::String(n.to_string()),
        Value::String(x) => Value::String(x),
        _ => Value::String("0".into()),
    };
    let mut m = Map::new();
    for (k, v) in [
        ("AccountAge", g("AccountAge")),
        ("UserId", g("UserId")),
        ("CharacterAppearanceId", g("characterAppearanceId")),
        ("IsTeleportedIn", false.into()),
        ("UserName", g("UserName")),
        ("CharacterAppearance", g("CharacterAppearance")),
        ("PrivateServerID", g("PrivateServerID")),
        ("IsUnknownOrUnder13", under13.clone()),
        ("IsUnder13", under13),
        (
            "WhoCanWhisperChatWithMeInExperiences",
            g("WhoCanWhisperChatWithMeInExperiences"),
        ),
        ("SuperSafeChat", g("SuperSafeChat")),
        ("MembershipType", g("MembershipType")),
        ("GameChatType", g("GameChatType")),
        ("HasRobloxSubscription", g("HasRobloxSubscription")),
        ("AgeChecked", age_checked),
        ("DomainUserId", g("DomainUserId")),
        ("UserIdMode", g("UserIdMode")),
        ("ServerClaimedTime", g("ServerClaimedTime")),
        ("CountryRegionCode", g("CountryCode")),
        ("DisplayName", g("DisplayName")),
        ("HasVerifiedBadge", g("HasVerifiedBadge")),
        ("VerifiedAMP", g("VerifiedAMP")),
        ("APIsecurityToken", g("APIsecurityToken")),
    ] {
        m.insert(k.into(), v);
    }
    Value::Object(m).to_string()
}

/// `0x90` from its three parts: everything before the JSON (header and flag
/// names), the player JSON, and the per-build bytes after it.
pub fn protocol_sync(head: &[u8], s: &Value, tail: &[u8]) -> Vec<u8> {
    let mut m = head.to_vec();
    put_varstr(&mut m, player_json(s).as_bytes());
    m.extend_from_slice(tail);
    m
}

/// `0x8a`: the user id, the ticket, a per-build block, the matchmaker's
/// `SessionId` JSON (compacted) and a 4-byte tail.
pub fn submit_ticket(s: &Value, middle: &[u8], tail: &[u8; 4]) -> Result<Vec<u8>> {
    let uid = s["UserId"].as_i64().ok_or("no UserId")?;
    let ticket = s["ClientTicket"].as_str().ok_or("no ClientTicket")?;
    let sid: Value = serde_json::from_str(s["SessionId"].as_str().ok_or("no SessionId")?)
        .map_err(|e| e.to_string())?;
    let mut m = vec![0x8a];
    put_varint(&mut m, zigzag(uid));
    put_varstr(&mut m, ticket.as_bytes());
    m.extend_from_slice(middle);
    put_varstr(&mut m, sid.to_string().as_bytes());
    m.extend_from_slice(tail);
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_round_trip() {
        let mut v = vec![];
        put_varint(&mut v, 510);
        assert_eq!(v, [0xfe, 0x03]);
        let mut o = 0;
        assert_eq!(get_varint(&v, &mut o), Some(510));
        assert_eq!(place_verification(1, 0)[0], 0x92);
    }

    #[test]
    fn hello_layout() {
        let t = format!("a;b;{};{};17", B64.encode([1u8; 3]), B64.encode([2u8; 2]));
        assert_eq!(hello(&t).unwrap(), [0xa8, 17, 3, 1, 1, 1, 2, 2, 2]);
        assert!(hello("a;b").is_err());
    }

    #[test]
    fn ticket_compacts_session_json() {
        let s = serde_json::json!({"UserId": 5, "ClientTicket": "t", "SessionId": "{ \"A\": 1 }"});
        let m = submit_ticket(&s, &[9], &[0; 4]).unwrap();
        assert_eq!(&m[..4], &[0x8a, 10, 1, b't']);
        assert_eq!(&m[m.len() - 11..m.len() - 4], br#"{"A":1}"#);
    }

    /// Rebuilds the captured messages from the captured join reply. Needs the
    /// private capture (`RBX_TC_CAPTURE_DIR` holding `joinreply.json` and
    /// `relay.txt`), so it only runs when that is set.
    #[test]
    fn matches_a_real_studio_capture() {
        let Ok(dir) = std::env::var("RBX_TC_CAPTURE_DIR") else {
            return;
        };
        let reply: Value = serde_json::from_str(
            &std::fs::read_to_string(format!("{dir}/joinreply.json")).unwrap(),
        )
        .unwrap();
        let s = match &reply["settings"] {
            Value::String(x) => serde_json::from_str(x).unwrap(),
            v => v.clone(),
        };
        let log = std::fs::read_to_string(format!("{dir}/relay.txt")).unwrap();
        let msg = |id: u8| -> Vec<u8> {
            log.lines()
                .filter(|l| l.contains("C>S MSG 4 [0, 0, 0, 1]"))
                .filter_map(|l| {
                    let h = l.rsplit(' ').next()?;
                    let b: Vec<u8> = (0..h.len() / 2)
                        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
                        .collect();
                    (b[0] == id).then_some(b)
                })
                .next()
                .unwrap()
        };
        assert_eq!(
            hello(s["ClientTicket"].as_str().unwrap()).unwrap(),
            msg(0xa8)
        );
        // A JSON object's start, the varint just before it, and where the
        // length that varint gives ends the JSON.
        let json = |m: &[u8], key: &[u8]| -> (usize, usize) {
            let j = m.windows(key.len()).position(|w| w == key).unwrap();
            let found: Vec<_> = (1..=3)
                .filter_map(|k| {
                    let mut p = j - k;
                    let n = get_varint(m, &mut p)? as usize;
                    let end = j + n;
                    (p == j
                        && end <= m.len()
                        && serde_json::from_slice::<Value>(&m[j..end]).is_ok())
                    .then_some((j - k, end))
                })
                .collect();
            assert_eq!(found.len(), 1, "length prefix");
            found[0]
        };
        let sync = msg(0x90);
        let (head_end, json_end) = json(&sync, b"{\"AccountAge");
        let (head, tail) = (&sync[..head_end], &sync[json_end..]);
        assert_eq!(protocol_sync(head, &s, tail), sync, "0x90 differs");
        let t = msg(0x8a);
        let ticket_end = {
            let mut p = 1;
            get_varint(&t, &mut p).unwrap();
            let n = get_varint(&t, &mut p).unwrap() as usize;
            p + n
        };
        let (mid_end, sid_end) = json(&t, b"{\"SessionId");
        let mid = &t[ticket_end..mid_end];
        let ticket_tail: [u8; 4] = t[sid_end..].try_into().unwrap();
        assert_eq!(
            submit_ticket(&s, mid, &ticket_tail).unwrap(),
            t,
            "0x8a differs"
        );
        let mask = {
            let z = get_varint(&msg(0x92), &mut 1).unwrap();
            let v = (z >> 1) ^ (z & 1).wrapping_neg();
            ((v >> 32) ^ v) as u32
        };
        // The capture's build is one we have, value for value.
        assert!(
            crate::session::BUILDS.iter().any(|b| b.sync_head == head
                && b.sync_tail == tail
                && b.ticket_mid == mid
                && b.ticket_tail == ticket_tail
                && b.mask == mask),
            "no Build matches this capture"
        );
    }
}
