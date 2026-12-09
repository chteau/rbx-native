//! A Server Authority client's numbers for the editor's visualizer (see
//! [`crate::authority::AuthorityStats`]).

use rbx_dom::{Ref, Variant};

use super::super::Simulation;
use crate::authority::{AuthorityStats, Mispredicted, Misprediction, Snapshot};

impl Simulation {
    /// The timeline's entry for a misprediction found when the server's
    /// state for `frame` came: each instance of `wrong` where this client
    /// had it and where the server did.
    pub(super) fn misprediction(
        &self,
        frame: u64,
        wrong: &[Ref],
        mine: &Snapshot,
        server: &Snapshot,
    ) -> Misprediction {
        let dom = self.dom.borrow();
        let instances = wrong
            .iter()
            .filter_map(|r| {
                let instance = dom.get(*r)?;
                let size = match instance.properties().get("Size") {
                    Some(Variant::Vector3(v)) => [v.x, v.y, v.z],
                    _ => [0.0; 3],
                };
                let at = |s: &Snapshot| s.poses.get(r).map(|p| p.cframe);
                let here = match instance.properties().get("CFrame") {
                    Some(Variant::CFrame(cf)) => Some(*cf),
                    _ => None,
                };
                Some(Mispredicted {
                    name: instance.name().to_owned(),
                    predicted: at(mine).or(here)?,
                    server: at(server).or(here)?,
                    size,
                })
            })
            .collect();
        Misprediction {
            server_step: frame,
            client_step: self.frame,
            instances,
        }
    }

    /// This client's side of the visualizer's numbers: none unless it runs
    /// Server Authority. The server's side (inputs, offset) is the
    /// session's to add.
    pub(crate) fn authority_stats(&self) -> Option<AuthorityStats> {
        let shared = self.shared.borrow();
        if !(shared.prediction.on && shared.prediction.client) {
            return None;
        }
        let predicted = shared
            .prediction
            .predicted
            .union(&shared.ownership.owned)
            .count();
        drop(shared);
        let tally = &self.predictor.tally;
        let (resim_steps, max_resim_steps) = tally.resims();
        Some(AuthorityStats {
            prediction: tally.prediction(),
            predicted,
            resim_steps,
            max_resim_steps,
            radius: self.radius.studs(),
            stitched: tally.stitched,
            expired: tally.expired,
            server_only: tally.server_only,
            live: self.predictor.made.len() + self.predictor.stitching.len(),
            collisions: tally.collisions,
            mispredictions: tally.mispredictions.iter().cloned().collect(),
            ..Default::default()
        })
    }

    /// The visualizer's Clear: the tallies start again.
    pub(crate) fn clear_authority_stats(&mut self) {
        self.predictor.tally = Default::default();
    }
}
