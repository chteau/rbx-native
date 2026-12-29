//! The voices a system comes with, for the languages ours don't speak. Each
//! system has its own way behind [`Voice`]; all of them give the sound back
//! instead of playing it, so it goes through the game's own mixer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

use super::Line;
use crate::audio::Clip;

#[cfg(target_os = "linux")]
#[path = "system/linux.rs"]
mod platform;
#[cfg(target_os = "android")]
#[path = "system/android.rs"]
mod platform;
#[cfg(target_os = "ios")]
#[path = "system/ios.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "system/macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "system/windows.rs"]
mod platform;

/// The game waits for the voice this long, then does without. A line takes
/// some hundredths of a second; only a phone's first one takes longer.
const PATIENCE: Duration = Duration::from_millis(1500);
/// As many characters as Roblox speaks. Players may have written them.
const MOST: usize = 300;

/// What to say.
pub(super) struct Words {
    /// One line, nothing but text.
    pub text: String,
    /// `fr-FR`.
    pub language: &'static str,
    // The others are only asked for a language: `say` lists no more.
    #[cfg_attr(
        not(any(windows, target_os = "linux", target_os = "ios")),
        allow(dead_code)
    )]
    pub female: bool,
    /// 1 is the voice's own.
    pub speed: f32,
}

impl Words {
    /// `fr`.
    #[allow(dead_code)] // Not every system goes by it.
    fn short(&self) -> &'static str {
        &self.language[..2]
    }

    /// How well a voice of `language` that is a woman's, or isn't, would
    /// say this: the more, the better. First by country, then by whose it
    /// is. `None` for one that speaks another language.
    #[cfg(any(test, windows, target_os = "ios"))]
    fn fit(&self, language: &str, female: Option<bool>) -> Option<(bool, bool)> {
        let speaks = language.split('-').next() == Some(self.short());
        speaks.then(|| (language == self.language, female == Some(self.female)))
    }
}

pub(super) trait Voice {
    /// `None` when it doesn't speak the language, or anything goes wrong.
    fn say(&mut self, words: &Words) -> Option<Clip>;
}

/// The languages of Roblox's voices, as its documentation has them: 101 and
/// 102 are Spanish, 201 and 202 German. Below 100 all are English.
const LANGUAGES: [&str; 10] = [
    "es-ES", "de-DE", "it-IT", "fr-FR", "zh-CN", "hi-IN", "ja-JP", "ar-SA", "ko-KR", "pt-BR",
];

/// `line` for a system's voice; `None` when it is ours to say.
fn words(line: &Line, speed: f32) -> Option<Words> {
    let id: usize = line.voice.trim().parse().ok()?;
    let language = LANGUAGES.get((id / 100).checked_sub(1)?)?;
    let text: String = line.text.chars().take(MOST).collect();
    let text: Vec<&str> = (text.split(|c: char| c.is_control() || c.is_whitespace()))
        .filter(|word| !word.is_empty())
        .collect();
    Some(Words {
        text: text.join(" "),
        language,
        female: id.is_multiple_of(2),
        speed,
    })
}

/// `line` in a system's voice. Without one for the language, `None`.
pub(super) fn speak(line: &Line) -> Option<Clip> {
    // Higher and slower at once is lower and faster, played back faster:
    // so any voice has a pitch, also one that can't change it.
    let pitch = 2f32.powf(line.pitch.clamp(-12.0, 12.0) / 12.0);
    let speed = line.speed.clamp(0.25, 4.0) / pitch;
    let words = words(line, speed)?;
    let mut clip = worker()?.ask(words)?;
    clip.rate = (clip.rate as f32 * pitch).round() as u32;
    (!clip.samples.is_empty() && clip.rate > 0).then_some(clip)
}

type Asked = (Words, mpsc::Sender<Option<Clip>>);

/// The voice's own thread: a system's voice may take its time, or never
/// answer.
struct Worker {
    ask: Mutex<mpsc::Sender<Asked>>,
    busy: Arc<AtomicBool>,
}

