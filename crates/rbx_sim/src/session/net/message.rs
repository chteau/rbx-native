//! What a server and a guest say to each other. Each message is one byte
//! for how it's packed, then the kind, then its fields; `VERSION` covers
//! all of it.

use rbx_dom::Ref;
use rbx_lua::server::{Arg, CollisionGroups, Packet};

use super::pose_wire::{read_placed, sound, write_placed};
use super::shelf::Shelf;
use super::wire::{
    pack, read_arg, read_packet, read_ref, read_refs, read_track, unpack, write_arg, write_node,
    write_packet, write_ref, write_refs, write_snap, write_track, Names, Reader,
};
use crate::animation::TrackOp;
use crate::authority::{Inputs, Snapshot, Steer};
use crate::humanoid::wire::{finite, read_character, read_state, write_character, write_state};
use crate::humanoid::State;
use crate::replay::format::{In, Out, R};
use crate::session::{Node, Snap};
use crate::sim::Placed;
use crate::tools::ClientOp;

/// Both ends run the same one or don't play together.
pub const VERSION: u32 = 2;

/// Poses in one datagram: it stays under what any network carries whole.
pub(super) const POSES: usize = 24;

/// The kind of [`News::Shop`] and [`Word::Shop`].
const SHOP: u8 = 9;

/// How a player comes in.
pub(super) struct Welcome {
    pub player: Ref,
    pub name: String,
    /// The server's frame.
    pub frame: u64,
    pub authority: bool,
    /// `game.PlaceId` and `game.GameId`.
    pub place: (i64, i64),
    pub shelf: u64,
    /// The place they teleported from, and `TeleportData`.
    pub arrival: Option<(i64, Option<String>)>,
    /// What a client has before the place arrives (`first_view`), parents
    /// first.
    pub nodes: Vec<Node>,
}

/// One server frame's reliable news for a guest; what is empty costs a byte.
#[derive(Default)]
pub(super) struct Frame {
    pub frame: u64,
    /// `snaps` is the whole place, for one who just joined.
    pub place: bool,
    pub snaps: Vec<Snap>,
    pub stream: Option<StreamLook>,
    /// Parts that came to rest, where they did: a datagram that never came
    /// would leave them wrong for good.
    pub settled: Vec<Placed>,
    pub states: Vec<(Ref, State)>,
    /// With the player who made the track.
    pub tracks: Vec<(Ref, TrackOp)>,
    pub forwarded: Vec<(Ref, String, Vec<Arg>)>,
    /// Parts the guest starts and stops simulating.
    pub owns: Vec<Ref>,
    pub loses: Vec<Ref>,
    pub groups: Option<CollisionGroups>,
    pub renamed: Vec<Ref>,
}

/// See `Down::Stream`.
#[derive(Default)]
pub(super) struct StreamLook {
    pub paused: bool,
    pub wanted: Vec<(Snap, bool)>,
    pub out: Vec<Ref>,
}

/// Server to guest.
pub(super) enum News {
    Frame(Box<Frame>),
    /// Datagrams from here on.
    Poses(u64, Vec<Placed>),
    Packet(Packet),
    Authority(u64, Snapshot),
    /// About the player's purchases, between the server's shop and the
    /// app's (`rbx_player`'s `shop::wire` has what it says).
    Shop(String),
}

/// Guest to server.
pub(super) enum Word {
    Frame(Box<Said>),
    /// Datagrams from here on. Poses at the guest's frame `at`, by which it
    /// had the server's frame `seen`.
    Poses {
        at: u64,
        seen: u64,
        poses: Vec<Placed>,
    },
    Packet(Packet),
    Inputs(u64, Inputs, Vec<Ref>),
    /// See [`News::Shop`].
    Shop(String),
}

/// A guest frame's reliable part.
#[derive(Default)]
pub(super) struct Said {
    pub frame: u64,
    /// The newest server frame it had.
    pub seen: u64,
    pub packets: Vec<Packet>,
    pub states: Vec<(Ref, State)>,
    pub tracks: Vec<TrackOp>,
    pub tools: Vec<ClientOp>,
    /// The seat it drives, with its throttle and steering, when they
    /// changed.
    pub drive: Option<(Ref, [f32; 2])>,
    pub settled: Vec<Placed>,
    /// Parts it moved that aren't its own: where are they?
    pub overruled: Vec<Ref>,
}

