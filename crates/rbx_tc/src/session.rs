//! A live Team Create connection: join, QUIC, the opening handshake, and a
//! reader task that turns the server's stream into decoded items.

use crate::{
    handshake as h,
    items::{Decoder, Item},
    joinscript::QuicTarget,
    matchmaker, rtcio,
    transport::{self, Profile},
    Result,
};
use std::{sync::Arc, time::Duration};
use tokio::sync::{mpsc, Mutex};

/// Everything the server checks that changes with the Roblox client build.
/// Re-capture from a real Studio session when a new build breaks the join
/// (see `docs/research/team-create/README.md`).
pub struct Build {
    /// The Studio release these were captured from, `0.<minor>`.
    pub version: &'static str,
    pub profile: Profile,
    /// `0x90` before the player JSON: header and flag names.
    pub sync_head: &'static [u8],
    /// `0x90` after the player JSON (20 bytes in 0.749, 24 in 0.750).
    pub sync_tail: &'static [u8],
    /// `0x8a` between the ticket and the session JSON.
    pub ticket_mid: &'static [u8],
    pub ticket_tail: [u8; 4],
    /// `0x92` mask.
    pub mask: u32,
}

pub static BUILD_0_749: Build = Build {
    version: "0.749",
    profile: transport::BUILD_0_749,
    sync_head: include_bytes!("builds/0.749/sync_head.bin"),
    sync_tail: include_bytes!("builds/0.749/sync_tail.bin"),
    ticket_mid: include_bytes!("builds/0.749/ticket_mid.bin"),
    ticket_tail: [0, 0, 0, 0x40],
    mask: 0x263d_fb6f,
};

pub static BUILD_0_750: Build = Build {
    version: "0.750",
    profile: transport::BUILD_0_750,
    sync_head: include_bytes!("builds/0.750/sync_head.bin"),
    sync_tail: include_bytes!("builds/0.750/sync_tail.bin"),
    ticket_mid: include_bytes!("builds/0.750/ticket_mid.bin"),
    ticket_tail: [0, 0, 0, 0x40],
    mask: 0x0b6c_0838,
};

/// Every build we have values for, oldest first.
pub static BUILDS: &[&Build] = &[&BUILD_0_749, &BUILD_0_750];

/// The values to join with while live Studio is `live` (its release number,
/// `0.749.0.7491426`, from clientsettings): that release's if we have them,
/// else the newest we have (a newer release often still takes them).
pub fn build_for(live: Option<&str>) -> &'static Build {
    live.and_then(|v| {
        BUILDS
            .iter()
            .copied()
            .find(|b| release(b.version) == release(v))
    })
    .unwrap_or_else(|| BUILDS[BUILDS.len() - 1])
}

/// Whether Studio release `live` is newer than every build we have values for.
pub fn newer_than_known(live: &str) -> bool {
    let newest = release(BUILDS[BUILDS.len() - 1].version);
    release(live).is_some_and(|v| Some(v) > newest)
}

/// `0.749.0.7491426` (or `0.749`) as `(0, 749)`.
fn release(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// The server's close codes (low 16 bits of the application close code).
pub const CLOSE_EARLIER_SESSION: u64 = 0x101;
pub const CLOSE_HANDSHAKE: u64 = 0x106;
pub const CLOSE_OTHER_STUDIO: u64 = 0x114;

/// Why a session ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Close {
    /// The server's close code, when it closed the connection itself.
    pub code: Option<u64>,
    /// It ended after gamejoin answered but before the schema arrived: the
    /// opening handshake did not go through.
    pub during_handshake: bool,
    pub why: String,
}

impl Close {
    fn other(why: impl Into<String>, during_handshake: bool) -> Close {
        Close {
            code: None,
            during_handshake,
            why: why.into(),
        }
    }

    /// Ended because this account has (or had) another Team Create session
    /// in the place: real Studio, or this client's previous join.
    pub fn same_account(&self) -> bool {
        matches!(self.code, Some(CLOSE_EARLIER_SESSION | CLOSE_OTHER_STUDIO))
    }
}

