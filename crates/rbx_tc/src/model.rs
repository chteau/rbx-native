//! The live place: replicator items applied to an `rbx_dom` tree. Server
//! referents map to DOM refs here; children that arrive before their parent
//! wait at the root until it shows up.

use crate::{items::Item, value::Value};
use rbx_dom::{CFrameData, Color3Data, Ref, Variant, Vector2Data, Vector3Data, WeakDom};
use std::collections::HashMap;

#[derive(Default)]
pub struct Model {
    refs: HashMap<u64, Ref>,
    ids: HashMap<Ref, u64>,
    /// Children seen before their parent, by the parent's server id.
    waiting: HashMap<u64, Vec<Ref>>,
    shared: HashMap<[u8; 16], Vec<u8>>,
    /// Local instances the server cannot hold (a class it does not know).
    ignored: std::collections::HashSet<Ref>,
    /// Properties naming a shared string that has not arrived yet.
    unresolved: HashMap<[u8; 16], Vec<(Ref, String)>>,
    /// What each other user has selected, by user id: their clients announce
    /// it as `Player.CloudEditSelectionChanged`.
    selections: HashMap<u64, Vec<Ref>>,
    /// The terrain as other clients' edits have built it, and its encoder,
    /// written into the Terrain instance's `SmoothGrid` after each packet.
    terrain: Option<(rbx_terrain::VoxelGrid, rbx_terrain::smooth_grid::Encoder)>,
    /// Every terrain chunk the session has sent, latest wins, so the saved
    /// place can be put underneath them.
    terrain_edits: HashMap<[i32; 3], Vec<rbx_terrain::Cell>>,
    /// The `SmoothGrid` bytes last written to or seen in the editor's Terrain,
    /// so a change the user made is told from one made here.
    terrain_raw: Option<Vec<u8>>,
}

impl Model {
    pub fn new() -> Self {
        Self::default()
    }

    /// The instances `user` last said they selected.
    pub fn selection_of(&self, user: u64) -> &[Ref] {
        self.selections.get(&user).map_or(&[], Vec::as_slice)
    }

    /// Merges other clients' terrain edits into the Terrain instance's grid.
    fn apply_terrain(&mut self, dom: &mut WeakDom, chunks: &[crate::terrain::Chunk]) {
        let mut stack: Vec<Ref> = dom.root_refs().to_vec();
        let mut found = None;
        while let Some(r) = stack.pop() {
            let Some(i) = dom.get(r) else { continue };
            if i.class() == "Terrain" {
                found = Some(r);
                break;
            }
            stack.extend_from_slice(i.children());
        }
        let Some(terrain) = found else { return };
        let (grid, encoder) = self.terrain.get_or_insert_with(|| {
            let held = match dom
                .get(terrain)
                .and_then(|i| i.properties().get("SmoothGrid"))
            {
                Some(Variant::Unknown { raw, .. }) => rbx_terrain::smooth_grid::decode(raw).ok(),
                _ => None,
            };
            (held.unwrap_or_default(), Default::default())
        });
        for chunk in chunks {
            self.terrain_edits.insert(chunk.key, chunk.cells.clone());
            for (i, cell) in chunk.cells.iter().enumerate() {
                grid.set(crate::terrain::voxel(chunk.key, i), *cell);
            }
        }
        grid.take_dirty();
        let raw = encoder.encode(grid);
        self.terrain_raw = Some(raw.clone());
        let _ = dom.set_property(
            terrain,
            "SmoothGrid",
            Variant::Unknown {
                type_id: 1,
                raw: raw.into(),
            },
        );
    }

    /// Lays the saved place's terrain (`raw`, a `SmoothGrid` as saved) under
    /// what the session has sent so far: the join delivers no terrain, only
    /// later edits, so the file is the base and the edits win.
    pub fn seed_terrain(&mut self, dom: &mut WeakDom, raw: &[u8]) {
        let Ok(base) = rbx_terrain::smooth_grid::decode(raw) else {
            return;
        };
        self.terrain = Some((base, Default::default()));
        let edits: Vec<crate::terrain::Chunk> = self
            .terrain_edits
            .iter()
            .map(|(key, cells)| crate::terrain::Chunk {
                key: *key,
                cells: cells.clone(),
            })
            .collect();
        self.apply_terrain(dom, &edits);
    }