impl Said {
    pub(super) fn is_empty(&self) -> bool {
        self.packets.is_empty()
            && self.states.is_empty()
            && self.tracks.is_empty()
            && self.tools.is_empty()
            && self.drive.is_none()
            && self.settled.is_empty()
            && self.overruled.is_empty()
    }
}

impl Frame {
    pub(super) fn is_empty(&self) -> bool {
        !self.place
            && self.snaps.is_empty()
            && self.stream.is_none()
            && self.settled.is_empty()
            && self.states.is_empty()
            && self.tracks.is_empty()
            && self.forwarded.is_empty()
            && self.owns.is_empty()
            && self.loses.is_empty()
            && self.groups.is_none()
            && self.renamed.is_empty()
    }
}

fn write_poses(w: &mut Out, poses: &[Placed], exact: bool) {
    let sound: Vec<&Placed> = poses.iter().filter(|p| sound(p)).collect();
    w.list(&sound, |w, placed| write_placed(w, placed, exact));
}

fn write_states(w: &mut Out, states: &[(Ref, State)]) {
    w.list(states, |w, (humanoid, state)| {
        write_ref(w, *humanoid);
        write_state(w, *state);
    });
}

fn read_states(r: &mut In) -> R<Vec<(Ref, State)>> {
    r.list(|r| Ok((read_ref(r)?, read_state(r)?)))
}

pub(super) fn write_welcome(welcome: &Welcome, shelf: &Shelf) -> Vec<u8> {
    let mut w = Out::default();
    w.u(VERSION.into());
    w.u64(welcome.shelf);
    write_ref(&mut w, welcome.player);
    w.s(&welcome.name);
    w.u(welcome.frame);
    w.b(welcome.authority);
    w.i(welcome.place.0);
    w.i(welcome.place.1);
    w.opt(welcome.arrival.as_ref(), |w, (from, data)| {
        w.i(*from);
        w.opt(data.as_ref(), |w, data| w.s(data));
    });
    w.list(&welcome.nodes, |w, node| write_node(w, shelf, node));
    pack(w)
}

pub(super) fn read_welcome(
    bytes: &[u8],
    shelf: &Shelf,
    names: &mut Names,
    most: usize,
) -> R<Welcome> {
    let body = unpack(bytes, most)?;
    let mut r = Reader {
        r: In(&body),
        shelf,
        names,
    };
    if r.r.u()? != u64::from(VERSION) || r.r.u64()? != shelf.digest() {
        return Err("a different version of the game".into());
    }
    let welcome = Welcome {
        shelf: shelf.digest(),
        player: read_ref(&mut r.r)?,
        name: r.r.s()?,
        frame: frame(&mut r.r)?,
        authority: r.r.b()?,
        place: (r.r.i()?, r.r.i()?),
        arrival: r.r.opt(|r| Ok((r.i()?, r.opt(|r| r.s())?)))?,
        nodes: r.nodes()?,
    };
    r.end()?;
    Ok(welcome)
}

/// A frame number: one no counter gets past, so adding to it is safe.
fn frame(r: &mut In) -> R<u64> {
    let n = r.u()?;
    if n < 1 << 40 {
        Ok(n)
    } else {
        Err("a frame out of range".into())
    }
}

pub(super) fn write_news(news: &News, shelf: &Shelf) -> Vec<u8> {
    let mut w = Out::default();
    match news {
        News::Frame(f) => {
            w.0.push(0);
            write_frame(&mut w, f, shelf);
        }
        News::Poses(at, poses) => {
            w.0.push(1);
            w.u(*at);
            write_poses(&mut w, poses, false);
        }
        News::Packet(packet) => {
            w.0.push(2);
            write_packet(&mut w, packet);
        }
        News::Authority(at, snapshot) => {
            w.0.push(3);
            w.u(*at);
            write_snapshot(&mut w, snapshot);
        }
        News::Shop(text) => {
            w.0.push(SHOP);
            w.s(text);
        }
    }
    pack(w)
}

