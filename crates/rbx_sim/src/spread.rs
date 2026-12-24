//! Reading a whole place on several threads: a big map has tens of
//! thousands of instances, and the steps that read them all (a run's first,
//! a client's, a script's first raycast) froze the game while one thread
//! did it.

/// Fewer than this and starting the threads costs more than it saves.
const WORTH_IT: usize = 2_000;
const MAX_THREADS: usize = 4;

/// `read` of each of `items`, in their order: what one thread would give,
/// sooner. On threads of its own, not a rayon pool: reading a mesh holds
/// its cache's lock over parallel work, and a pool's thread waiting there
/// could pick up another read that wants the same lock.
pub(crate) fn map<T: Send, R: Send>(items: Vec<T>, read: impl Fn(T) -> R + Sync) -> Vec<R> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    map_on((cores / 2).clamp(1, MAX_THREADS), items, read)
}

fn map_on<T: Send, R: Send>(
    threads: usize,
    mut items: Vec<T>,
    read: impl Fn(T) -> R + Sync,
) -> Vec<R> {
    if threads < 2 || items.len() < WORTH_IT {
        return items.into_iter().map(read).collect();
    }
    let share = items.len().div_ceil(threads);
    let mut shares = Vec::new();
    while items.len() > share {
        shares.push(items.split_off(items.len() - share));
    }
    let read = &read;
    std::thread::scope(|scope| {
        // The first share stays on this thread; the rest were cut from the
        // end, so the last one is the next in order.
        let running: Vec<_> = (shares.into_iter().rev())
            .map(|share| scope.spawn(move || share.into_iter().map(read).collect::<Vec<R>>()))
            .collect();
        let mut all: Vec<R> = items.into_iter().map(read).collect();
        for thread in running {
            match thread.join() {
                Ok(share) => all.extend(share),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        all
    })
}

#[cfg(test)]
mod tests {
    use super::{map_on, WORTH_IT};

    #[test]
    fn everything_is_read_once_and_in_order() {
        for len in [0, 1, WORTH_IT - 1, WORTH_IT, WORTH_IT + 1, 10_007] {
            for threads in 1..=5 {
                let read = map_on(threads, (0..len).collect(), |n| n * 2);
                assert_eq!(read, (0..len).map(|n| n * 2).collect::<Vec<_>>());
            }
        }
    }
}
