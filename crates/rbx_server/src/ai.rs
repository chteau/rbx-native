//! Text a model writes for the game's scripts (`TextGenerator`), asked for
//! by the server and never by a player's copy: the key stays here.
//!
//! A player's words go to another company only once that player agreed to
//! it, to that company by name. What they said is kept, and they can change
//! it in the menu.

pub mod settings;
mod speak;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rbx_lua::server::{TextAnswer, TextAsk, TextModel};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::log::Log;
use crate::outside::{Internet, Outside};
use crate::random;
use crate::rate::Rate;
use settings::Settings;
use speak::{By, Request};

const FILE: &str = "ai.json";
/// How long a script waits for a player to say yes or no.
const ANSWERS: Duration = Duration::from_secs(60);
/// Requests under way at once, for the whole server.
const MOST_AT_ONCE: usize = 32;
/// Conversations go this long after their last word, or when there are more
/// than this, or longer ones.
const REMEMBERS: Duration = Duration::from_secs(2 * 3600);
const MOST_TALKS: usize = 1_000;
const MOST_TURNS: usize = 40;
const MOST_LETTERS: usize = 32_000;
/// For the parts of a request the developer writes.
const MOST_SYSTEM: usize = 16_000;

/// What is kept on disk.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// What each player said, and about which company.
    agreed: BTreeMap<i64, Said>,
    /// The day the numbers below are of, since 1970.
    day: u64,
    total: u32,
    each: BTreeMap<i64, u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Said {
    to: String,
    yes: bool,
}

struct Talk {
    turns: VecDeque<(By, String)>,
    last: Instant,
}

struct Inner {
    kept: Kept,
    /// Something in `kept` isn't on disk yet.
    unsaved: bool,
    talks: HashMap<String, Talk>,
    minute: Rate<i64>,
    under_way: usize,
    /// For the rooms' scripts (`own/Doorman.luau`).
    words: Vec<(u32, Value)>,
}

pub struct Ai {
    settings: Settings,
    key: Option<String>,
    file: PathBuf,
    outside: Box<dyn Outside>,
    log: Arc<Log>,
    inner: Mutex<Inner>,
    /// A player said yes or no.
    said: Condvar,
}

impl std::fmt::Debug for Ai {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ai(..)")
    }
}

/// The writer one room's scripts have.
#[derive(Debug)]
pub struct ForRoom {
    pub ai: Arc<Ai>,
    pub room: u32,
}

impl TextModel for ForRoom {
    fn write(&self, ask: &TextAsk) -> Result<TextAnswer, String> {
        self.ai.write(self.room, ask)
    }
}

fn today() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs() / 86_400)
}

impl Ai {
    /// `None` when `[ai]` isn't filled in.
    pub fn open(
        settings: &Settings,
        key: Option<String>,
        saves: &Path,
        log: Arc<Log>,
    ) -> Result<Option<Arc<Ai>>, String> {
        if !settings.on() {
            return Ok(None);
        }
        let outside = Internet::new(Duration::from_secs(settings.seconds));
        Ai::with(settings, key, saves, log, Box::new(outside)).map(|ai| Some(Arc::new(ai)))
    }

    fn with(
        settings: &Settings,
        key: Option<String>,
        saves: &Path,
        log: Arc<Log>,
        outside: Box<dyn Outside>,
    ) -> Result<Ai, String> {
        let file = saves.join(FILE);
        let kept = match std::fs::read(&file) {
            // Without it nobody agreed to anything, which is safe.
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Kept::default(),
            Err(why) => return Err(format!("{} can't be read: {why}", file.display())),
        };
        let per_minute = settings.per_minute as usize;
        Ok(Ai {
            settings: settings.clone(),
            key,
            file,
            outside,
            log,
            inner: Mutex::new(Inner {
                kept,
                unsaved: false,
                talks: HashMap::new(),
                minute: Rate::new(per_minute, Duration::from_secs(60)),
                under_way: 0,
                words: Vec::new(),
            }),
            said: Condvar::new(),
        })
    }