fn write_frame(w: &mut Out, f: &Frame, shelf: &Shelf) {
    w.u(f.frame);
    w.b(f.place);
    w.list(&f.snaps, |w, snap| write_snap(w, shelf, snap));
    w.opt(f.stream.as_ref(), |w, look| {
        w.b(look.paused);
        w.list(&look.wanted, |w, (snap, persistent)| {
            w.b(*persistent);
            write_snap(w, shelf, snap);
        });
        write_refs(w, &look.out);
    });
    write_poses(w, &f.settled, false);
    write_states(w, &f.states);
    w.list(&f.tracks, |w, (from, op)| {
        write_ref(w, *from);
        write_track(w, op);
    });
    w.list(&f.forwarded, |w, (target, method, args)| {
        write_ref(w, *target);
        w.s(method);
        w.list(args, write_arg);
    });
    write_refs(w, &f.owns);
    write_refs(w, &f.loses);
    w.opt(f.groups.as_ref(), |w, groups| {
        w.list(groups.names(), |w, name| w.s(name));
        w.list(groups.apart(), |w, (a, b)| {
            w.s(a);
            w.s(b);
        });
    });
    write_refs(w, &f.renamed);
}

fn read_frame(r: &mut Reader) -> R<Frame> {
    let at = frame(&mut r.r)?;
    let place = r.r.b()?;
    let count = r.r.n()?;
    let snaps = (0..count).map(|_| r.snap()).collect::<R<Vec<Snap>>>()?;
    let stream = if r.r.b()? {
        let paused = r.r.b()?;
        let count = r.r.n()?;
        let mut wanted = Vec::new();
        for _ in 0..count {
            let persistent = r.r.b()?;
            wanted.push((r.snap()?, persistent));
        }
        Some(StreamLook {
            paused,
            wanted,
            out: read_refs(&mut r.r)?,
        })
    } else {
        None
    };
    let r = &mut r.r;
    Ok(Frame {
        frame: at,
        place,
        snaps,
        stream,
        settled: r.list(read_placed)?,
        states: read_states(r)?,
        tracks: r.list(|r| Ok((read_ref(r)?, read_track(r)?)))?,
        forwarded: r.list(|r| Ok((read_ref(r)?, r.s()?, r.list(read_arg)?)))?,
        owns: read_refs(r)?,
        loses: read_refs(r)?,
        groups: r.opt(|r| {
            let names = r.list(In::s)?;
            let apart = r.list(|r| Ok((r.s()?, r.s()?)))?;
            CollisionGroups::from_parts(names, apart)
                .ok_or_else(|| "bad collision groups".to_owned())
        })?,
        renamed: read_refs(r)?,
    })
}

pub(super) fn read_news(bytes: &[u8], shelf: &Shelf, names: &mut Names, most: usize) -> R<News> {
    let body = unpack(bytes, most)?;
    let mut r = Reader {
        r: In(&body),
        shelf,
        names,
    };
    let news = match r.r.take(1)?[0] {
        0 => News::Frame(Box::new(read_frame(&mut r)?)),
        1 => News::Poses(frame(&mut r.r)?, r.r.list(read_placed)?),
        2 => News::Packet(read_packet(&mut r.r)?),
        3 => News::Authority(frame(&mut r.r)?, read_snapshot(&mut r.r)?),
        SHOP => News::Shop(r.r.s()?),
        _ => return Err("unknown news".into()),
    };
    r.end()?;
    Ok(news)
}

fn write_snapshot(w: &mut Out, snapshot: &Snapshot) {
    let poses: Vec<Placed> = snapshot.poses.values().copied().collect();
    write_poses(w, &poses, true);
    w.list(&snapshot.created, |w, (id, r)| {
        w.u64(*id);
        write_ref(w, *r);
    });
    w.u(snapshot.attributes.len() as u64);
    for (r, value) in &snapshot.attributes {
        write_ref(w, *r);
        w.opt(value.as_ref(), crate::remote::write_variant);
    }
    w.list(&snapshot.characters, write_character);
}

fn read_snapshot(r: &mut In) -> R<Snapshot> {
    let poses = r.list(read_placed)?;
    let created = r.list(|r| Ok((r.u64()?, read_ref(r)?)))?;
    let attributes = r.list(|r| Ok((read_ref(r)?, r.opt(crate::remote::read_variant)?)))?;
    Ok(Snapshot {
        poses: poses.into_iter().map(|p| (p.part, p)).collect(),
        created,
        attributes: attributes.into_iter().collect(),
        characters: r.list(read_character)?,
    })
}