    /// Takes the editor's Terrain as it is now for what the session has: edits
    /// from here on are the user's. Called once the place has loaded.
    pub fn start_terrain(&mut self, dom: &WeakDom) {
        let mut stack: Vec<Ref> = dom.root_refs().to_vec();
        while let Some(r) = stack.pop() {
            let Some(i) = dom.get(r) else { continue };
            if i.class() == "Terrain" {
                let held = match i.properties().get("SmoothGrid") {
                    Some(Variant::Unknown { raw, .. }) => {
                        self.terrain_raw = Some(raw.to_vec());
                        rbx_terrain::smooth_grid::decode(raw).ok()
                    }
                    _ => {
                        self.terrain_raw = Some(Vec::new());
                        None
                    }
                };
                self.terrain
                    .get_or_insert_with(|| (held.unwrap_or_default(), Default::default()));
                return;
            }
            stack.extend_from_slice(i.children());
        }
    }

    /// The 16-voxel chunks the user changed in the editor's Terrain since the
    /// session's terrain (and this call) last matched it, with the Terrain's
    /// server id; the session's copy takes them in.
    pub fn local_terrain(&mut self, dom: &WeakDom) -> Option<(u32, Vec<crate::terrain::Chunk>)> {
        let mut stack: Vec<Ref> = dom.root_refs().to_vec();
        while let Some(r) = stack.pop() {
            let Some(i) = dom.get(r) else { continue };
            if i.class() != "Terrain" {
                stack.extend_from_slice(i.children());
                continue;
            }
            let id = u32::try_from(self.server_id(r)?).ok()?;
            let raw = match i.properties().get("SmoothGrid") {
                Some(Variant::Unknown { raw, .. }) => raw,
                _ => return None,
            };
            if self.terrain_raw.as_deref() == Some(raw) {
                return None;
            }
            let mine = rbx_terrain::smooth_grid::decode(raw).ok()?;
            let (theirs, _) = self.terrain.as_mut()?;
            let mut keys: std::collections::BTreeSet<rbx_terrain::ChunkKey> =
                mine.chunk_keys().collect();
            keys.extend(theirs.chunk_keys());
            let mut out = Vec::new();
            for key in keys {
                if mine.chunk(key) == theirs.chunk(key) {
                    continue;
                }
                let o = key.origin();
                for sub in 0..8i32 {
                    let k = [
                        o[0] / 16 + (sub & 1),
                        o[1] / 16 + (sub >> 1 & 1),
                        o[2] / 16 + (sub >> 2 & 1),
                    ];
                    let cells: Vec<rbx_terrain::Cell> = (0..4096)
                        .map(|c| mine.get(crate::terrain::voxel(k, c)))
                        .collect();
                    let same =
                        (0..4096).all(|c| theirs.get(crate::terrain::voxel(k, c)) == cells[c]);
                    if !same {
                        out.push(crate::terrain::Chunk { key: k, cells });
                    }
                }
            }
            for c in &out {
                self.terrain_edits.insert(c.key, c.cells.clone());
                for (n, cell) in c.cells.iter().enumerate() {
                    theirs.set(crate::terrain::voxel(c.key, n), *cell);
                }
            }
            theirs.take_dirty();
            self.terrain_raw = Some(raw.to_vec());
            return Some((id, out));
        }
        None
    }

    pub fn dom_ref(&self, id: u64) -> Option<Ref> {
        self.refs.get(&id).copied()
    }

    /// Records that `r` now stands for server instance `id`.
    pub fn bind(&mut self, id: u64, r: Ref) {
        self.refs.insert(id, r);
        self.ids.insert(r, id);
    }

    /// Marks `r` as one the server can't hold, so it is not retried.
    pub fn ignore(&mut self, r: Ref) {
        self.ignored.insert(r);
    }

    pub fn ignored(&self, r: Ref) -> bool {
        self.ignored.contains(&r)
    }

