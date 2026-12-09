//! Instance stitching (creator-docs `projects/server-authority/techniques`):
//! what bound functions make on a Server Authority client stands until the
//! server's state for its frame comes, then the server's copy takes its
//! place, or it goes if the server made none (the InstanceStitching
//! golden: the server's copy arrives, then the client's own goes, in one
//! frame; with no copy the client's own goes then).

use rbx_dom::Ref;

use super::super::Simulation;

impl Simulation {
    /// What the server's bound functions made since the last call, by
    /// stitch id: for its clients.
    pub(crate) fn take_created(&mut self) -> Vec<(u64, Ref)> {
        std::mem::take(&mut self.created)
    }

    /// What this frame's bound functions made and left in the DataModel:
    /// the server tells its clients, a client waits to hear of it.
    pub(super) fn note_made(&mut self, client: bool) {
        let made: Vec<(Ref, u64)> = {
            let mut made = self.vm.take_made();
            let dom = self.dom.borrow();
            made.retain(|(r, _)| dom.in_tree(*r));
            made
        };
        if client {
            let mut ids: Vec<u64> = made.iter().map(|(_, id)| *id).collect();
            ids.sort_unstable();
            ids.dedup();
            self.predictor.tally.collisions[1] += (made.len() - ids.len()) as u64;
            let frame = self.frame;
            self.predictor
                .made
                .extend(made.into_iter().map(|(r, id)| (frame, id, r)));
        } else {
            self.created.extend(made.into_iter().map(|(r, id)| (id, r)));
        }
    }

    /// A client's instance made in a bound function goes: the server's
    /// state says it made none, or the server's copy took its place.
    pub(super) fn drop_made(&mut self, own: Ref) {
        if self.dom.borrow().in_tree(own) {
            self.dom.borrow_mut().unparent(own);
            self.flush();
        }
        if self.dom.borrow().get(own).is_some() {
            self.destroy(own);
        }
    }

    /// The server's copies that arrived take the place of a client's own
    /// instances (see [`Self::reconcile`]).
    pub(crate) fn stitch_arrived(&mut self) {
        let arrived: Vec<Ref> = {
            let dom = self.dom.borrow();
            let mut arrived = Vec::new();
            self.predictor.stitching.retain(|&(own, theirs)| {
                let here = dom.get(theirs).is_some();
                if here {
                    arrived.push(own);
                }
                !here
            });
            arrived
        };
        self.predictor.tally.stitched += arrived.len() as u64;
        for own in arrived {
            self.drop_made(own);
        }
    }
}