impl Worker {
    fn open(voice: impl FnOnce() -> Box<dyn Voice> + Send + 'static) -> Option<Worker> {
        let (ask, asked) = mpsc::channel::<Asked>();
        let busy = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&busy);
        let thread = std::thread::Builder::new().name("voice".into());
        let run = move || {
            let mut voice = voice();
            for (words, answer) in asked {
                let clip = voice.say(&words);
                done.store(false, Ordering::Release);
                let _ = answer.send(clip);
            }
        };
        thread.spawn(run).ok()?;
        Some(Worker {
            ask: Mutex::new(ask),
            busy,
        })
    }

    fn ask(&self, words: Words) -> Option<Clip> {
        // Still at a line nobody waits for any more.
        if self.busy.swap(true, Ordering::AcqRel) {
            return None;
        }
        let (answer, answered) = mpsc::channel();
        let ask = rbx_dom::editable::lock(&self.ask);
        ask.send((words, answer)).ok()?;
        drop(ask);
        answered.recv_timeout(PATIENCE).ok()?
    }
}

fn worker() -> Option<&'static Worker> {
    static WORKER: OnceLock<Option<Worker>> = OnceLock::new();
    WORKER.get_or_init(open).as_ref()
}

#[cfg(any(
    windows,
    target_os = "linux",
    target_os = "macos",
    target_os = "android",
    target_os = "ios"
))]
fn open() -> Option<Worker> {
    Worker::open(|| Box::new(platform::Platform::default()))
}

#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "macos",
    target_os = "android",
    target_os = "ios"
)))]
fn open() -> Option<Worker> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(voice: &str, text: &str) -> Line {
        Line {
            text: text.into(),
            voice: voice.into(),
            pitch: 0.0,
            speed: 1.0,
        }
    }

    #[test]
    fn the_voice_id_says_the_language() {
        let spoken = |id: &str| words(&line(id, "a"), 1.0).map(|w| (w.language, w.female));
        assert_eq!(spoken("401"), Some(("fr-FR", false)));
        assert_eq!(spoken(" 1002 "), Some(("pt-BR", true)));
        for ours in ["1", "11", "1101", "", "rbxassetid://401"] {
            assert_eq!(spoken(ours), None, "{ours}");
        }
    }

    #[test]
    fn the_country_counts_more_than_whose_voice_it_is() {
        // Every one there is, best first: 402 asks for a woman from France.
        let words = words(&line("402", "a"), 1.0).unwrap();
        let ranked = [
            ("fr-FR", Some(true)),
            ("fr-FR", None),
            ("fr-CA", Some(true)),
            ("fr-CA", Some(false)),
        ];
        let fits = ranked.map(|(language, female)| words.fit(language, female).unwrap());
        assert!(fits.is_sorted_by(|a, b| a > b), "{fits:?}");
        assert_eq!(words.fit("fr-FR", Some(false)), words.fit("fr-FR", None));
        for other in ["en-US", "frr-DE", ""] {
            assert_eq!(words.fit(other, Some(true)), None, "{other}");
        }
    }

    #[test]
    fn what_players_wrote_is_one_short_line() {
        let said = words(&line("401", "a\n.\nQUIT\r\n\0b"), 1.0).unwrap();
        assert_eq!(said.text, "a . QUIT b");
        let long = words(&line("401", &"é".repeat(5000)), 1.0).unwrap();
        assert_eq!(long.text.chars().count(), MOST);
    }

    /// Answers once told to.
    struct Slow(mpsc::Receiver<()>);

    impl Voice for Slow {
        fn say(&mut self, _: &Words) -> Option<Clip> {
            self.0.recv().ok()?;
            Some(Clip {
                samples: vec![0.5],
                channels: 1,
                rate: 8000,
            })
        }
    }

    #[test]
    fn a_voice_that_hangs_is_left_alone_until_it_is_back() {
        let (go, wait) = mpsc::channel();
        let worker = Worker::open(move || Box::new(Slow(wait))).unwrap();
        let say = || worker.ask(words(&line("401", "a"), 1.0).unwrap());
        assert!(say().is_none(), "it hangs");
        let began = std::time::Instant::now();
        assert!(say().is_none());
        assert!(began.elapsed() < PATIENCE / 2, "not waited for again");
        go.send(()).unwrap();
        while worker.busy.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
        go.send(()).unwrap();
        assert_eq!(say().unwrap().samples, [0.5]);
    }
}
