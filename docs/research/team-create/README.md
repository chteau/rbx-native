# Team Create: the wire protocol, as verified (native client in `crates/rbx_tc`)

Everything here was seen on the wire between a real Studio 0.749 and a real
CloudEdit server, through a plaintext relay (`crates/rbx_tc/examples/relay.rs`
plus the gamejoin proxy in `rbx-native-targets/tools/tc-capture/`), and
replayed with our own client. Control plane (REST) is in
`crates/rbx_cloud/src/team_create.rs`.

## Join (gamejoin)

`POST gamejoin.roblox.com/v1/team-create {"placeId", "gameJoinAttemptId"}`
with the web session and **Studio's User-Agent** (unknown agents get a 500).
`status` 0/1 = starting (poll, about 0.5 s), 2 = ready. The reply's `settings`
is the join script: `MachineAddress`, `NetStackPort`, `NetStackTokenValue`
(16 bytes, the RUPP token), `NetStackConfig` (URL-encoded JSON: `pubKey`,
`port`, `caps`, `certHashes`), `UdmuxEndpoints`, `ClientTicket`, `SessionId`,
`UserId` and the player fields. `matchmaker.rs`, `joinscript.rs`.

## TLS / QUIC

- ClientHello: TLS 1.3 only, cipher suites `0x1302`, `0x1303`; ALPN
  `rbx-rtcio`; SNI is the RCC IP; group x25519; QUIC v1, 1200-byte datagrams.
- **Raw public key** (RFC 7250): Studio offers `server_certificate_type =
  [RawPublicKey]`; the server key is the ed25519 key in `NetStackConfig.pubKey`.
  `certHashes` is only the X.509 fallback for clients that do not ask for RPK.
- Two private extensions: `0xff00` (8 bytes, capability bits, little-endian
  u64) and `0xff02` (58 bytes: the same 8 bytes, then fixed fields). The values
  are per Roblox build (`transport::BUILD_0_749`). **Without them the server
  gives a downgraded session** (`0x93` reply, no schema, then
  `ApplicationClose 0x100_00000106`). rustls cannot send them, hence
  `vendor/rustls`.
- RUPP framing (UDMUX header) in `rupp.rs`, with a server flavour for tests
  and the relay.

## Opening, client to server (channel 4, lane 1)

`a8` session-crypto hello (rebuilt byte for byte from `ClientTicket`), `90`
protocol sync (flag-name list, player JSON, 20-byte digest), `92` place
verification, `8a` submit ticket (user id, ticket, per-build block, compacted
`SessionId` JSON, 4-byte tail), `8f 00`. Control lane messages: `00 00`, then
`02 <app> <u32 BE channel> <u32 BE wire>` to open unreliable channels.
`handshake.rs` rebuilds these; its capture test needs `RBX_TC_CAPTURE_DIR`.

## Server to client

`a9` is an LZ4-block wrapper (varint uncompressed length, then the block).
Then `93` (protocol sync reply), `97` (network schema, zstd), `83` (ID_DATA
items). The item layouts still have to be derived from the relay corpus
(`rbx-native-targets/tc-corpus/relay.txt`, private; it includes a Part
create/change/attribute/destroy trace).

## Still to build

Schema (`97`) and item decoders, the `rbx_dom` model, outgoing edits,
presence, drafts, save. Per-build constants (`BUILD_0_749`, the `90`/`8a`
blocks, the `92` mask) change with each Studio release: re-capture with
`tools/tc-capture`.