pub(super) fn write_word(word: &Word) -> Vec<u8> {
    let mut w = Out::default();
    match word {
        Word::Frame(said) => {
            w.0.push(0);
            write_said(&mut w, said);
        }
        Word::Poses { at, seen, poses } => {
            w.0.push(1);
            w.u(*at);
            w.u(*seen);
            write_poses(&mut w, poses, false);
        }
        Word::Packet(packet) => {
            w.0.push(2);
            write_packet(&mut w, packet);
        }
        Word::Inputs(at, inputs, predicts) => {
            w.0.push(3);
            w.u(*at);
            w.opt(inputs.steer, |w, steer| {
                write_ref(w, steer.humanoid);
                steer.direction.iter().for_each(|v| w.f64(*v));
                w.b(steer.jump);
                w.opt(steer.facing, Out::f64);
            });
            w.list(&inputs.actions, |w, (action, state)| {
                write_ref(w, *action);
                write_arg(w, state);
            });
            write_refs(&mut w, predicts);
        }
        Word::Shop(text) => {
            w.0.push(SHOP);
            w.s(text);
        }
    }
    pack(w)
}

fn write_said(w: &mut Out, said: &Said) {
    w.u(said.frame);
    w.u(said.seen);
    w.list(&said.packets, write_packet);
    write_states(w, &said.states);
    w.list(&said.tracks, write_track);
    w.list(&said.tools, |w, op| {
        let (kind, r) = match op {
            ClientOp::Sound(r, on) => (u8::from(*on), r),
            ClientOp::MoveToFinished(r, reached) => (2 + u8::from(*reached), r),
            ClientOp::Activate(r, on) => (4 + u8::from(*on), r),
            ClientOp::Reset(r) => (6, r),
            ClientOp::Move(r, _) => (7, r),
        };
        w.0.push(kind);
        write_ref(w, *r);
        if let ClientOp::Move(_, parent) = op {
            w.opt(*parent, write_ref);
        }
    });
    w.opt(said.drive, |w, (seat, controls)| {
        write_ref(w, seat);
        controls.iter().for_each(|v| w.f64(f64::from(*v)));
    });
    write_poses(w, &said.settled, false);
    write_refs(w, &said.overruled);
}

fn read_tool(r: &mut In) -> R<ClientOp> {
    let kind = r.take(1)?[0];
    let at = read_ref(r)?;
    Ok(match kind {
        0 | 1 => ClientOp::Sound(at, kind == 1),
        2 | 3 => ClientOp::MoveToFinished(at, kind == 3),
        4 | 5 => ClientOp::Activate(at, kind == 5),
        6 => ClientOp::Reset(at),
        7 => ClientOp::Move(at, r.opt(read_ref)?),
        _ => return Err("an unknown tool change".into()),
    })
}

pub(super) fn read_word(bytes: &[u8], most: usize) -> R<Word> {
    let body = unpack(bytes, most)?;
    let mut r = In(&body);
    let word = match r.take(1)?[0] {
        0 => Word::Frame(Box::new(Said {
            frame: frame(&mut r)?,
            seen: frame(&mut r)?,
            packets: r.list(read_packet)?,
            states: read_states(&mut r)?,
            tracks: r.list(read_track)?,
            tools: r.list(read_tool)?,
            drive: r.opt(|r| Ok((read_ref(r)?, [finite(r)? as f32, finite(r)? as f32])))?,
            settled: r.list(read_placed)?,
            overruled: read_refs(&mut r)?,
        })),
        1 => Word::Poses {
            at: frame(&mut r)?,
            seen: frame(&mut r)?,
            poses: r.list(read_placed)?,
        },
        2 => Word::Packet(read_packet(&mut r)?),
        3 => Word::Inputs(
            frame(&mut r)?,
            Inputs {
                steer: r.opt(|r| {
                    let humanoid = read_ref(r)?;
                    let mut direction = [finite(r)?, finite(r)?, finite(r)?];
                    // The longest a stick pushes.
                    let length = direction.iter().map(|v| v * v).sum::<f64>().sqrt();
                    if length > 1.0 {
                        direction = direction.map(|v| v / length);
                    }
                    Ok(Steer {
                        humanoid,
                        direction,
                        jump: r.b()?,
                        facing: r.opt(finite)?,
                    })
                })?,
                actions: r.list(|r| Ok((read_ref(r)?, read_arg(r)?)))?,
            },
            read_refs(&mut r)?,
        ),
        SHOP => Word::Shop(r.s()?),
        _ => return Err("an unknown message".into()),
    };
    if r.0.is_empty() {
        Ok(word)
    } else {
        Err("a message with something left over".into())
    }
}
