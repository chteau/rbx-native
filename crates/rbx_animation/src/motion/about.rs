//! A rig in words: what somebody has to know to pose it without seeing it.

use super::body::Body;
use super::limb::Limb;

impl Body<'_> {
    /// Its bones, where they turn and what they carry, a line each.
    pub fn told(&self) -> String {
        let mut said = format!(
            "It stands {:.2} studs tall, its ground at Y {:.2}. In studs from its root, X to its \
             right, -Z ahead:\n",
            self.tall, self.ground
        );
        for (i, joint) in self.rig.joints.iter().enumerate() {
            // No "-0.00".
            let at = (self.pivot(i, &self.rest) * 100.0).round() / 100.0 + glam::Vec3::ZERO;
            let size = self.sizes.get(&joint.part1).copied().unwrap_or_default();
            said.push_str(&format!(
                "- {}, on {}, turns about [{:.2}, {:.2}, {:.2}], {:.2} x {:.2} x {:.2}{}\n",
                self.rig.part_name(joint.part1),
                self.rig.part_name(joint.part0),
                at.x,
                at.y,
                at.z,
                size.x,
                size.y,
                size.z,
                match Limb::new(self, i) {
                    Ok(_) => ", can `reach`",
                    Err(_) => "",
                }
            ));
        }
        said
    }
}
