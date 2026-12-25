//! The simulation as scripts in Edit reach it: spatial queries, joints,
//! assemblies and masses read from the place as it stands, and nothing that
//! moves. The command bar and plugins ask the same code a run does, so
//! `workspace:Raycast` hits a ball where the ball is in both.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use rbx_dom::{CFrameData, Change, Ref, WeakDom};
use rbx_lua::server::{
    Arg, CallReply, CollisionGroups, Physics, QueryFilter, QueryHit, QueryShape,
};
use rbx_reflection::ReflectionDatabase;

use crate::physics::mesh::unremembered;
use crate::physics::{Bridge, Shared};

/// Gives scripts in Edit the simulation's answers.
pub fn serve() {
    crate::physics::serve_edit_masses();
    rbx_lua::server::set_edit_world(|dom, groups| Rc::new(EditWorld::new(dom, groups)));
}

struct EditWorld {
    dom: Rc<RefCell<WeakDom>>,
    groups: Rc<RefCell<CollisionGroups>>,
    bridge: Bridge,
    /// The DOM's edit count when the terrain was last compared with it;
    /// `None` until the first query connects the bridge.
    seen: Cell<Option<u64>>,
    /// `Humanoid:SetStateEnabled(state, false)`, by humanoid.
    disabled: RefCell<HashMap<Ref, Vec<String>>>,
}

impl EditWorld {
    fn new(dom: Rc<RefCell<WeakDom>>, groups: Rc<RefCell<CollisionGroups>>) -> Self {
        EditWorld {
            dom,
            groups,
            bridge: Bridge(Rc::default()),
            seen: Cell::new(None),
            disabled: RefCell::default(),
        }
    }

    fn bridge(&self) -> &Bridge {
        let now = self.dom.borrow().mutations();
        match self.seen.replace(Some(now)) {
            None => {
                let db = ReflectionDatabase::shared();
                let mut shared = self.bridge.0.borrow_mut();
                shared.connect(self.dom.clone(), db, self.groups.clone());
            }
            Some(seen) => {
                let dom = self.dom.borrow();
                if touched_terrain(&dom, now - seen) {
                    self.shared().sync_terrain(&dom);
                }
            }
        }
        &self.bridge
    }

    fn shared(&self) -> std::cell::RefMut<'_, Shared> {
        self.bridge.0.borrow_mut()
    }

    /// A state's name from the enum item or string a script gave.
    fn state(args: &[Arg]) -> Result<String, String> {
        let name = match args.first() {
            Some(Arg::Enum { item, .. }) => item,
            Some(Arg::String(name)) => name,
            _ => return Err("Argument 1 missing or nil".to_owned()),
        };
        match crate::humanoid::is_state(name) {
            true => Ok(name.clone()),
            false => Err("Invalid value for enum 'HumanoidStateType'".to_owned()),
        }
    }
}

/// Whether one of the last `edits` may have changed the terrain. Reading it
/// again to find out would cost a script that casts a ray for each part it
/// places the whole terrain every time.
fn touched_terrain(dom: &WeakDom, edits: u64) -> bool {
    let log = dom.changes();
    let Some(first) = log.len().checked_sub(edits as usize) else {
        // Some are gone from the log: the editor took them.
        return true;
    };
    log[first..].iter().any(|change| match change {
        Change::Property { referent, .. } | Change::Added(referent) | Change::Class(referent) => {
            dom.get(*referent).is_some_and(|i| i.class() == "Terrain")
        }
        Change::Parent { .. } => false,
        Change::Removed(_) => true,
    })
}

impl Physics for EditWorld {
    fn mass(&self, part: Ref) -> Option<f64> {
        self.bridge().mass(part)
    }

    fn assembly_mass(&self, part: Ref) -> Option<f64> {
        self.bridge().assembly_mass(part)
    }

    /// Nothing moves in Edit, so there is nothing to push.
    fn apply_impulse(&self, _: Ref, _: [f64; 3], _: bool) {}

    fn raycast(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
        filter: &QueryFilter,
    ) -> Option<QueryHit> {
        unremembered(|| self.bridge().raycast(origin, direction, filter))
    }

    fn shapecast(
        &self,
        shape: &QueryShape,
        from: &CFrameData,
        direction: [f64; 3],
        filter: &QueryFilter,
    ) -> Option<QueryHit> {
        unremembered(|| self.bridge().shapecast(shape, from, direction, filter))
    }

    fn overlap(
        &self,
        shape: &QueryShape,
        at: &CFrameData,
        exact: bool,
        filter: &QueryFilter,
    ) -> Vec<Ref> {
        unremembered(|| self.bridge().overlap(shape, at, exact, filter))
    }

    fn engine_method(&self, class: &str, key: &str) -> bool {
        crate::engine::is_method(class, key)
    }

    fn call(
        &self,
        referent: Ref,
        class: &str,
        method: &str,
        args: Vec<Arg>,
    ) -> Result<CallReply, String> {
        // No humanoid runs in Edit: it is in no state, and asking must not
        // set its rig up as a run does.
        match (class, method) {
            ("Humanoid", "GetState") => {
                return Ok(CallReply::value(Arg::Enum {
                    enum_name: "HumanoidStateType".to_owned(),
                    item: "None".to_owned(),
                }))
            }
            ("Humanoid", "SetStateEnabled") => {
                let state = Self::state(&args)?;
                let mut disabled = self.disabled.borrow_mut();
                let off = disabled.entry(referent).or_default();
                off.retain(|s| *s != state);
                if !matches!(args.get(1), Some(Arg::Bool(true))) {
                    off.push(state);
                }
                return Ok(CallReply::default());
            }
            ("Humanoid", "GetStateEnabled") => {
                let state = Self::state(&args)?;
                let disabled = self.disabled.borrow();
                let off = disabled.get(&referent).is_some_and(|d| d.contains(&state));
                return Ok(CallReply::value(Arg::Bool(!off)));
            }
            _ => {}
        }
        self.bridge().call(referent, class, method, args)
    }

    fn engine_property(&self, referent: Ref, class: &str, key: &str) -> Option<Arg> {
        self.bridge().engine_property(referent, class, key)
    }

    fn network_owner(&self, part: Ref) -> Result<Option<Ref>, String> {
        self.bridge().network_owner(part)
    }

    fn set_network_owner(&self, part: Ref, owner: Option<Ref>, auto: bool) -> Result<(), String> {
        self.bridge().set_network_owner(part, owner, auto)
    }

    fn network_ownership_auto(&self, part: Ref) -> Result<bool, String> {
        self.bridge().network_ownership_auto(part)
    }
}