impl std::fmt::Display for Close {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

#[derive(Debug)]
pub enum Event {
    /// The replication schema arrived (once per connection).
    Schema(Arc<crate::schema::Schema>),
    Items(Vec<Item>),
    /// A message that did not decode; the session keeps running.
    Undecoded(String),
    Closed(Close),
}

pub struct Session {
    conn: quinn::Connection,
    _endpoint: quinn::Endpoint,
    lane: Arc<Mutex<quinn::SendStream>>,
    pub events: mpsc::UnboundedReceiver<Event>,
}

/// A readable reason for a connection that ended.
pub fn describe_close(e: &quinn::ConnectionError) -> String {
    if let Some(code) = close_code(e) {
        return match code {
            CLOSE_EARLIER_SESSION => "the server still has an earlier session for this account; try again in a moment".into(),
            0x104 => "the server dropped the session after an edit it did not accept".into(),
            CLOSE_HANDSHAKE => "the server refused this build's handshake; Roblox may have updated Studio, so RbxNative needs an update".into(),
            CLOSE_OTHER_STUDIO => "this account joined the place from another Studio".into(),
            other => format!("the server closed the session (code {other:#x})"),
        };
    }
    e.to_string()
}

fn close_code(e: &quinn::ConnectionError) -> Option<u64> {
    match e {
        quinn::ConnectionError::ApplicationClosed(c) => Some(u64::from(c.error_code) & 0xffff),
        _ => None,
    }
}

fn attempt_id() -> String {
    let n = format!(
        "{:032x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    format!(
        "{}-{}-{}-{}-{}",
        &n[..8],
        &n[8..12],
        &n[12..16],
        &n[16..20],
        &n[20..]
    )
}

impl Session {
    /// Joins `place_id`'s Team Create server with a `.ROBLOSECURITY` cookie.
    pub async fn join(
        cookie: &str,
        place_id: u64,
        build: &'static Build,
    ) -> std::result::Result<Session, Close> {
        let (cookie, attempt) = (cookie.to_string(), attempt_id());
        let settings = tokio::task::spawn_blocking(move || {
            matchmaker::join(&cookie, place_id, &attempt, Duration::from_secs(90))
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r)
        .map_err(|e| Close::other(e, false))?;
        Self::open(&settings, build)
            .await
            .map_err(|e| Close::other(e, true))
    }

    /// The QUIC connection and opening handshake for a join script.
    async fn open(settings: &str, build: &'static Build) -> Result<Session> {
        let s: serde_json::Value = serde_json::from_str(settings).map_err(|e| e.to_string())?;
        let target = QuicTarget::parse(settings)?;
        let (endpoint, conn) = transport::connect(&target, &build.profile).await?;

        let ctrl = |c: u8| [0x02, c];
        let _ = ctrl;
        let mut main = rtcio::open_lane(&conn, rtcio::CH_REPLICATION, [0, 0, 0, 0]).await?;
        let _ = &mut main;
        let mut lane = rtcio::open_lane(&conn, rtcio::CH_REPLICATION, [0, 0, 0, 1]).await?;
        let exp = std::env::var("RBX_TC_EXP").unwrap_or_default();
        let mut mid = build.ticket_mid.to_vec();
        if exp.contains('t') {
            for (i, b) in mid.iter_mut().enumerate().skip(5).take(74) {
                if *b != b'!' && *b != b'.' {
                    *b = b"0123456789abcdef"[(i * 7 + std::process::id() as usize) % 16];
                }
            }
        }
        let random = std::process::id() ^ 0x1234_5678;
        let mask = if exp.contains('m') { 0 } else { build.mask };
        for m in [
            h::hello(s["ClientTicket"].as_str().ok_or("no ClientTicket")?)?,
            h::protocol_sync(build.sync_head, &s, build.sync_tail),
            h::place_verification(random, mask),
            h::submit_ticket(&s, &mid, &build.ticket_tail)?,
            h::PREFERRED_SPAWN.to_vec(),
        ] {
            rtcio::send(&mut lane, &m).await?;
        }
        let mut keep = vec![main];
        for tag in [2u32, 4, 7, 8, 9, 10] {
            keep.push(rtcio::open_lane(&conn, rtcio::CH_REPLICATION, tag.to_be_bytes()).await?);
        }
        let mut c4 = rtcio::open_lane(&conn, rtcio::CH_REPLICATION, rtcio::TAG_CTRL).await?;
        rtcio::send(&mut c4, &[0, 0]).await?;
        for (a, b) in [(3u32, 2u32), (5, 4), (6, 6), (0xb, 8)] {
            let mut m = vec![0x02, 0x04];
            m.extend_from_slice(&a.to_be_bytes());
            m.extend_from_slice(&b.to_be_bytes());
            rtcio::send(&mut c4, &m).await?;
        }
        let mut c0 = rtcio::open_lane(&conn, 0, rtcio::TAG_CTRL).await?;
        rtcio::send(&mut c0, &[0, 0]).await?;
        for tag in [12u32, 13] {
            keep.push(rtcio::open_lane(&conn, rtcio::CH_REPLICATION, tag.to_be_bytes()).await?);
        }
        keep.extend([c4, c0]);

        let lane = Arc::new(Mutex::new(lane));
        let (tx, events) = mpsc::unbounded_channel();

        // The 100 ms keepalive Studio sends (an ISR timestamp item).
        let (l, t) = (lane.clone(), tx.clone());
        tokio::spawn(async move {
            let _keep = keep;
            let mut tick = tokio::time::interval(Duration::from_millis(100));
            loop {
                tick.tick().await;
                if rtcio::send(&mut *l.lock().await, &[0x83, 0x23, 0, 0, 0, 0, 0])
                    .await
                    .is_err()
                {
                    let _ = t.send(Event::Closed(Close::other("keepalive write failed", false)));
                    return;
                }
            }
        });

        if let Some(dir) = std::env::var_os("RBX_TC_DUMP") {
            let dc = conn.clone();
            tokio::spawn(async move {
                let mut n = 0usize;
                while let Ok(d) = dc.read_datagram().await {
                    let _ =
                        std::fs::write(std::path::Path::new(&dir).join(format!("d{n:05}.bin")), &d);
                    n += 1;
                }
            });
        }
        let c = conn.clone();
        let schema_seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = schema_seen.clone();
        tokio::spawn(async move {
            let mut dec = Decoder::default();
            let mut told_schema = false;
            let (items_tx, mut items_rx) = mpsc::unbounded_channel::<Vec<u8>>();
            let tx2 = tx.clone();
            tokio::spawn(async move {
                while let Some(m) = items_rx.recv().await {
                    let r = dec.message(&m);
                    if !told_schema {
                        if let Some(sc) = &dec.schema {
                            told_schema = true;
                            seen.store(true, std::sync::atomic::Ordering::Relaxed);
                            let _ = tx2.send(Event::Schema(Arc::new(sc.clone())));
                        }
                    }
                    match r {
                        Ok(items) if !items.is_empty() => {
                            let _ = tx2.send(Event::Items(items));
                        }
                        Ok(_) => {}
                        Err(e) => {
                            let _ = tx2.send(Event::Undecoded(e));
                        }
                    }
                }
            });
            loop {
                match c.accept_uni().await {
                    Ok(mut r) => {
                        let hdr = rtcio::read_header(&mut r).await;
                        if std::env::var_os("RBX_TC_DEBUG").is_some() {
                            eprintln!("server lane {hdr:?}");
                        }
                        let q = items_tx.clone();
                        tokio::spawn(async move {
                            while let Ok(m) = rtcio::read_msg(&mut r).await {
                                if std::env::var_os("RBX_TC_DEBUG").is_some() && m.len() > 7 {
                                    eprintln!(
                                        "  {hdr:?} msg {:#04x} {} bytes {:02x?}",
                                        m.first().copied().unwrap_or(0),
                                        m.len(),
                                        &m[..m.len().min(40)]
                                    );
                                }
                                if let (Some(dir), Some(0x8d | 0xa5)) =
                                    (std::env::var_os("RBX_TC_DUMP"), m.first().copied())
                                {
                                    static N: std::sync::atomic::AtomicUsize =
                                        std::sync::atomic::AtomicUsize::new(0);
                                    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                    let _ = std::fs::write(
                                        std::path::Path::new(&dir).join(format!("{n:05}.bin")),
                                        &m,
                                    );
                                }
                                if hdr == Some((rtcio::CH_REPLICATION, [0, 0, 0, 1])) {
                                    let _ = q.send(m);
                                }
                            }
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(Event::Closed(Close {
                            code: close_code(&e),
                            during_handshake: !schema_seen
                                .load(std::sync::atomic::Ordering::Relaxed),
                            why: describe_close(&e),
                        }));
                        return;
                    }
                }
            }
        });
        Ok(Session {
            conn,
            _endpoint: endpoint,
            lane,
            events,
        })
    }

    /// Sends one message on the replication lane.
    pub async fn send(&self, msg: &[u8]) -> Result<()> {
        rtcio::send(&mut *self.lane.lock().await, msg).await
    }

    pub fn close(&self) {
        self.conn.close(0u32.into(), b"bye");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_release_gets_its_own_values_and_others_the_newest() {
        assert!(std::ptr::eq(
            build_for(Some("0.749.0.7491426")),
            &BUILD_0_749
        ));
        assert!(std::ptr::eq(
            build_for(Some("0.750.0.7502041")),
            &BUILD_0_750
        ));
        assert!(std::ptr::eq(
            build_for(Some("0.751.0.1")),
            *BUILDS.last().unwrap()
        ));
        assert!(std::ptr::eq(build_for(None), *BUILDS.last().unwrap()));
    }

    #[test]
    fn only_a_release_past_the_newest_build_is_newer() {
        assert!(newer_than_known("0.751.0.7511234"));
        assert!(newer_than_known("1.0.0.0"));
        assert!(!newer_than_known("0.750.0.7502041"));
        assert!(!newer_than_known("0.749.0.7491426"));
        assert!(!newer_than_known("0.748.1.2"));
        assert!(!newer_than_known("garbage"));
    }
}
