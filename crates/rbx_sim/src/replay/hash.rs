//! What a frame did to a peer, as one number: read off its DOM where the
//! run goes on ([`Traced::read`]), then put in order and hashed wherever
//! there is time for it ([`Traced::hash`]).

use std::cell::RefCell;
use std::sync::Arc;

use rbx_dom::{Change, Ref, Variant, WeakDom};
use rustc_hash::{FxHashMap, FxHashSet};

use super::PeerHash;

/// Entry hashes a frame keeps per peer, to say what differed; a busier
/// frame keeps its total hash only.
const ENTRIES: usize = 64;

/// A 64-bit FNV-1a hash, the same on every build and platform.
#[derive(Clone, Copy)]
pub(super) struct Fnv(pub(super) u64);

impl Fnv {
    pub(super) fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    pub(super) fn bytes(mut self, bytes: &[u8]) -> Fnv {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
        }
        self
    }
    fn str(self, s: &str) -> Fnv {
        self.bytes(s.as_bytes()).bytes(&[0xFF])
    }
}

/// Instances' paths from the root (`Workspace.Model.Part`); the same
/// instance has the same path in a replay whatever its referent. Kept from
/// one frame to the next: a crowd names the same few thousand parts each
/// time. Whether one still holds is looked up once a frame, from the
/// instance's own name and parent, so no edit has to be reported here.
#[derive(Default)]
pub(crate) struct PathBook {
    known: FxHashMap<Ref, Known>,
    frame: u32,
}

struct Known {
    path: Arc<str>,
    /// The parent's path this one was made from.
    above: Option<Arc<str>>,
    /// The frame it was last found to hold.
    frame: u32,
}

/// How many frames a path nobody asks for is kept, about.
const KEPT: u32 = 600;

impl PathBook {
    /// The instances may have moved since the last look.
    fn turn(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        if self.frame.is_multiple_of(KEPT) {
            let now = self.frame;
            (self.known).retain(|_, known| now.wrapping_sub(known.frame) < KEPT);
        }
    }
}

/// A [`PathBook`] open on the DOM it is about.
pub(crate) struct Paths<'a> {
    dom: &'a WeakDom,
    book: RefCell<PathBook>,
}

impl<'a> Paths<'a> {
    pub(super) fn new(dom: &'a WeakDom) -> Self {
        Paths::open(dom, PathBook::default())
    }

    fn open(dom: &'a WeakDom, mut book: PathBook) -> Self {
        book.turn();
        Paths {
            dom,
            book: RefCell::new(book),
        }
    }

    fn of(&self, r: Ref) -> Arc<str> {
        {
            let book = self.book.borrow();
            if let Some(known) = book.known.get(&r).filter(|k| k.frame == book.frame) {
                return known.path.clone();
            }
        }
        let Some(instance) = self.dom.get(r) else {
            return Arc::from("");
        };
        let parent = self.dom.parent(r).filter(|p| self.dom.get(*p).is_some());
        let above = parent.map(|parent| self.of(parent));
        let name = instance.name();
        let mut book = self.book.borrow_mut();
        let frame = book.frame;
        if let Some(known) = book.known.get_mut(&r) {
            let same = match (&known.above, &above) {
                (Some(then), Some(now)) => {
                    Arc::ptr_eq(then, now)
                        && known.path.len() == now.len() + 1 + name.len()
                        && known.path.ends_with(name)
                }
                (None, None) => *known.path == *name,
                _ => false,
            };
            if same {
                known.frame = frame;
                return known.path.clone();
            }
        }
        let path: Arc<str> = match &above {
            Some(above) => {
                let mut path = String::with_capacity(above.len() + 1 + name.len());
                path.push_str(above);
                path.push('.');
                path.push_str(name);
                path.into()
            }
            None => name.into(),
        };
        let known = Known {
            path: path.clone(),
            above,
            frame,
        };
        book.known.insert(r, known);
        path
    }
}