    /// Forgets `r` (deleted locally).
    pub fn unbind(&mut self, r: Ref) {
        if let Some(id) = self.ids.remove(&r) {
            self.refs.remove(&id);
        }
    }

    pub fn server_id(&self, r: Ref) -> Option<u64> {
        self.ids.get(&r).copied()
    }

    fn variant(&self, v: &Value) -> Option<Variant> {
        Some(match v {
            Value::Bool(b) => Variant::Bool(*b),
            Value::Int(i) => i32::try_from(*i).map_or(Variant::Int64(*i), Variant::Int32),
            Value::Float32(f) => Variant::Float32(*f),
            Value::Float64(f) => Variant::Float64(*f),
            Value::String(s) => Variant::String(s.clone()),
            Value::Enum(e) => Variant::Enum(*e),
            Value::EnumItem { value, .. } => Variant::Enum(*value),
            Value::Color3([r, g, b]) => Variant::Color3(Color3Data {
                r: *r,
                g: *g,
                b: *b,
            }),
            Value::Color3u8([r, g, b]) => Variant::Color3uint8 {
                r: *r,
                g: *g,
                b: *b,
            },
            Value::Vector2([x, y]) => Variant::Vector2(Vector2Data { x: *x, y: *y }),
            Value::Vector3([x, y, z]) => Variant::Vector3(Vector3Data {
                x: *x,
                y: *y,
                z: *z,
            }),
            Value::CFrame { pos, rot } => Variant::CFrame(CFrameData {
                position: Vector3Data {
                    x: pos[0],
                    y: pos[1],
                    z: pos[2],
                },
                rotation: *rot,
            }),
            // A nil or not-yet-known reference is an absent property in this DOM.
            Value::Ref(id) => Variant::Ref(self.dom_ref((*id)?)?),
            Value::Binary(b) => shared_variant(b),
            Value::Raw { ty, bytes } => Variant::Unknown {
                type_id: *ty,
                raw: bytes.clone().into(),
            },
            Value::Shared(h) => match self.shared.get(h) {
                Some(b) => shared_variant(b),
                None => Variant::Unknown {
                    type_id: 0x06,
                    raw: h.to_vec().into(),
                },
            },
            Value::Array(_) | Value::Dict(_) => return None,
        })
    }

    fn set(&mut self, dom: &mut WeakDom, r: Ref, prop: &str, v: &Value) {
        if let Value::Shared(h) = v {
            if !self.shared.contains_key(h) {
                self.unresolved
                    .entry(*h)
                    .or_default()
                    .push((r, prop.to_string()));
            }
        }
        if prop == "Name" {
            if let Value::String(s) = v {
                let _ = dom.set_name(r, s);
            }
            return;
        }
        let prop = if prop == "AttributesReplicate" {
            "AttributesSerialize"
        } else {
            prop
        };
        match self.variant(v) {
            Some(var) => {
                let _ = dom.set_property(r, prop, typed(prop, var));
            }
            None => {
                let _ = dom.remove_property(r, prop);
            }
        }
    }

    fn attach(&mut self, dom: &mut WeakDom, r: Ref, parent: Option<u64>) {
        match parent {
            None => dom.unparent(r),
            Some(p) => match self.dom_ref(p) {
                Some(pr) => dom.set_parent(r, Some(pr)),
                None => self.waiting.entry(p).or_default().push(r),
            },
        }
    }

