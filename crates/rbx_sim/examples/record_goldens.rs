//! Records the conformance goldens from a real Roblox server: the suite
//! goes into a copy of `base.rbxl` with the Play probe, is published over
//! the sandbox place, and the Roblox client joins it so a server starts.
//! The runner's lines come back through the probe; each test's result is
//! written to `conformance/goldens/<Test>.json`.
//!
//! Publishes only to the place given, which must be the sandbox place from
//! the editor's settings (`play_sandbox`). The API key is read from the
//! keyring (or `RBX_API_KEY`) and never printed.
//!
//! ```text
//! cargo run -p rbx_sim --example record_goldens -- \
//!     <universe_id> <place_id> <base.rbxl | bare> <cloudflared> [--roseline]
//!     [--latency MS --slirp4netns PATH]
//! ```
//!
//! `--roseline` joins with Roséline (the macOS client) instead of the
//! client found first, for when Sober can't start. `--latency` (Linux)
//! starts the client behind Play's network simulator with MS of added
//! delay each way, through the `slirp4netns` binary given.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rbx_play::channel::{ChannelServer, DEFAULT_HOLD};
use rbx_play::inject::{self, ProbeConfig};
use rbx_play::launch::{join_uri, ClientProcess, Launcher};
use rbx_play::protocol::{Side, Token, Uplink};
use rbx_play::tunnel::TunnelProvider;
use rbx_sim::conformance::{self, DONE, PASSES, PREFIX};

