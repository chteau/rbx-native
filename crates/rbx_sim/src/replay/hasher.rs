//! The frame hashes of a run being recorded, worked out on a thread of their
//! own: with a crowd, putting a frame's thousands of changes in order took
//! longer than reading them, and no frame waits for the hash of another.

use std::sync::mpsc::{sync_channel, SyncSender};
use std::thread::JoinHandle;

use super::hash::Traced;
use super::FrameHash;

/// Frames waiting for their hash before the run waits for the hasher: what
/// a frame changed is a few hundred KB when a fight is on.
const AHEAD: usize = 30;

enum Job {
    /// What a frame did to each peer, and how many frames it counts as.
    Frame(Vec<Traced>, u64),
    /// Someone wants the hashes so far.
    Read(SyncSender<Vec<FrameHash>>),
}

/// Every frame's hash, from the first.
pub(super) enum Frames {
    /// Worked out at once: a replay compares each as it goes.
    Here(Vec<FrameHash>),
    Aside(Option<Hasher>),
}

pub(super) struct Hasher {
    jobs: SyncSender<Job>,
    thread: JoinHandle<Vec<FrameHash>>,
}

impl Hasher {
    fn start() -> Option<Hasher> {
        let (jobs, todo) = sync_channel(AHEAD);
        let thread = std::thread::Builder::new()
            .name("recording".into())
            .spawn(move || {
                let mut frames = Vec::new();
                for job in todo {
                    match job {
                        Job::Frame(peers, times) => add(&mut frames, &peers, times),
                        Job::Read(answer) => drop(answer.send(frames.clone())),
                    }
                }
                frames
            })
            .ok()?;
        Some(Hasher { jobs, thread })
    }
}

fn add(frames: &mut Vec<FrameHash>, peers: &[Traced], times: u64) {
    let hash = FrameHash(peers.iter().map(Traced::hash).collect());
    frames.extend((0..times).map(|_| hash.clone()));
}

impl Frames {
    pub(super) fn aside() -> Frames {
        Frames::Aside(None)
    }

    /// The frame that just ended, counting as `times` of them. What it did
    /// to each peer comes back if it was hashed here.
    pub(super) fn push(&mut self, peers: Vec<Traced>, times: u64) -> Vec<Traced> {
        if let Frames::Aside(None) = self {
            *self = match Hasher::start() {
                Some(hasher) => Frames::Aside(Some(hasher)),
                None => Frames::Here(Vec::new()),
            };
        }
        match self {
            Frames::Here(frames) => {
                add(frames, &peers, times);
                peers
            }
            Frames::Aside(hasher) => {
                let jobs = hasher.as_ref().map(|h| &h.jobs);
                let sent = jobs.map(|jobs| jobs.send(Job::Frame(peers, times)));
                debug_assert!(sent.is_some_and(|sent| sent.is_ok()), "the hasher is gone");
                Vec::new()
            }
        }
    }

    pub(super) fn last(&self) -> Option<&FrameHash> {
        match self {
            Frames::Here(frames) => frames.last(),
            Frames::Aside(_) => None,
        }
    }

    /// The hashes so far.
    pub(super) fn all(&self) -> Vec<FrameHash> {
        match self {
            Frames::Here(frames) => frames.clone(),
            Frames::Aside(None) => Vec::new(),
            Frames::Aside(Some(hasher)) => {
                let (answer, wait) = sync_channel(1);
                let _ = hasher.jobs.send(Job::Read(answer));
                wait.recv().unwrap_or_default()
            }
        }
    }

    /// [`Frames::all`], moved out: the run is over.
    pub(super) fn take(&mut self) -> Vec<FrameHash> {
        match self {
            Frames::Here(frames) => std::mem::take(frames),
            Frames::Aside(hasher) => match hasher.take() {
                Some(Hasher { jobs, thread }) => {
                    drop(jobs);
                    thread.join().unwrap_or_default()
                }
                None => Vec::new(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::hash::PathBook;
    use super::*;
    use rbx_dom::{Variant, WeakDom};

    /// A run read off as it goes gives the hashes it would have given at
    /// once, however often they are asked for on the way.
    #[test]
    fn the_hashes_are_the_same_worked_out_here_or_aside() {
        let mut dom = WeakDom::new();
        let folder = dom.new_instance("Folder", "Crowd", None);
        let parts: Vec<_> = (0..20)
            .map(|n| dom.new_instance("Part", &format!("P{}", n % 7), Some(folder)))
            .collect();
        let (mut here, mut aside) = (Frames::Here(Vec::new()), Frames::aside());
        let mut kept = PathBook::default();
        for frame in 0..90_usize {
            for (n, part) in parts.iter().enumerate().skip(frame % 3) {
                let value = Variant::Float32((frame * n) as f32);
                let _ = dom.set_property(*part, "Transparency", value);
            }
            // Names and parents change under paths already known.
            match frame % 30 {
                10 => drop(dom.set_name(folder, &format!("Crowd{frame}"))),
                20 => dom.set_parent(parts[3], Some(parts[frame % 3])),
                _ => {}
            }
            let changes = dom.take_changes();
            // Read with paths kept since the start, and with fresh ones.
            for (frames, book) in [
                (&mut here, &mut PathBook::default()),
                (&mut aside, &mut kept),
            ] {
                let read = Traced::read(&dom, book, changes.clone(), parts.iter().copied());
                frames.push(vec![read], 1 + frame as u64 % 2);
            }
            if frame == 40 {
                assert_eq!(here.all(), aside.all());
            }
        }
        assert_eq!(here.all().len(), 135);
        assert_eq!(here.take(), aside.take());
    }
}