    pub fn apply(&mut self, dom: &mut WeakDom, item: &Item) {
        match item {
            Item::New {
                id,
                class,
                props,
                parent,
            } => {
                // The server sends some objects twice (a service, then again
                // with its child count): keep the first so its children stay.
                let r = match self
                    .refs
                    .get(id)
                    .copied()
                    .filter(|r| dom.get(*r).is_some_and(|i| i.class() == class))
                {
                    Some(r) => r,
                    None => {
                        if let Some(old) = self.refs.remove(id) {
                            self.ids.remove(&old);
                            dom.remove(old);
                        }
                        let r = dom.new_instance(class, class, None);
                        self.refs.insert(*id, r);
                        self.ids.insert(r, *id);
                        r
                    }
                };
                for (name, v) in props {
                    self.set(dom, r, name, v);
                }
                self.attach(dom, r, *parent);
                for child in self.waiting.remove(id).unwrap_or_default() {
                    dom.set_parent(child, Some(r));
                }
            }
            Item::Delete { id } => {
                if let Some(r) = self.refs.remove(id) {
                    for gone in dom.remove(r) {
                        if let Some(i) = self.ids.remove(&gone) {
                            self.refs.remove(&i);
                        }
                    }
                }
            }
            Item::Change {
                id, prop, value, ..
            } => {
                if let Some(r) = self.dom_ref(*id) {
                    self.set(dom, r, prop, value);
                }
            }
            Item::Event { id, name, args } if name == "Player.CloudEditSelectionChanged" => {
                let user =
                    self.dom_ref(*id)
                        .and_then(|p| match dom.get(p)?.properties().get("UserId") {
                            Some(Variant::Int64(n)) => u64::try_from(*n).ok(),
                            Some(Variant::Int32(n)) => u64::try_from(*n).ok(),
                            _ => None,
                        });
                if let (Some(user), Some(Value::Array(list))) = (user, args.first()) {
                    let picked = list
                        .iter()
                        .filter_map(|v| match v {
                            Value::Ref(Some(i)) => self.dom_ref(*i),
                            _ => None,
                        })
                        .collect();
                    self.selections.insert(user, picked);
                }
            }
            Item::Terrain(chunks) => self.apply_terrain(dom, chunks),
            Item::Reparent { id, parent } => {
                if let Some(r) = self.dom_ref(*id) {
                    self.attach(dom, r, Some(*parent).filter(|p| *p != 0));
                }
            }
            Item::Shared { hash, bytes } => {
                for (r, prop) in self.unresolved.remove(hash).unwrap_or_default() {
                    let _ = dom.set_property(r, &prop, typed(&prop, shared_variant(bytes)));
                }
                self.shared.insert(*hash, bytes.clone());
            }
            _ => {}
        }
    }
}

/// A union's carved tree is a shared string in the file format, and the
/// renderer looks for it under that type.
fn typed(prop: &str, v: Variant) -> Variant {
    match v {
        Variant::Unknown { type_id: 0x06, raw }
            if matches!(prop, "ChildData" | "ChildData2" | "MeshData" | "MeshData2") =>
        {
            Variant::Unknown { type_id: 0x1c, raw }
        }
        v => v,
    }
}

