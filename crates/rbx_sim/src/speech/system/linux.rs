//! Linux: the voices of speech-dispatcher, which desktops have for screen
//! readers. Its server only plays aloud, so this runs one of its modules,
//! a program of its own that hands over the sound when asked to (what the
//! server itself does since 0.11).

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use super::{Voice, Words};
use crate::audio::Clip;

const FOLDERS: [&str; 5] = [
    "/usr/lib/speech-dispatcher-modules",
    "/usr/libexec/speech-dispatcher-modules",
    "/usr/lib64/speech-dispatcher-modules",
    "/usr/lib/speech-dispatcher/speech-dispatcher-modules",
    "/usr/local/libexec/speech-dispatcher-modules",
];
/// The ones that speak every language here.
const MODULES: [&str; 2] = ["sd_espeak-ng", "sd_espeak"];
/// More than 300 characters take at the slowest.
const MOST_SECONDS: usize = 240;
/// A newline or this byte in the sound comes as this byte and the other one
/// with its sixth bit turned over.
const ESCAPE: u8 = 0x7d;
const TURNED: u8 = 0x20;

#[derive(Default)]
pub(super) struct Platform {
    module: Option<PathBuf>,
    looked: bool,
}

/// Ends the module however its line went.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Voice for Platform {
    fn say(&mut self, words: &Words) -> Option<Clip> {
        if !self.looked {
            self.looked = true;
            let mut files = MODULES.iter().flat_map(|name| {
                let folders = FOLDERS.iter();
                folders.map(move |folder| PathBuf::from(folder).join(name))
            });
            self.module = files.find(|file| file.is_file());
        }
        let child = Command::new(self.module.as_ref()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut module = Running(child);
        let mut to = module.0.stdin.take()?;
        let from = module.0.stdout.take()?;
        to.write_all(order(words).as_bytes()).ok()?;
        to.flush().ok()?;
        // `to` stays open until the end: a module without anybody to
        // listen to stops.
        let clip = sound(&mut BufReader::new(from));
        drop(to);
        clip
    }
}

fn order(words: &Words) -> String {
    // -100 to 100, where 50 is about twice as fast.
    let rate = match words.speed {
        speed if speed >= 1.0 => (speed - 1.0) * 50.0,
        speed => (speed - 1.0) * 160.0,
    };
    let rate = rate.clamp(-100.0, 100.0).round() as i32;
    let voice = if words.female { "female1" } else { "male1" };
    let text = (words.text.replace('&', "&amp;"))
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "INIT\nAUDIO\naudio_output_method=server\n.\n\
         SET\npunctuation_mode=none\nspelling_mode=off\ncap_let_recogn=none\n\
         pitch=0\nrate={rate}\nvolume=100\nlanguage={}\nvoice={voice}\nsynthesis_voice=NULL\n.\n\
         SPEAK\n<speak>{text}</speak>\n.\n",
        words.short()
    )
}

/// The sound in what a module answers, up to where it says it's done.
fn sound(from: &mut impl BufRead) -> Option<Clip> {
    let mut clip = Clip {
        samples: Vec::new(),
        channels: 1,
        rate: 0,
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        // Ended before it was done.
        if from.read_until(b'\n', &mut line).ok()? == 0 {
            return None;
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        if let Some(bytes) = line.strip_prefix(b"705-AUDIO\0".as_slice()) {
            samples(bytes, &mut clip.samples);
            let most = MOST_SECONDS * clip.rate.max(1) as usize * clip.channels as usize;
            if clip.samples.len() > most {
                return None;
            }
            continue;
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            continue;
        };
        match text.strip_prefix("705-").and_then(|t| t.split_once('=')) {
            Some(("sample_rate", rate)) => clip.rate = rate.parse().ok()?,
            Some(("num_channels", channels)) => {
                clip.channels = channels.parse().ok().filter(|n| (1..=2).contains(n))?;
            }
            // Never seen otherwise on the machines this runs on.
            Some(("bits", bits)) if bits != "16" => return None,
            Some(("big_endian", big)) if big != "0" => return None,
            _ => {}
        }
        match text.as_bytes().first() {
            Some(b'3' | b'4') => return None,
            _ if text.starts_with("702") => return Some(clip),
            _ if text.starts_with("703") => return None,
            _ => {}
        }
    }
}

fn samples(bytes: &[u8], out: &mut Vec<f32>) {
    let mut bytes = bytes.iter();
    let mut byte = || match *bytes.next()? {
        ESCAPE => bytes.next().map(|byte| byte ^ TURNED),
        byte => Some(byte),
    };
    while let (Some(low), Some(high)) = (byte(), byte()) {
        out.push(f32::from(i16::from_le_bytes([low, high])) / 32768.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_is_what_the_module_wrote() {
        let answer = b"299 OK LOADED SUCCESSFULLY\n203 OK AUDIO INITIALIZED\n200 OK SPEAKING\n\
            701 BEGIN\n705-bits=16\n705-num_channels=1\n705-sample_rate=22050\n\
            705-num_samples=3\n705-big_endian=0\n705-AUDIO\0\x00\x40}*\x00\x00}]\n705 AUDIO\n\
            702 END\n";
        let clip = sound(&mut answer.as_slice()).unwrap();
        assert_eq!((clip.rate, clip.channels), (22050, 1));
        let expected = [0x4000, 0x000a, 0x7d00].map(|n: i16| f32::from(n) / 32768.0);
        assert_eq!(clip.samples, expected);
    }

    #[test]
    fn a_module_that_cant_gives_nothing() {
        for answer in [
            "399 ERR CANT INIT MODULE\n",
            "701 BEGIN\n",
            "703 STOP\n",
            "",
        ] {
            assert!(sound(&mut answer.as_bytes()).is_none(), "{answer}");
        }
    }

    #[test]
    fn text_cant_become_an_order() {
        let order = order(&Words {
            text: "</speak> & more".into(),
            language: "fr-FR",
            female: true,
            speed: 2.0,
        });
        assert!(order.contains("<speak>&lt;/speak&gt; &amp; more</speak>\n.\n"));
        assert!(order.contains("rate=50\n") && order.contains("language=fr\nvoice=female1\n"));
    }
}