/// A value's hash; an instance it points at counts by path. The values a
/// frame writes most (numbers, vectors, CFrames, strings) hash from their
/// bits, after a tag naming the type; the rest hash from their `Debug` text,
/// which no hashed bit pattern can equal.
fn value(paths: &Paths, hash: Fnv, v: &Variant) -> Fnv {
    let floats = |tag: u8, fs: &[f32]| f32s(hash.bytes(&[0xFE, tag]), fs);
    match v {
        Variant::Ref(r) => hash.str(&paths.of(*r)),
        Variant::String(s) => hash.bytes(&[0xFE, 0]).str(s),
        Variant::Bool(b) => hash.bytes(&[0xFE, 1, *b as u8]),
        Variant::Int32(i) => hash.bytes(&[0xFE, 2]).bytes(&i.to_le_bytes()),
        Variant::Int64(i) => hash.bytes(&[0xFE, 3]).bytes(&i.to_le_bytes()),
        Variant::Enum(i) => hash.bytes(&[0xFE, 4]).bytes(&i.to_le_bytes()),
        Variant::Float64(f) => {
            let bits = if f.is_nan() { f64::NAN } else { *f }.to_bits();
            hash.bytes(&[0xFE, 5]).bytes(&bits.to_le_bytes())
        }
        Variant::Float32(f) => floats(6, &[*f]),
        Variant::Vector2(v) => floats(7, &[v.x, v.y]),
        Variant::Vector3(v) => floats(8, &[v.x, v.y, v.z]),
        Variant::Color3(c) => floats(9, &[c.r, c.g, c.b]),
        Variant::CFrame(c) => {
            let p = c.position;
            f32s(floats(10, &[p.x, p.y, p.z]), &c.rotation)
        }
        Variant::Unknown { type_id, raw } => unknown(hash, *type_id, raw),
        other => debug(hash, other),
    }
}

/// `hash` of what `{v:?}` prints, without writing it out first.
fn debug(hash: Fnv, v: &Variant) -> Fnv {
    use std::fmt::Write;
    struct Into(Fnv);
    impl Write for Into {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0 = self.0.bytes(s.as_bytes());
            Ok(())
        }
    }
    let mut into = Into(hash);
    let _ = write!(into, "{v:?}");
    into.0.bytes(&[0xFF])
}

/// [`debug`] of a `Variant::Unknown`, the attributes a fight's scripts write
/// all the time: hundreds of bytes, each printed as a number by `Debug` with
/// a call or three.
fn unknown(hash: Fnv, type_id: u8, raw: &[u8]) -> Fnv {
    let number = |hash: Fnv, n: u8| {
        let digits = [b'0' + n / 100, b'0' + n / 10 % 10, b'0' + n % 10];
        let from = match n {
            100.. => 0,
            10.. => 1,
            _ => 2,
        };
        hash.bytes(&digits[from..])
    };
    let mut hash = number(hash.bytes(b"Unknown { type_id: "), type_id).bytes(b", raw: [");
    for (i, byte) in raw.iter().enumerate() {
        if i > 0 {
            hash = hash.bytes(b", ");
        }
        hash = number(hash, *byte);
    }
    hash.bytes(b"] }\xFF")
}

fn f32s(hash: Fnv, fs: &[f32]) -> Fnv {
    fs.iter().fold(hash, |h, f| h.bytes(&f32_bits(*f)))
}

/// `f`'s bits, every NaN alike: `Debug` printed them all as `NaN`, and a
/// replay should not diverge on a NaN's payload.
fn f32_bits(f: f32) -> [u8; 4] {
    if f.is_nan() { f32::NAN } else { f }
        .to_bits()
        .to_le_bytes()
}

/// What a frame did to a peer, read off its DOM: nothing here looks at the
/// DOM again, so another thread can put it in order and hash it.
pub(crate) struct Traced {
    pub(super) changes: Vec<Change>,
    /// Each thing that changed, once, the one changed last first.
    left: Vec<Left>,
    /// Where each moving part is: its path, and its `CFrame`'s hash.
    moving: Vec<(Arc<str>, u64)>,
}

struct Left {
    /// A change to it in `changes`, for its name.
    change: u32,
    /// The instance, unless it is gone, and its path.
    r: Option<Ref>,
    path: Arc<str>,
    /// The hash of what it was left as.
    value: u64,
}

/// One thing a frame changed: the instance's path, what of it, and the
/// hash of what it was left as.
type Entry<'a> = (Arc<str>, &'a str, u64);