#[cfg(target_os = "linux")]
#[path = "support/gestures.rs"]
mod gestures;
#[path = "support/tunnel.rs"]
mod tunnel;
use tunnel::wait_for_tunnel;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some([universe, place, base, cloudflared]), rest) = (
        args.get(..4).and_then(|a| <&[String; 4]>::try_from(a).ok()),
        args.get(4..).unwrap_or_default(),
    ) else {
        eprintln!(
            "usage: record_goldens <universe_id> <place_id> <base.rbxl> <cloudflared> [--passes N] [--only A,B] [--roseline] [--latency MS --slirp4netns PATH]"
        );
        std::process::exit(2);
    };
    let flag = |name: &str| {
        rest.iter()
            .position(|a| a == name)
            .and_then(|i| rest.get(i + 1))
    };
    let passes: u32 = flag("--passes").map_or(PASSES, |n| n.parse().expect("passes"));
    let only: Vec<String> = flag("--only")
        .map(|list| list.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    let universe: u64 = universe.parse().expect("universe id");
    let place: u64 = place.parse().expect("place id");
    let started = Instant::now();
    let say = |line: &str| println!("[{:6.1}s] {line}", started.elapsed().as_secs_f64());

    let token = Token::random();
    let session = format!("conformance-{}", std::process::id());
    let channel = ChannelServer::start(token.clone(), DEFAULT_HOLD).expect("channel");
    let tunnel = TunnelProvider::Cloudflared {
        binary: cloudflared.into(),
    }
    .start(channel.port(), Duration::from_secs(30))
    .expect("tunnel");
    say(&format!("tunnel {}", tunnel.public_url));
    wait_for_tunnel(&tunnel.public_url, &token, &say);

    let mut dom = if base == "bare" {
        conformance::bare_place()
    } else {
        rbx_binary::deserialize(&std::fs::read(base).expect("base place"))
            .expect("parse base place")
    };
    conformance::add_to(&mut dom, passes, &only);
    inject::inject(
        &mut dom,
        &ProbeConfig {
            base_url: tunnel.public_url.clone(),
            token: token.as_str().to_owned(),
            session: session.clone(),
            ..Default::default()
        },
    )
    .expect("inject");
    let database = rbx_reflection::ReflectionDatabase::shared();
    let bytes = rbx_binary::serialize_with_defaults(&dom, |class, key| {
        database.stored_default(class, key).cloned()
    })
    .expect("serialize");
    let key = rbx_cloud::ApiKey::from_env_or_config()
        .or_else(rbx_cloud::keyring::stored_api_key)
        .expect("no API key: publishing live still needs RBX_API_KEY");
    // Publishing live needs the key; restarting the servers signs in.
    rbx_cloud::session::install_stored();
    let client = rbx_cloud::Client::signed_in().with_api_key(key);
    let version = client
        .publish_place(universe, place, &bytes, rbx_cloud::PublishMode::Published)
        .expect("publish");
    say(&format!("published version {version}"));
    // A server still running the previous version would never run the suite.
    if let Err(err) = client.restart_servers(universe, true) {
        say(&format!("restart servers: {err}"));
    }

    let launcher = if rest.iter().any(|a| a == "--roseline") {
        Launcher::Roseline
    } else {
        Launcher::detect()
    };
    say(&format!("launching {launcher:?}"));
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut options = rbx_play::launch::ClientOptions::default();
    #[cfg(target_os = "linux")]
    let _shaper = flag("--latency").map(|ms| {
        use rbx_play::netsim::{NetConditions, OneWay};
        let ms: f64 = ms.parse().expect("latency in ms");
        let slirp = flag("--slirp4netns").expect("--latency needs --slirp4netns PATH");
        let mut shaper =
            rbx_play::netsim::Shaper::start(std::path::Path::new(slirp), false).expect("shaper");
        let way = OneWay::new(ms, 0.0, 0.0);
        shaper
            .apply(&NetConditions {
                inbound: way,
                outbound: way,
            })
            .expect("shape");
        options.wrapper = shaper.wrapper();
        say(&format!("client behind {ms} ms each way"));
        shaper
    });
    let game =
        ClientProcess::spawn_with(launcher, &join_uri(place, &session), &options).expect("launch");

    let mut lines = Vec::new();
    let verbose = std::env::var_os("RECORD_VERBOSE").is_some();
    // A pass of the whole suite takes about eight minutes on a live server.
    let budget = Duration::from_secs(600 + 600 * u64::from(passes));
    let deadline = Instant::now() + budget;
    let finished = loop {
        match channel.events().recv_timeout(Duration::from_millis(500)) {
            Ok(Uplink::Log {
                side: Side::Server,
                message,
                ..
            }) => {
                if message.starts_with(PREFIX) || message == DONE || verbose {
                    say(&message);
                }
                #[cfg(target_os = "linux")]
                if let Some(gesture) = message.strip_prefix(conformance::GESTURE) {
                    if let Err(why) = gestures::perform(gesture) {
                        say(&format!("gesture {gesture:?} failed: {why}"));
                    }
                }
                let done = message == DONE;
                lines.push(message);
                if done {
                    break true;
                }
            }
            Ok(Uplink::Hello { place_version, .. }) => {
                say(&format!("server up, place version {place_version}"))
            }
            Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break false,
        }
        if game.exited() {
            say("the client exited");
            break false;
        }
        if Instant::now() > deadline {
            say(&format!(
                "{} minutes without the suite finishing",
                budget.as_secs() / 60
            ));
            break false;
        }
    };
    drop(game);
    drop(tunnel);

    let results: BTreeMap<String, Vec<serde_json::Value>> = conformance::parse(&lines);
    let recorded =
        format!("real Roblox server, place {place} version {version}, joined with {launcher:?}");
    for (_, test) in conformance::selected(&only) {
        let Some(passes) = results.get(test.name) else {
            continue;
        };
        let (result, spread) = conformance::aggregate(passes);
        let mut golden = serde_json::json!({
            "status": "recorded",
            "source": recorded,
            "passes": passes.len(),
            "result": result,
            "spread": spread,
            "raw": passes,
        });
        // Why a test is expected to differ, and which fields are live data,
        // are ours to keep across recordings.
        if let Some(old) = conformance::golden(test.name) {
            for key in ["known_gap", "known_gaps", "volatile"] {
                if let Some(kept) = old.get(key) {
                    golden[key] = kept.clone();
                }
            }
        }
        let path = conformance::goldens_dir().join(format!("{}.json", test.name));
        let text = serde_json::to_string_pretty(&golden).expect("json") + "\n";
        std::fs::write(&path, text).expect("write golden");
        say(&format!("wrote {}", path.display()));
    }
    if !finished {
        std::process::exit(1);
    }
}
