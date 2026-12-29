//! Ads on phones: who may see which, and when. The phone's side (`android/`
//! and `ios/` beside `src/`) has Google's code and does what it is told here;
//! a build without ads has none of it.
//!
//! The rules are the engine's, not each game's: nothing loads before the
//! player was asked what Google's consent form asks, nothing at all in a game
//! for children, an ad between two rounds only when the developer turned
//! those on, never in the first minutes and never close to another one, and a
//! reward only for one watched to the end.
//!
//! ```text
//! asked:   {do: "ads", app, personalized}
//!          {do: "load", kind, unit}      {do: "show", kind}
//!          {do: "choices"}               {do: "open", url}
//! told:    {to: "ads", say: "ready", choices}
//!          {say: "loaded", kind}         {say: "failed", kind, why}
//!          {say: "closed", kind, shown, earned, ad}
//! ```

mod config;
#[cfg(test)]
mod tests;

pub use config::{Ads, Units};

use serde_json::{json, Value};

use crate::native::Shared;
use crate::shop::products::Side;

/// Seconds between two ads that cover the game, and before the first.
const APART: f64 = 180.;
/// An ad is good for an hour; one is thrown away a little before.
const STALE: f64 = 55. * 60.;
/// Seconds before asking again for one there was none of; twice as long each
/// time after that.
const AGAIN: f64 = 60.;
const MOST_TRIES: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rewarded,
    Interstitial,
}

impl Kind {
    const ALL: [Kind; 2] = [Kind::Rewarded, Kind::Interstitial];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Rewarded => "Rewarded",
            Kind::Interstitial => "Interstitial",
        }
    }

    pub fn parse(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// One kind's next ad.
#[derive(Debug, Default)]
struct Slot {
    unit: Option<String>,
    /// When it came.
    loaded: Option<f64>,
    asked: bool,
    /// Not before then.
    at: f64,
    tries: u32,
}

/// A game's ads while it runs.
pub struct Board {
    line: Shared,
    title: String,
    report: String,
    slots: [Slot; 2],
    /// Google's code started, after the consent.
    ready: bool,
    /// The player may change what they said then.
    choices: bool,
    /// When the game started, or an ad last covered it.
    covered: f64,
    showing: Option<(Kind, u64)>,
    /// What became of the last one asked for.
    done: Value,
    /// What Google calls the last one shown.
    last: Option<String>,
}

impl Board {
    /// `None` where there are no ads: not asked for, a game for children, or
    /// a build without them.
    pub fn open(ads: &Ads, kids: bool, title: &str, line: &Shared, now: f64) -> Option<Board> {
        let native = line.borrow().native;
        if !ads.on || kids || !native.ads {
            return None;
        }
        let units = ads.units(native.side)?;
        let slot = |unit: &Option<String>, on: bool| Slot {
            unit: unit.clone().filter(|_| on),
            ..Slot::default()
        };
        let board = Board {
            slots: [
                slot(&units.rewarded, true),
                slot(&units.interstitial, ads.interstitials),
            ],
            line: line.clone(),
            title: title.to_owned(),
            report: ads.report.clone(),
            ready: false,
            choices: false,
            covered: now,
            showing: None,
            done: Value::Null,
            last: None,
        };
        board.ask(json!({
            "do": "ads", "app": units.app, "personalized": ads.personalized,
        }));
        Some(board)
    }

    fn ask(&self, what: Value) {
        self.line.borrow().ask(&what);
    }

    fn slot(&mut self, kind: Kind) -> &mut Slot {
        &mut self.slots[kind as usize]
    }

    /// Whether one of `kind` can be shown now.
    pub fn has(&self, kind: Kind, now: f64) -> bool {
        let fits = kind == Kind::Rewarded || now >= self.covered + APART;
        let loaded = self.slots[kind as usize].loaded;
        fits && self.showing.is_none() && loaded.is_some_and(|at| now < at + STALE)
    }

    /// A script wants one shown; [`Board::state`] says under `id` what came
    /// of it.
    pub fn show(&mut self, kind: &str, id: u64, now: f64) {
        match Kind::parse(kind).filter(|kind| self.has(*kind, now)) {
            Some(kind) => {
                self.showing = Some((kind, id));
                self.slot(kind).loaded = None;
                self.ask(json!({ "do": "show", "kind": kind.name() }));
            }
            None => self.done = json!({ "id": id, "shown": false, "earned": false }),
        }
    }

    /// Opens what the developer gave to write to about a bad ad.
    pub fn report(&self) {
        let ad = self.last.as_deref().unwrap_or("none");
        let about = format!("{}: about an ad", self.title);
        let mark = if self.report.contains('?') { '&' } else { '?' };
        let url = if self.report.starts_with("mailto:") {
            let text = format!("What was wrong with the ad?\n\n\n(Ad: {ad})");
            format!(
                "{}{mark}subject={}&body={}",
                self.report,
                escaped(&about),
                escaped(&text)
            )
        } else {
            format!("{}{mark}ad={}", self.report, escaped(ad))
        };
        self.ask(json!({ "do": "open", "url": url }));
    }

    /// Google's form again, for the player to change their mind.
    pub fn choices(&self) {
        if self.choices {
            self.ask(json!({ "do": "choices" }));
        }
    }

    pub fn step(&mut self, now: f64) {
        let said = self.line.borrow_mut().ads();
        for said in &said {
            self.heard(said, now);
        }
        if !self.ready || self.showing.is_some() {
            return;
        }
        for kind in Kind::ALL {
            let slot = self.slot(kind);
            if slot.loaded.is_some_and(|at| now >= at + STALE) {
                slot.loaded = None;
            }
            let Some(unit) = slot.unit.clone() else {
                continue;
            };
            if slot.loaded.is_none() && !slot.asked && now >= slot.at {
                slot.asked = true;
                self.ask(json!({ "do": "load", "kind": kind.name(), "unit": unit }));
            }
        }
    }

    fn heard(&mut self, said: &Value, now: f64) {
        let kind = said["kind"].as_str().and_then(Kind::parse);
        match (said["say"].as_str(), kind) {
            (Some("ready"), _) => {
                self.ready = true;
                self.choices = said["choices"].as_bool().unwrap_or(false);
            }
            (Some("loaded"), Some(kind)) => {
                let slot = self.slot(kind);
                (slot.asked, slot.tries) = (false, 0);
                slot.loaded = Some(now);
            }
            (Some("failed"), Some(kind)) => {
                let slot = self.slot(kind);
                slot.asked = false;
                slot.at = now + AGAIN * f64::from(1u32 << slot.tries);
                slot.tries = (slot.tries + 1).min(MOST_TRIES);
            }
            (Some("closed"), Some(kind)) => {
                let shown = said["shown"].as_bool().unwrap_or(false);
                let earned = shown && kind == Kind::Rewarded;
                let earned = earned && said["earned"].as_bool().unwrap_or(false);
                if shown {
                    self.covered = now;
                    self.last = said["ad"].as_str().map(str::to_owned);
                }
                let Some((_, id)) = self.showing.take_if(|(showing, _)| *showing == kind) else {
                    return;
                };
                self.done = json!({ "id": id, "shown": shown, "earned": earned });
            }
            _ => {}
        }
    }

    /// What `own/Ads.luau` reads.
    pub fn state(&self, now: f64) -> Value {
        json!({
            "rewarded": self.has(Kind::Rewarded, now),
            "interstitial": self.has(Kind::Interstitial, now),
            "choices": self.choices,
            "report": self.last.is_some(),
            "done": self.done,
        })
    }
}

/// `text` as part of an address.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(byte.into()),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