fn what(change: &Change) -> (Ref, &str) {
    match change {
        Change::Property { referent, name } => (*referent, name.as_str()),
        Change::Parent { referent, .. } => (*referent, "^parent"),
        Change::Added(r) => (*r, "^added"),
        Change::Removed(r) => (*r, "^removed"),
        Change::Class(r) => (*r, "^class"),
    }
}

impl Traced {
    /// `changes` (a frame's, on `dom`), and where it left the parts
    /// `moving`.
    pub(crate) fn read(
        dom: &WeakDom,
        book: &mut PathBook,
        changes: Vec<Change>,
        moving: impl Iterator<Item = Ref>,
    ) -> Traced {
        let paths = Paths::open(dom, std::mem::take(book));
        let left = left(&paths, &changes);
        let moving = moving
            .filter_map(|p| {
                let cframe = dom.get(p)?.properties().get("CFrame")?;
                Some((paths.of(p), value(&paths, Fnv::new(), cframe).0))
            })
            .collect();
        *book = paths.book.into_inner();
        Traced {
            changes,
            left,
            moving,
        }
    }

    /// The peer's state after the frame.
    pub(super) fn hash(&self) -> PeerHash {
        let entries = in_order(&self.left, &self.changes);
        let mut total = Fnv::new();
        for (path, what, v) in &entries {
            total = total.str(path).str(what).bytes(&v.to_le_bytes());
        }
        let mut moving: Vec<_> = self.moving.iter().collect();
        moving.sort();
        let physics = moving
            .iter()
            .fold(Fnv::new(), |h, (p, v)| h.str(p).bytes(&v.to_le_bytes()));
        let capped = entries.len() > ENTRIES;
        let mut hashes: Vec<u32> = match capped {
            true => Vec::new(),
            false => entries.iter().map(entry_hash).collect(),
        };
        hashes.sort_unstable();
        PeerHash {
            dom: total.0,
            physics: physics.0,
            entries: hashes,
            capped,
        }
    }
}

/// What each traced change left: written twice in a frame, it counts once,
/// as it ended. Read from the last change back, so what a frame wrote over
/// and over is hashed once.
fn left(paths: &Paths, changes: &[Change]) -> Vec<Left> {
    let mut seen: FxHashSet<(Option<Ref>, &str)> = FxHashSet::default();
    let mut found = Vec::new();
    for (i, change) in changes.iter().enumerate().rev() {
        let (r, what) = what(change);
        let r = paths.dom.get(r).map(|_| r);
        if seen.insert((r, what)) {
            found.push(Left {
                change: i as u32,
                r,
                path: r.map_or_else(|| Arc::from("(gone)"), |r| paths.of(r)),
                value: r.map_or(0, |r| left_as(paths, r, what)),
            });
        }
    }
    found
}

/// What a frame left, in (instance path, what) order.
///
/// A crowd changes thousands of things a frame, a few hundred instances'
/// worth, so the paths are put in order once and the changes sorted by
/// their place in it: comparing paths change by change was most of what
/// recording a run cost.
fn in_order<'a>(left: &[Left], changes: &'a [Change]) -> Vec<Entry<'a>> {
    let mut known = FxHashSet::default();
    let mut order: Vec<(&Arc<str>, Option<Ref>)> = (left.iter())
        .filter(|one| known.insert(one.r))
        .map(|one| (&one.path, one.r))
        .collect();
    order.sort_unstable();
    // Instances sharing a path share a place.
    let mut places: FxHashMap<Option<Ref>, usize> = FxHashMap::default();
    let mut first = 0;
    for (i, (path, r)) in order.iter().enumerate() {
        if *path != order[first].0 {
            first = i;
        }
        places.insert(*r, first);
    }

    let mut placed: Vec<(usize, &str, u64)> = (left.iter())
        .map(|one| {
            let what = what(&changes[one.change as usize]).1;
            (places[&one.r], what, one.value)
        })
        .collect();
    // Stable: of two instances sharing a path, the one written last counts.
    placed.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    placed.dedup_by(|later, kept| (later.0, later.1) == (kept.0, kept.1));
    (placed.into_iter())
        .map(|(place, what, value)| (order[place].0.clone(), what, value))
        .collect()
}