    pub fn company(&self) -> &str {
        &self.settings.company
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `user` agreed: `None` when they weren't asked, or it was
    /// about somebody else.
    fn agreed(&self, inner: &Inner, user: i64) -> Option<bool> {
        let said = inner.kept.agreed.get(&user)?;
        (said.to == self.settings.company).then_some(said.yes)
    }

    fn status(&self, inner: &Inner, user: i64) -> Value {
        json!({ "what": "Agreed", "user": user, "yes": self.agreed(inner, user) })
    }

    /// What a room's scripts hear of `user`, who is about to be in it.
    pub fn came(&self, user: i64) -> Value {
        self.status(&self.lock(), user)
    }

    /// `user` said whether their words may go to the company.
    pub fn agree(&self, room: u32, user: i64, yes: bool) {
        let mut inner = self.lock();
        let said = Said {
            to: self.settings.company.clone(),
            yes,
        };
        inner.kept.agreed.insert(user, said);
        inner.unsaved = true;
        let status = self.status(&inner, user);
        inner.words.push((room, status));
        self.said.notify_all();
    }

    /// Nothing of `user` any more: they deleted their account.
    pub fn forget(&self, user: i64) {
        let mut inner = self.lock();
        let gone = inner.kept.agreed.remove(&user).is_some();
        let gone = inner.kept.each.remove(&user).is_some() || gone;
        inner.unsaved |= gone;
        inner.minute.forget(&user);
    }

    /// What there is to tell `room` since the last time.
    pub fn heard(&self, room: u32) -> Vec<Value> {
        let mut inner = self.lock();
        let words = std::mem::take(&mut inner.words).into_iter();
        let (mine, others): (Vec<_>, Vec<_>) = words.partition(|(to, _)| *to == room);
        inner.words = others;
        mine.into_iter().map(|(_, word)| word).collect()
    }

    /// Writes what changed since the last time. Takes as long as the disk
    /// does: not for a room's own thread.
    pub fn save(&self) -> std::io::Result<()> {
        let bytes = {
            let mut inner = self.lock();
            if !std::mem::take(&mut inner.unsaved) {
                return Ok(());
            }
            serde_json::to_vec(&inner.kept)?
        };
        crate::keep::whole(&self.file, &bytes).inspect_err(|_| self.lock().unsaved = true)
    }

    fn write(&self, room: u32, ask: &TextAsk) -> Result<TextAnswer, String> {
        let settings = &self.settings;
        for (name, text, most) in [
            ("UserPrompt", &ask.prompt, settings.longest_prompt),
            ("SystemPrompt", &ask.system, MOST_SYSTEM),
            ("JsonSchema", &ask.schema, MOST_SYSTEM),
        ] {
            if text.chars().count() > most {
                return Err(format!(
                    "GenerateTextAsync: {name} is longer than {most} characters"
                ));
            }
        }
        let schema = match ask.schema.as_str() {
            "" => None,
            text => {
                let read = serde_json::from_str::<Value>(text).ok();
                let object = read.filter(Value::is_object);
                Some(object.ok_or("GenerateTextAsync: JsonSchema isn't a JSON object")?)
            }
        };
        self.permitted(room, &ask.players)?;
        let turns = {
            let mut inner = self.lock();
            self.count(&mut inner, &ask.players)?;
            inner.under_way += 1;
            self.turns(&mut inner, ask)
        };
        let most = match ask.most {
            0 => settings.longest_answer,
            most => most.min(settings.longest_answer),
        };
        let written = self.request(&Request {
            system: &ask.system,
            said: &turns,
            schema,
            most,
            temperature: ask.temperature,
            top: ask.top,
            seed: ask.seed,
        });
        let mut inner = self.lock();
        inner.under_way -= 1;
        let said = written?;
        let context = inner.remember(turns, &said.text);
        // So the players it is for can report it.
        for user in &ask.players {
            let word = json!({ "what": "Answer", "user": user, "text": said.text });
            inner.words.push((room, word));
        }
        Ok(TextAnswer {
            text: said.text,
            context,
            model: match said.model.as_str() {
                "" => settings.model.clone(),
                _ => said.model,
            },
        })
    }

    /// Waits until everybody in `players` said yes, asking who wasn't yet.
    fn permitted(&self, room: u32, players: &[i64]) -> Result<(), String> {
        let company = &self.settings.company;
        let until = Instant::now() + ANSWERS;
        let mut inner = self.lock();
        let open = |inner: &Inner| {
            let all = players.iter();
            all.copied()
                .filter(|user| self.agreed(inner, *user).is_none())
                .collect::<Vec<_>>()
        };
        for user in open(&inner) {
            inner
                .words
                .push((room, json!({ "what": "Ask", "user": user })));
        }
        loop {
            if let Some(user) = (players.iter()).find(|u| self.agreed(&inner, **u) == Some(false)) {
                return Err(format!(
                    "GenerateTextAsync: player {user} didn't allow their words to go to {company}"
                ));
            }
            if open(&inner).is_empty() {
                return Ok(());
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!(
                    "GenerateTextAsync: not every player said yet whether their words may go to \
                     {company}. Set the attribute Player to say whose words they are, or to 0 if \
                     no player wrote them"
                ));
            }
            let woken = self.said.wait_timeout(inner, left);
            inner = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// One more request for `players`, if there is one left.
    fn count(&self, inner: &mut Inner, players: &[i64]) -> Result<(), String> {
        let settings = &self.settings;
        let no = |why: &str| Err(format!("GenerateTextAsync: {why}"));
        if inner.under_way >= MOST_AT_ONCE {
            return no("too many requests, try again later");
        }
        let day = today();
        if inner.kept.day != day {
            inner.kept.day = day;
            inner.kept.total = 0;
            inner.kept.each.clear();
        }
        if inner.kept.total >= settings.day_total {
            return no("the game has used up its requests for today");
        }
        let used = |user: &i64| inner.kept.each.get(user).copied().unwrap_or(0);
        if players.iter().any(|user| used(user) >= settings.per_day) {
            return no("this player has used up their requests for today");
        }
        // Everybody's share when it's for all of them, the game's own when
        // it's for nobody.
        let now = Instant::now();
        let mut may = true;
        for user in players {
            may &= inner.minute.allow(*user, now);
        }
        if !may {
            return no("too many requests, try again in a minute");
        }
        for user in players {
            *inner.kept.each.entry(*user).or_default() += 1;
        }
        inner.kept.total += 1;
        inner.unsaved = true;
        Ok(())
    }

    /// The conversation `ask` goes on with, and what it adds to it.
    fn turns(&self, inner: &mut Inner, ask: &TextAsk) -> Vec<(By, String)> {
        let now = Instant::now();
        inner
            .talks
            .retain(|_, talk| now.saturating_duration_since(talk.last) < REMEMBERS);
        // One that is gone, or never was, starts over.
        let talk = inner.talks.get(&ask.context);
        let mut turns: Vec<_> = talk.into_iter().flat_map(|t| t.turns.clone()).collect();
        // Both APIs want something to answer.
        let prompt = match ask.prompt.as_str() {
            "" => "Go on.",
            prompt => prompt,
        };
        turns.push((By::Player, prompt.to_owned()));
        turns
    }

    fn request(&self, request: &Request) -> Result<speak::Said, String> {
        let (Some(kind), Some(call)) = (
            self.settings.kind(),
            speak::call(&self.settings, self.key.as_deref(), request),
        ) else {
            return Err("GenerateTextAsync isn't set up on this server".to_owned());
        };
        let answer = self.outside.call(call).map_err(|why| {
            self.log.say(
                "ai",
                &format!("{} can't be asked: {why}", self.settings.company),
            );
            "GenerateTextAsync: the text couldn't be written".to_owned()
        })?;
        speak::answer(kind, &answer).map_err(|why| {
            let company = &self.settings.company;
            self.log
                .say("ai", &format!("no text from {company}: {}", why.log));
            why.script.to_owned()
        })
    }
}

impl Inner {
    /// Keeps `turns` and the `answer` to them; the name to go on with. Each
    /// answer has its own, so an earlier one can be gone back to.
    fn remember(&mut self, turns: Vec<(By, String)>, answer: &str) -> String {
        let mut turns = VecDeque::from(turns);
        turns.push_back((By::Model, answer.to_owned()));
        let letters = |turns: &VecDeque<(By, String)>| -> usize {
            turns.iter().map(|(_, text)| text.len()).sum()
        };
        // Two at a time: it goes on starting with the player.
        while turns.len() > 2 && (turns.len() > MOST_TURNS || letters(&turns) > MOST_LETTERS) {
            turns.drain(..2);
        }
        if self.talks.len() >= MOST_TALKS {
            let oldest = self.talks.iter().min_by_key(|(_, talk)| talk.last);
            if let Some(name) = oldest.map(|(name, _)| name.clone()) {
                self.talks.remove(&name);
            }
        }
        let name = random::token();
        let last = Instant::now();
        self.talks.insert(name.clone(), Talk { turns, last });
        name
    }
}
