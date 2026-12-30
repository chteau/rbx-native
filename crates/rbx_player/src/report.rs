//! What an export says about the place's assets.

use std::fmt;

use serde_json::{json, Value};

use crate::policy::{Reason, Verdict};

/// How many users of one asset are named; the rest are counted.
const NAMED: usize = 20;
/// And how many of those the text shows.
const SHOWN: usize = 5;

/// Who uses an asset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Users {
    pub first: Vec<String>,
    pub total: usize,
    /// Whether the place itself asks for it, rather than only the engine on
    /// its own (a character's emotes).
    pub from_place: bool,
}

impl Users {
    pub(crate) fn add(&mut self, path: &str) {
        self.from_place = true;
        self.name(path);
    }

    pub(crate) fn name(&mut self, path: &str) {
        self.total += 1;
        if self.first.len() < NAMED {
            self.first.push(path.to_owned());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The reference as the place writes it, or a built-in's name.
    pub name: String,
    pub verdict: Verdict,
    /// Who made it, when that is why it stays out.
    pub maker: Option<String>,
    /// What went wrong with its download, when that is why.
    pub problem: Option<String>,
    /// What a player shows or plays instead of a blocked one, if anything.
    pub replacement: Option<&'static str>,
    pub users: Users,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub entries: Vec<Entry>,
    /// Files handed over that nothing in the place uses, left out.
    pub unused: Vec<u64>,
    /// Files handed over that are Roblox's, left out.
    pub refused: Vec<u64>,
}

impl Report {
    pub fn blocked(&self) -> impl Iterator<Item = &Entry> {
        self.entries
            .iter()
            .filter(|e| matches!(e.verdict, Verdict::Blocked(_)))
    }

    /// Things the place asks for that are blocked with nothing to put in
    /// their place: gaps whoever plays it may notice.
    pub fn gaps(&self) -> impl Iterator<Item = &Entry> {
        self.blocked()
            .filter(|e| e.replacement.is_none() && e.users.from_place)
    }

    /// The uploads nobody has said anything about yet.
    pub fn unconfirmed(&self) -> impl Iterator<Item = u64> + '_ {
        self.blocked()
            .filter(|e| e.verdict == Verdict::Blocked(Reason::Unconfirmed))
            .filter_map(|e| match rbx_assets::AssetRef::parse(&e.name) {
                Ok(rbx_assets::AssetRef::Id(id)) => Some(id),
                _ => None,
            })
    }

    pub fn to_json(&self) -> Value {
        let entries: Vec<Value> = self
            .entries
            .iter()
            .map(|e| {
                let (status, why) = match e.verdict {
                    Verdict::Ours(licence) => ("ours", licence),
                    Verdict::Yours => ("yours", ""),
                    Verdict::Blocked(reason) => ("blocked", reason.text()),
                };
                json!({
                    "asset": e.name,
                    "status": status,
                    "why": why,
                    "maker": e.maker,
                    "problem": e.problem,
                    "replacement": e.replacement,
                    "users": e.users.first,
                    "user_count": e.users.total,
                })
            })
            .collect();
        json!({ "assets": entries, "unused": self.unused, "refused": self.refused })
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let packed = self
            .entries
            .iter()
            .filter(|e| e.verdict == Verdict::Yours)
            .count();
        writeln!(f, "{packed} of your assets are in the game.")?;
        for reason in [
            Reason::NotLoaded,
            Reason::Unconfirmed,
            Reason::Unanswered,
            Reason::Others,
            Reason::Roblox,
            Reason::RobloxWeb,
        ] {
            let mut listed = self
                .blocked()
                .filter(|e| e.verdict == Verdict::Blocked(reason))
                .peekable();
            if listed.peek().is_some() {
                let count = self
                    .blocked()
                    .filter(|e| e.verdict == Verdict::Blocked(reason))
                    .count();
                writeln!(f, "\n{count} left out, {}:", reason.text())?;
            }
            for entry in listed {
                write!(f, "  {}", entry.name)?;
                if let Some(maker) = &entry.maker {
                    write!(f, " by {maker}")?;
                }
                if let Some(problem) = &entry.problem {
                    write!(f, " ({problem})")?;
                }
                writeln!(f, " -> {}", entry.replacement.unwrap_or("nothing"))?;
                let shown = entry.users.first.len().min(SHOWN);
                write!(f, "      used by {}", entry.users.first[..shown].join(", "))?;
                match entry.users.total - shown {
                    0 => writeln!(f)?,
                    more => writeln!(f, " and {more} more")?,
                }
            }
        }
        for (ids, why) in [
            (&self.unused, "nothing uses it"),
            (&self.refused, "it is Roblox's"),
        ] {
            for id in ids {
                writeln!(f, "\nYour file for {id} was left out: {why}.")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Report {
        let mut users = Users::default();
        for n in 0..30 {
            users.add(&format!("Workspace.Part{n}"));
        }
        let entry = |name: &str, verdict, replacement| Entry {
            name: name.into(),
            verdict,
            replacement,
            maker: None,
            problem: None,
            users: users.clone(),
        };
        Report {
            entries: vec![
                entry("rbxassetid://1", Verdict::Yours, None),
                entry(
                    "rbxassetid://2",
                    Verdict::Blocked(Reason::Unconfirmed),
                    None,
                ),
                entry(
                    "the Grass material",
                    Verdict::Blocked(Reason::Roblox),
                    Some("plain"),
                ),
            ],
            unused: vec![7],
            refused: Vec::new(),
        }
    }

    #[test]
    fn the_text_names_what_is_left_out_and_who_uses_it() {
        let text = report().to_string();
        assert!(text.contains("1 of your assets"));
        assert!(text.contains("1 left out, not looked up"));
        assert!(text.contains("rbxassetid://2 -> nothing"));
        assert!(text.contains("the Grass material -> plain"));
        assert!(text.contains("Workspace.Part4 and 25 more"));
        assert!(text.contains("file for 7"));
    }

    #[test]
    fn gaps_are_what_has_no_replacement() {
        let report = report();
        let gaps: Vec<_> = report.gaps().map(|e| e.name.as_str()).collect();
        assert_eq!(gaps, ["rbxassetid://2"]);
        assert_eq!(report.to_json()["assets"][0]["status"], "yours");
        assert_eq!(report.to_json()["assets"][1]["user_count"], 30);
    }
}