/// The hash of what `r` was left as in `what`, a property or one of the
/// `^` changes to the tree.
fn left_as(paths: &Paths, r: Ref, what: &str) -> u64 {
    let dom = paths.dom;
    let Some(instance) = dom.get(r) else {
        return 0;
    };
    let h = match what {
        "^parent" => Fnv::new().str(&dom.parent(r).map_or(Arc::from(""), |p| paths.of(p))),
        "^added" | "^class" => {
            // In name order, as the map keeps them.
            (instance.properties().iter()).fold(Fnv::new().str(instance.class()), |h, (k, v)| {
                value(paths, h.str(k), v)
            })
        }
        name => match instance.properties().get(name) {
            Some(v) => value(paths, Fnv::new(), v),
            None => Fnv::new().str("nil"),
        },
    };
    h.0
}

fn entry_hash((path, what, value): &Entry) -> u32 {
    short(Fnv::new().str(path).str(what).bytes(&value.to_le_bytes()))
}

fn short(Fnv(h): Fnv) -> u32 {
    (h ^ (h >> 32)) as u32
}

/// `changes` (a frame's, on `dom`) that `recorded` (entry hashes) lacks,
/// a few of them as `path.property = value`.
pub(super) fn describe(dom: &WeakDom, changes: &[Change], recorded: &[u32]) -> String {
    let mut lines = Vec::new();
    for entry in in_order(&left(&Paths::new(dom), changes), changes) {
        if recorded.binary_search(&entry_hash(&entry)).is_ok() {
            continue;
        }
        let (at, what, _) = entry;
        let shown = find(dom, &at)
            .and_then(|r| dom.get(r))
            .and_then(|i| i.properties().get(what))
            .map(|v| format!(" = {v:?}"))
            .unwrap_or_default();
        lines.push(format!("{at}.{what}{shown}"));
        if lines.len() == 5 {
            break;
        }
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!("; in the replay: {}", lines.join(", "))
    }
}

