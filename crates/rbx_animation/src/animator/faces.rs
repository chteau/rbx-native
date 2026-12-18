//! Face channels through an [`Animator`]: each `FaceControls` property a
//! playing track keys, blended by the joints' rule (highest priority first,
//! equal priorities by weight, stopping once the weights reach 1). What a
//! total under 1 leaves is the neutral face, 0: a smile at half weight reads
//! 0.5 on a Roblox client whatever the channel held before.

use std::collections::BTreeMap;

use super::{local_time, rank, Animator, Track};
use crate::clip::Clip;
use crate::facs::FaceKey;
use crate::sample::sample_face_keys;

/// Every face channel `clip` keys with its keys in time order, by name.
pub(super) fn channel_keys(clip: &Clip) -> Vec<(String, Vec<(f32, FaceKey)>)> {
    let mut channels: BTreeMap<&str, Vec<(f32, FaceKey)>> = BTreeMap::new();
    for keyframe in &clip.keyframes {
        for (channel, key) in &keyframe.faces {
            channels
                .entry(channel.as_str())
                .or_default()
                .push((keyframe.time, *key));
        }
    }
    channels
        .into_iter()
        .map(|(channel, keys)| (channel.to_owned(), keys))
        .collect()
}

impl Track {
    fn face_keys(&self, channel: &str) -> Option<&[(f32, FaceKey)]> {
        let at = self
            .clip
            .faces
            .binary_search_by(|(name, _)| name.as_str().cmp(channel))
            .ok()?;
        Some(&self.clip.faces[at].1)
    }
}

impl Animator {
    /// The value (0 to 1) of every face channel a playing track keys.
    pub fn faces(&self) -> BTreeMap<String, f32> {
        let mut active: Vec<(&Track, f32)> = self
            .tracks
            .values()
            .filter(|t| t.playing && t.weight > 0. && !t.clip.faces.is_empty())
            .map(|t| (t, local_time(t)))
            .collect();
        if active.is_empty() {
            return BTreeMap::new();
        }
        active.sort_by_key(|(t, _)| std::cmp::Reverse(rank(t.priority)));
        let mut channels: Vec<&str> = active
            .iter()
            .flat_map(|(t, _)| t.clip.faces.iter().map(|(name, _)| name.as_str()))
            .collect();
        channels.sort_unstable();
        channels.dedup();

        let mut out = BTreeMap::new();
        for channel in channels {
            let (mut value, mut total) = (0., 0.);
            let mut i = 0;
            while i < active.len() && total < 1. {
                let level = rank(active[i].0.priority);
                let (mut sum, mut weight) = (0., 0.);
                while i < active.len() && rank(active[i].0.priority) == level {
                    let (track, time) = active[i];
                    if let Some(v) = track
                        .face_keys(channel)
                        .and_then(|keys| sample_face_keys(keys, time))
                    {
                        sum += v * track.weight;
                        weight += track.weight;
                    }
                    i += 1;
                }
                // Equal priorities past a total of 1 share it by weight; the
                // level takes no more than what the levels above it left.
                let take = weight.min(1. - total);
                if weight > 0. {
                    value += sum / weight * take;
                }
                total += take;
            }
            if total > 0. {
                out.insert(channel.to_owned(), value.clamp(0., 1.));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::Priority;

    fn hold(channel: &str, value: f32, priority: Priority) -> Clip {
        let mut clip = Clip {
            priority,
            ..Clip::default()
        };
        clip.set_face(0., channel, FaceKey::new(value));
        clip.set_face(1., channel, FaceKey::new(value));
        clip
    }

    fn jaw(a: &Animator) -> f32 {
        a.faces()["JawDrop"]
    }

    #[test]
    fn half_weight_leaves_the_rest_neutral() {
        let mut a = Animator::new();
        let t = a.load(hold("JawDrop", 1., Priority::Action));
        a.play(t, 0., 0.5, 1.);
        a.step(0.1);
        assert!((jaw(&a) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_higher_priority_at_full_weight_hides_the_lower() {
        let mut a = Animator::new();
        let low = a.load(hold("JawDrop", 0.2, Priority::Core));
        let high = a.load(hold("JawDrop", 0.8, Priority::Action));
        a.play(low, 0., 1., 1.);
        a.play(high, 0., 1., 1.);
        a.step(0.1);
        assert!((jaw(&a) - 0.8).abs() < 1e-5);
        a.adjust_weight(high, 0.5, 0.);
        a.step(0.1);
        assert!((jaw(&a) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn equal_priorities_share_by_weight() {
        let mut a = Animator::new();
        let one = a.load(hold("JawDrop", 0.2, Priority::Action));
        let two = a.load(hold("JawDrop", 0.8, Priority::Action));
        a.play(one, 0., 1., 1.);
        a.play(two, 0., 1., 1.);
        a.step(0.1);
        assert!((jaw(&a) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_track_without_the_channel_leaves_it_alone() {
        let mut a = Animator::new();
        let t = a.load(hold("JawDrop", 1., Priority::Action));
        a.play(t, 0., 1., 1.);
        a.step(0.1);
        assert!(!a.faces().contains_key("Pucker"));
        a.stop(t, 0.);
        a.step(0.1);
        assert!(a.faces().is_empty());
    }
}
