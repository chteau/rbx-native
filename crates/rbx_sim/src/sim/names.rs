//! The names and health bars over heads, as the player sees them now.

use rbx_dom::Ref;
use rbx_lua::server::{CoreName, Physics as _, QueryFilter};

use super::Simulation;
use crate::gui::NameLabel;
use crate::own::Running;
use crate::physics::Bridge;

/// How many frames our interface keeps what it was told: each label takes a
/// look through the world for what hides it, and nobody sees a tenth of a
/// second.
const EVERY: u64 = 6;

impl Simulation {
    /// The labels `player` sees, each with the head it is over.
    pub(super) fn labels(&self, player: Ref) -> Vec<(Ref, NameLabel)> {
        let dom = self.dom.borrow();
        let Some((camera, _)) = crate::input::camera(&dom) else {
            return Vec::new();
        };
        let bridge = Bridge(self.shared.clone());
        let eye = [camera.position.x, camera.position.y, camera.position.z];
        let humanoids: Vec<Ref> = {
            let shared = self.shared.borrow();
            shared.humanoids.found().iter().copied().collect()
        };
        crate::gui::name_labels(&dom, self.db, humanoids, player, eye, &|from, to, parts| {
            let filter = QueryFilter {
                parts,
                under: Default::default(),
                include: false,
                respect_can_collide: false,
                collision_group: "Default".into(),
                max_parts: 0,
                ignore_water: true,
            };
            let direction = [0, 1, 2].map(|i| f64::from(to[i] - from[i]));
            bridge
                .raycast(from.map(f64::from), direction, &filter)
                .is_some()
        })
    }

    /// Tells our interface what is over which head, when that changed.
    pub(super) fn tell_names(&mut self, own: &mut Running) {
        let player = self.shared.borrow().players.local;
        let Some(player) = player.filter(|_| self.frame.is_multiple_of(EVERY)) else {
            return;
        };
        let players_too = self.vm.user_settings().player_names;
        let names: Vec<CoreName> = self
            .labels(player)
            .into_iter()
            .filter(|(_, label)| players_too || !label.player)
            .map(|(head, label)| CoreName {
                head,
                text: label.text,
                health: label.health,
            })
            .collect();
        if own.told_names != names {
            let changes = self.vm.core_names(&names);
            own.told_names = names;
            self.apply(changes);
        }
    }
}
