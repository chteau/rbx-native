//! The socket, set up the same way at both ends.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use iroh::endpoint::{presets, IdleTimeout, PortmapperConfig, QuicTransportConfig, VarInt};
use iroh::{Endpoint, RelayMode, RelayUrl};

use crate::hello::ALPN;
use crate::{Identity, Reason, Relay};

/// Nothing heard for this long and the other end is gone.
const SILENCE: Duration = Duration::from_secs(12);
/// Often enough to keep a home router's hole open.
const KEEP_ALIVE: Duration = Duration::from_secs(3);
/// How long a relay gets to answer before going on without.
const RELAY_WAIT: Duration = Duration::from_secs(5);

fn relays(relay: &Relay) -> Result<RelayMode, Reason> {
    Ok(match relay {
        Relay::None => RelayMode::Disabled,
        Relay::Testing => RelayMode::Default,
        Relay::Own(urls) => {
            let urls: Result<Vec<RelayUrl>, _> = urls.iter().map(|url| url.parse()).collect();
            RelayMode::custom(urls.map_err(|_| Reason::NoNetwork)?)
        }
    })
}

fn transport() -> QuicTransportConfig {
    let silence = IdleTimeout::try_from(SILENCE).ok();
    QuicTransportConfig::builder()
        .max_idle_timeout(silence)
        .keep_alive_interval(KEEP_ALIVE)
        // One stream each way is the whole protocol.
        .max_concurrent_bidi_streams(VarInt::from_u32(1))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .datagram_receive_buffer_size(Some(256 * 1024))
        .datagram_send_buffer_size(256 * 1024)
        .build()
}

/// Opens the socket: on `port` for a host (0 for any), which also asks the
/// router to let players in.
pub(crate) async fn open(
    identity: &Identity,
    relay: &Relay,
    host: Option<u16>,
) -> Result<Endpoint, Reason> {
    if !rbx_net::multiplayer_allowed() {
        return Err(Reason::NotAllowed);
    }
    let port = host.unwrap_or(0);
    let set_up = |v6: bool| {
        let mut builder = Endpoint::builder(presets::Minimal)
            .secret_key(identity.0.clone())
            .relay_mode(relays(relay)?)
            .transport_config(transport())
            .clear_ip_transports()
            .bind_addr((Ipv4Addr::UNSPECIFIED, port))
            .map_err(|_| Reason::NoNetwork)?;
        if v6 {
            builder = (builder.bind_addr((Ipv6Addr::UNSPECIFIED, port)))
                .map_err(|_| Reason::NoNetwork)?;
        }
        Ok::<_, Reason>(match host {
            Some(_) => builder.alpns(vec![ALPN.to_vec()]),
            None => builder.portmapper_config(PortmapperConfig::Disabled),
        })
    };
    // A machine with IPv6 switched off still plays.
    let endpoint = match set_up(true)?.bind().await {
        Ok(endpoint) => endpoint,
        Err(_) => (set_up(false)?.bind().await).map_err(|_| Reason::NoNetwork)?,
    };
    if *relay != Relay::None {
        let _ = tokio::time::timeout(RELAY_WAIT, endpoint.online()).await;
    }
    Ok(endpoint)
}

/// The network thread's own.
pub(crate) fn runtime() -> Result<tokio::runtime::Runtime, Reason> {
    (tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build())
    .map_err(|_| Reason::NoNetwork)
}
