//! What the server says: on the terminal and in a file that never grows
//! past [`MOST`], with a few older ones beside it.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

const MOST: u64 = 10 << 20;
/// `server.1.log` (the newest) to this one.
const OLDER: u32 = 5;

pub struct Log(Mutex<Open>);

struct Open {
    folder: PathBuf,
    file: File,
    size: u64,
    most: u64,
}

impl Log {
    pub fn open(folder: &Path) -> io::Result<Log> {
        Log::with(folder, MOST)
    }

    fn with(folder: &Path, most: u64) -> io::Result<Log> {
        std::fs::create_dir_all(folder)?;
        let file = append(&folder.join("server.log"))?;
        let size = file.metadata()?.len();
        Ok(Log(Mutex::new(Open {
            folder: folder.to_owned(),
            file,
            size,
            most,
        })))
    }

    /// One thing `who` ("server", "room 1") has to say.
    pub fn say(&self, who: &str, text: &str) {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let time = stamp(since.map_or(0, |since| since.as_secs()));
        let line = format!("{time} [{who}] {}\n", tame(text));
        // A terminal that went away is no reason to stop.
        let _ = io::stdout().write_all(line.as_bytes());
        let mut open = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if open.size + line.len() as u64 > open.most {
            open.turn();
        }
        if open.file.write_all(line.as_bytes()).is_ok() {
            open.size += line.len() as u64;
        }
    }
}

impl Open {
    /// Starts a new file, the others each a number older.
    fn turn(&mut self) {
        let older = |n: u32| self.folder.join(format!("server.{n}.log"));
        for n in (1..OLDER).rev() {
            let _ = std::fs::rename(older(n), older(n + 1));
        }
        let now = self.folder.join("server.log");
        // Through a handle of its own: Windows won't cut a file short through
        // one that may only append.
        let emptied = || OpenOptions::new().write(true).open(&now)?.set_len(0);
        if std::fs::copy(&now, older(1)).is_ok() && emptied().is_ok() {
            self.size = 0;
        }
    }
}

fn append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

/// Text players had a hand in, which must not steer the terminal or pass
/// for a line of its own.
fn tame(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.trim_end().chars() {
        match c {
            '\n' => out.push_str("\n    "),
            '\t' => out.push(c),
            c if c.is_control() => out.push('?'),
            c => out.push(c),
        }
    }
    out
}

/// `2026-12-29 14:03:07`, in UTC, for seconds since 1970.
fn stamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Years that start in March, so a leap day is a year's last; counted in
    // the 400-year rounds the calendar repeats in.
    let days = days + 719_468;
    let (round, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + round * 400 + u64::from(month <= 2);
    let (hour, minute, second) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{year:04}-{month:02}-{date:02} {hour:02}:{minute:02}:{second:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_the_calendars() {
        assert_eq!(stamp(0), "1970-01-01 00:00:00");
        assert_eq!(stamp(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(stamp(1_798_552_987), "2026-12-29 14:03:07");
    }

    #[test]
    fn a_full_log_moves_over_and_only_a_few_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::with(dir.path(), 200).unwrap();
        for n in 0..60 {
            log.say("room 1", &format!("line {n}"));
        }
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert!(read("server.log").contains("line 59"));
        assert!(read("server.log").len() <= 200);
        assert!(!read("server.1.log").contains("line 59"));
        assert!(dir.path().join("server.5.log").exists());
        assert!(!dir.path().join("server.6.log").exists());
    }

    #[test]
    fn a_players_text_stays_on_its_line() {
        assert_eq!(tame("hi\x1b[2J\nfake"), "hi?[2J\n    fake");
    }
}
