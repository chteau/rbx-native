//! macOS: `say`, which every Mac has, writing to a file. Never run yet.

use std::io::Write;
use std::process::{Command, Stdio};

use super::{Voice, Words};
use crate::audio::{decode, Clip};

const SAY: &str = "/usr/bin/say";
/// Words a minute, about what the voices do on their own.
const PACE: f32 = 175.0;

#[derive(Default)]
pub(super) struct Platform {
    /// Name and `fr_FR` of each.
    voices: Option<Vec<(String, String)>>,
}

impl Voice for Platform {
    fn say(&mut self, words: &Words) -> Option<Clip> {
        let voices = self.voices.get_or_insert_with(|| {
            let listed = Command::new(SAY).args(["-v", "?"]).output();
            listed.map_or_else(
                |_| Vec::new(),
                |out| voices(&String::from_utf8_lossy(&out.stdout)),
            )
        });
        let there = voices
            .iter()
            .filter(|(_, at)| at.starts_with(words.short()));
        // The country the language is asked for in first, and the voices
        // with several languages ("Eddy (French)") last.
        let country = words.language.replace('-', "_");
        let (name, _) = there.min_by_key(|(name, at)| (*at != country, name.contains('(')))?;

        let file = std::env::temp_dir().join(format!("rbxnative-voice-{}.wav", std::process::id()));
        let mut child = Command::new(SAY)
            .args(["-v", name, "-r"])
            .arg(((PACE * words.speed).round() as i32).to_string())
            .args(["--file-format=WAVE", "--data-format=LEI16@22050", "-f", "-"])
            .arg("-o")
            .arg(&file)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        // `[[` starts an order to the voice.
        let text = words.text.replace("[[", "[ [");
        let sent = (child.stdin.take()).map(|mut to| to.write_all(text.as_bytes()));
        let done = child.wait().is_ok_and(|status| status.success());
        let bytes = std::fs::read(&file);
        let _ = std::fs::remove_file(&file);
        if !done || !matches!(sent, Some(Ok(()))) {
            return None;
        }
        decode(bytes.ok()?).ok()
    }
}

/// Lines like `Thomas              fr_FR    # Bonjour, je m'appelle Thomas.`
fn voices(listed: &str) -> Vec<(String, String)> {
    let voice = |line: &str| {
        let (name, at) = line.split('#').next()?.trim().rsplit_once(' ')?;
        Some((name.trim().to_owned(), at.to_owned()))
    };
    listed.lines().filter_map(voice).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_voices_is_read() {
        let all = voices(
            "Eddy (French (France)) fr_FR    # Bonjour !\nThomas              fr_FR    # Moi #1\n",
        );
        assert_eq!(all[0].0, "Eddy (French (France))");
        assert_eq!(all[1], ("Thomas".to_owned(), "fr_FR".to_owned()));
    }
}
