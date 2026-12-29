//! How smoothly a game runs, once a second on standard output: what a
//! developer reads on a slow machine, where the menu's own number only counts
//! the game's steps.

use std::time::{Duration, Instant};

/// Set to anything, it turns this on.
pub(crate) const VARIABLE: &str = "RBXPLAYER_STATS";

pub(crate) struct Stats {
    since: Instant,
    last: Instant,
    pictures: u32,
    /// The longest anybody waited for the next picture.
    longest: Duration,
    /// Bringing the picture up to what the game's steps changed.
    taking: Duration,
    drawing: Duration,
    showing: Duration,
    /// Steps of the game taken in.
    steps: u32,
}

/// One picture on its way to the screen.
pub(crate) struct Picture {
    pub(crate) started: Instant,
    pub(crate) drawn: Instant,
    /// What the last one timed took the graphics card.
    pub(crate) card: Option<Duration>,
    pub(crate) level: u8,
}

/// What the game's own steps cost, on the thread that makes them.
#[derive(Default)]
pub(crate) struct Steps {
    since: Option<Instant>,
    steps: u32,
    busy: Duration,
    longest: Duration,
    phases: Vec<(bool, &'static str, Duration)>,
}

/// Phases a line names, the longest first.
const NAMED: usize = 8;

impl Steps {
    pub(crate) fn asked() -> Option<Steps> {
        std::env::var_os(VARIABLE).map(|_| Steps::default())
    }

    /// Runs one `step`, and says how they went once a second.
    pub(crate) fn time<T>(&mut self, step: impl FnOnce() -> T) -> T {
        rbx_sim::laps::start();
        let started = Instant::now();
        let done = step();
        let now = Instant::now();
        let took = now - started;
        self.steps += 1;
        self.busy += took;
        self.longest = self.longest.max(took);
        for (client, phase, took) in rbx_sim::laps::take() {
            let known =
                |(whose, name, _): &&mut (bool, &str, Duration)| *whose == client && *name == phase;
            match self.phases.iter_mut().find(known) {
                Some((.., all)) => *all += took,
                None => self.phases.push((client, phase, took)),
            }
        }
        if now - *self.since.get_or_insert(now) >= Duration::from_secs(1) {
            println!("{}", self.line());
            *self = Steps {
                since: Some(now),
                ..Steps::default()
            };
        }
        done
    }

    fn line(&mut self) -> String {
        self.phases
            .sort_by_key(|(.., took)| std::cmp::Reverse(*took));
        let each = |time: Duration| time.as_secs_f64() * 1000. / f64::from(self.steps.max(1));
        let phases: Vec<String> = (self.phases.iter().take(NAMED))
            .map(|(client, phase, took)| {
                let whose = if *client { "client " } else { "" };
                format!("{whose}{phase} {:.1}", each(*took))
            })
            .collect();
        format!(
            "stats: a step takes {:.1} ms, {:.0} the longest: {}",
            each(self.busy),
            self.longest.as_secs_f64() * 1000.,
            phases.join(", ")
        )
    }
}

impl Stats {
    pub(crate) fn asked() -> Option<Stats> {
        std::env::var_os(VARIABLE).map(|_| Stats::new(Instant::now()))
    }

    fn new(now: Instant) -> Stats {
        Stats {
            since: now,
            last: now,
            pictures: 0,
            longest: Duration::ZERO,
            taking: Duration::ZERO,
            drawing: Duration::ZERO,
            showing: Duration::ZERO,
            steps: 0,
        }
    }

    /// The picture took `took` to follow a step of the game.
    pub(crate) fn stepped(&mut self, took: Duration) {
        self.steps += 1;
        self.taking += took;
    }

    /// `picture` is on the screen now.
    pub(crate) fn shown(&mut self, picture: &Picture) {
        if let Some(line) = self.count(picture, Instant::now()) {
            println!("{line}");
        }
    }

    fn count(&mut self, picture: &Picture, now: Instant) -> Option<String> {
        self.pictures += 1;
        self.longest = self.longest.max(now - self.last);
        self.drawing += picture.drawn - picture.started;
        self.showing += now - picture.drawn;
        self.last = now;
        let span = now - self.since;
        if span < Duration::from_secs(1) {
            return None;
        }
        let ms = |time: Duration| time.as_secs_f64() * 1000.;
        let (each, second) = (f64::from(self.pictures), span.as_secs_f64());
        let card = picture
            .card
            .map_or("?".into(), |card| format!("{:.1}", ms(card)));
        let line = format!(
            "stats: {:.0} pictures and {:.0} steps a second, {:.0} ms the longest wait; a picture takes {:.1} ms to change, {:.1} to draw, {card} on the card, {:.1} to show; level {}",
            each / second,
            f64::from(self.steps) / second,
            ms(self.longest),
            ms(self.taking) / each,
            ms(self.drawing) / each,
            ms(self.showing) / each,
            picture.level,
        );
        *self = Stats::new(now);
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_named_by_what_took_them_the_longest() {
        let ms = Duration::from_millis;
        let mut steps = Steps {
            steps: 2,
            busy: ms(20),
            longest: ms(14),
            phases: vec![(false, "physics", ms(3)), (true, "scripts", ms(12))],
            ..Steps::default()
        };
        assert_eq!(
            steps.line(),
            "stats: a step takes 10.0 ms, 14 the longest: client scripts 6.0, physics 1.5"
        );
    }

    #[test]
    fn a_second_of_pictures_makes_a_line() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let picture = |started, drawn| Picture {
            started: at(started),
            drawn: at(drawn),
            card: Some(Duration::from_micros(5250)),
            level: 9,
        };
        let mut stats = Stats::new(start);
        stats.stepped(Duration::from_millis(6));
        assert_eq!(stats.count(&picture(90, 94), at(100)), None);
        assert_eq!(stats.count(&picture(490, 492), at(500)), None);
        assert_eq!(
            stats.count(&picture(990, 993), at(1000)).unwrap(),
            "stats: 3 pictures and 1 steps a second, 500 ms the longest wait; a picture takes 2.0 ms to change, 3.0 to draw, 5.2 on the card, 7.0 to show; level 9"
        );
        assert_eq!(stats.count(&picture(1010, 1012), at(1020)), None);
    }
}