/// Script text is the shared strings editors care about; the rest stay bytes.
fn shared_variant(b: &[u8]) -> Variant {
    match std::str::from_utf8(b) {
        Ok(t) => Variant::String(t.to_string()),
        Err(_) => Variant::Unknown {
            type_id: 0x06,
            raw: b.to_vec().into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::Decoder;

    #[test]
    fn an_object_sent_twice_keeps_its_children() {
        let (mut m, mut dom) = (Model::new(), WeakDom::new());
        let new = |id, class: &str, parent| Item::New {
            id,
            class: class.into(),
            props: vec![],
            parent,
        };
        for it in [
            new(1, "Workspace", None),
            new(5, "Script", Some(2)),
            new(2, "Folder", Some(1)),
            new(2, "Folder", Some(1)),
        ] {
            m.apply(&mut dom, &it);
        }
        let folder = m.dom_ref(2).unwrap();
        assert_eq!(dom.get(folder).unwrap().children().len(), 1);
    }

    #[test]
    fn builds_a_tree_from_a_real_session() {
        let Ok(dir) = std::env::var("RBX_TC_CAPTURE_DIR") else {
            return;
        };
        let log = std::fs::read_to_string(format!("{dir}/relay.txt")).unwrap();
        let (mut d, mut m, mut dom) = (Decoder::default(), Model::new(), WeakDom::new());
        for l in log.lines().filter(|l| l.contains("S>C MSG 4 [0, 0, 0, 1]")) {
            let hex = l.rsplit(' ').next().unwrap();
            let b: Vec<u8> = (0..hex.len() / 2)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
                .collect();
            for it in d.message(&b).unwrap() {
                m.apply(&mut dom, &it);
            }
        }
        let root_classes: Vec<_> = dom
            .root_refs()
            .iter()
            .map(|r| dom.get(*r).unwrap().class().to_string())
            .collect();
        eprintln!("roots {root_classes:?}");
        assert!(root_classes.iter().any(|c| c == "Workspace"));
    }

    #[test]
    fn unions_trees_get_the_shared_string_type_and_selections_are_kept() {
        let mut dom = WeakDom::new();
        let mut m = Model::new();
        let root = dom.new_instance("Workspace", "Workspace", None);
        m.bind(1, root);
        let player = dom.new_instance("Player", "P", Some(root));
        dom.set_property(player, "UserId", Variant::Int64(77))
            .unwrap();
        m.bind(2, player);
        m.apply(
            &mut dom,
            &Item::Event {
                id: 2,
                name: "Player.CloudEditSelectionChanged".into(),
                args: vec![Value::Array(vec![
                    Value::Ref(Some(1)),
                    Value::Ref(Some(99)),
                ])],
            },
        );
        assert_eq!(m.selection_of(77), &[root], "unknown ids are dropped");
        assert!(m.selection_of(5).is_empty());
        let v = typed(
            "ChildData2",
            Variant::Unknown {
                type_id: 0x06,
                raw: vec![0xff, 1].into(),
            },
        );
        assert!(matches!(v, Variant::Unknown { type_id: 0x1c, .. }));
        let v = typed(
            "Source",
            Variant::Unknown {
                type_id: 0x06,
                raw: vec![0xff].into(),
            },
        );
        assert!(matches!(v, Variant::Unknown { type_id: 0x06, .. }));
    }

    #[test]
    fn terrain_edits_land_in_the_terrain_grid() {
        use crate::terrain::Chunk;
        use rbx_terrain::{Cell, Material};
        let mut dom = WeakDom::new();
        let ws = dom.new_instance("Workspace", "Workspace", None);
        let terrain = dom.new_instance("Terrain", "Terrain", Some(ws));
        let mut cells = vec![Cell::AIR; 4096];
        cells[4095] = Cell::new(Material::Grass, rbx_terrain::FULL, 0);
        let mut m = Model::new();
        m.apply(
            &mut dom,
            &Item::Terrain(vec![Chunk {
                key: [-1, -1, 0],
                cells,
            }]),
        );
        let Some(Variant::Unknown { raw, .. }) =
            dom.get(terrain).unwrap().properties().get("SmoothGrid")
        else {
            panic!("no grid written")
        };
        let grid = rbx_terrain::smooth_grid::decode(raw).unwrap();
        // Last cell of the chunk: x=15, y=15, z=15 voxels from its corner.
        assert_eq!(grid.get([-1, -1, 15]).material, Material::Grass);
        assert_eq!(grid.get([-2, -1, 15]).material, Material::Air);
    }

    #[test]
    fn saved_terrain_goes_under_the_sessions_edits() {
        use crate::terrain::Chunk;
        use rbx_terrain::{Cell, Material, VoxelGrid};
        let mut dom = WeakDom::new();
        let ws = dom.new_instance("Workspace", "Workspace", None);
        let terrain = dom.new_instance("Terrain", "Terrain", Some(ws));
        let mut m = Model::new();
        let mut cells = vec![Cell::AIR; 4096];
        cells[4095] = Cell::new(Material::Grass, rbx_terrain::FULL, 0);
        m.apply(
            &mut dom,
            &Item::Terrain(vec![Chunk {
                key: [-1, -1, 0],
                cells,
            }]),
        );
        let mut saved = VoxelGrid::new();
        saved.set([40, 3, 3], Cell::new(Material::Rock, rbx_terrain::FULL, 0));
        let raw = rbx_terrain::smooth_grid::Encoder::default().encode(&saved);
        m.seed_terrain(&mut dom, &raw);
        let Some(Variant::Unknown { raw, .. }) =
            dom.get(terrain).unwrap().properties().get("SmoothGrid")
        else {
            panic!("no grid")
        };
        let grid = rbx_terrain::smooth_grid::decode(raw).unwrap();
        assert_eq!(grid.get([40, 3, 3]).material, Material::Rock);
        assert_eq!(grid.get([-1, -1, 15]).material, Material::Grass);
    }
}