/// The instance at `path`, if one is.
fn find(dom: &WeakDom, path: &str) -> Option<Ref> {
    let mut names = path.split('.');
    let first = names.next()?;
    let named = |r: &Ref, name: &str| dom.get(*r).is_some_and(|i| i.name() == name);
    let mut at = *dom.root_refs().iter().find(|r| named(r, first))?;
    for name in names {
        at = *dom.get(at)?.children().iter().find(|c| named(c, name))?;
    }
    Some(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbx_dom::{CFrameData, Vector3Data};
    use std::collections::BTreeMap;

    const PINNED_CFRAME: u64 = 12_918_727_023_700_173_823;

    /// Two parts of one name share an entry, which has always been the one
    /// that changed last: a recording made before must still match.
    #[test]
    fn a_change_made_twice_counts_as_it_ended_and_a_shared_path_as_the_last() {
        let mut dom = WeakDom::new();
        let first = dom.new_instance("Part", "Twin", None);
        let second = dom.new_instance("Part", "Twin", None);
        for (part, value) in [(first, 1.0), (second, 2.0)] {
            let _ = dom.set_property(part, "Transparency", Variant::Float32(value));
        }
        let write = |referent| Change::Property {
            referent,
            name: "Transparency".into(),
        };
        let paths = Paths::new(&dom);
        let changes = [write(second), write(first), write(first), write(second)];
        let all = in_order(&left(&paths, &changes), &changes);
        assert_eq!(all.len(), 1);
        let last = value(&paths, Fnv::new(), &Variant::Float32(2.0)).0;
        assert_eq!(all[0].2, last);
    }

    /// The entries by the plain reading of what they are: a map from (path,
    /// what), filled from the last change back. Saved recordings hold hashes
    /// made this way, in this order.
    fn plainly(paths: &Paths, changes: &[Change]) -> Vec<(String, String, u64)> {
        let mut all = BTreeMap::new();
        for change in changes.iter().rev() {
            let (r, what) = match change {
                Change::Property { referent, name } => (*referent, name.as_str()),
                Change::Parent { referent, .. } => (*referent, "^parent"),
                Change::Added(r) => (*r, "^added"),
                Change::Removed(r) => (*r, "^removed"),
                Change::Class(r) => (*r, "^class"),
            };
            let path = match paths.dom.get(r) {
                Some(_) => paths.of(r).to_string(),
                None => "(gone)".to_owned(),
            };
            all.entry((path, what.to_owned()))
                .or_insert_with(|| left_as(paths, r, what));
        }
        (all.into_iter())
            .map(|((path, what), left)| (path, what, left))
            .collect()
    }

    #[test]
    fn a_crowds_changes_are_listed_as_a_plain_map_lists_them() {
        let mut dom = WeakDom::new();
        let world = dom.new_instance("Workspace", "Workspace", None);
        let mut parts = Vec::new();
        for n in 0..40 {
            // Twins on purpose, and names that sort around the separator.
            let name = ["Bob", "Bob", "Bob ", "Al", "Bob.Arm"][n % 5];
            let model = dom.new_instance("Model", name, Some(world));
            for limb in ["Arm", "Leg", "Arm"] {
                parts.push(dom.new_instance("Part", limb, Some(model)));
            }
        }
        for (n, part) in parts.iter().enumerate() {
            let what = ["Transparency", "Reflectance", "CFrame"][n % 3];
            let _ = dom.set_property(*part, what, Variant::Float32(n as f32));
            if n % 7 == 0 {
                let _ = dom.set_property(*part, what, Variant::Float32(-1.0));
            }
            if n % 11 == 0 {
                dom.remove(*part);
            }
        }
        let changes = dom.take_changes();
        let paths = Paths::new(&dom);
        let ours: Vec<_> = (in_order(&left(&paths, &changes), &changes).into_iter())
            .map(|(path, what, left)| (path.to_string(), what.to_owned(), left))
            .collect();
        assert!(ours.len() > 20, "{}", ours.len());
        assert_eq!(ours, plainly(&paths, &changes));
    }

    #[test]
    fn a_value_hashes_from_its_bits_the_same_on_every_run() {
        let dom = WeakDom::new();
        let h = |v: Variant| value(&Paths::new(&dom), Fnv::new(), &v).0;
        let cframe = Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 1.5,
                y: -2.0,
                z: 0.25,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        });
        // Pinned: a recording's hashes must match on any later run or build.
        assert_eq!(h(cframe), PINNED_CFRAME);
        assert_eq!(
            h(Variant::Float32(f32::NAN)),
            h(Variant::Float32(-f32::NAN))
        );
        assert_ne!(h(Variant::Float32(0.0)), h(Variant::Float32(-0.0)));
        assert_ne!(
            h(Variant::Float32(1.0)),
            h(Variant::Int32(1.0f32.to_bits() as i32))
        );
        assert_ne!(h(Variant::String("a".into())), h(Variant::Bool(true)));
    }

    /// Recordings hold the hash of the printed text.
    #[test]
    fn a_value_hashed_as_text_hashes_what_debug_prints() {
        let dom = WeakDom::new();
        let paths = Paths::new(&dom);
        let raw = |raw: Vec<u8>| Variant::Unknown {
            type_id: 32,
            raw: raw.into(),
        };
        for v in [
            raw(vec![]),
            raw(vec![7]),
            raw((0..=255).collect()),
            Variant::BrickColor(194),
            Variant::OptionalCFrame(None),
            Variant::Content(rbx_dom::Content::Uri("rbxassetid://1\n\"é".into())),
        ] {
            let text = Fnv::new().str(&format!("{v:?}"));
            assert_eq!(value(&paths, Fnv::new(), &v).0, text.0, "{v:?}");
        }
    }

    #[test]
    fn a_frames_short_hashes_are_its_entries_own() {
        let mut dom = WeakDom::new();
        for name in ["A", "B", "A"] {
            let part = dom.new_instance("Part", name, None);
            for what in ["Transparency", "Reflectance"] {
                let _ = dom.set_property(part, what, Variant::Float32(0.5));
            }
        }
        let changes = dom.take_changes();
        let left = left(&Paths::new(&dom), &changes);
        let mut plain: Vec<u32> = in_order(&left, &changes).iter().map(entry_hash).collect();
        plain.sort_unstable();
        let mut book = PathBook::default();
        let read = Traced::read(&dom, &mut book, changes, std::iter::empty());
        assert_eq!(read.hash().entries, plain);
    }
}
