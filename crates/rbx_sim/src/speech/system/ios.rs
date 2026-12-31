//! iOS: `AVSpeechSynthesizer`, handing over its sound. Never run on a phone
//! yet: Apple doesn't say which thread the sound comes on, and if it is the
//! one the game waits on, the line comes too late and our own voice says it.

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

use super::{Voice, Words};
use crate::audio::Clip;

/// For one line; the game waits less.
const PATIENCE: Duration = Duration::from_secs(10);
/// `AVSpeechUtteranceDefaultSpeechRate`, of 0 to 1.
const PACE: f32 = 0.5;
/// `AVSpeechSynthesisVoiceGenderMale` and `Female`; 0 is one nobody said it
/// of.
const MALE: isize = 1;
const FEMALE: isize = 2;

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}

#[derive(Default)]
pub(super) struct Platform {
    speaker: Option<Retained<AnyObject>>,
    /// The voices picked so far, by language and whether it's a woman's:
    /// asking for all there are takes the system a while.
    voices: HashMap<(&'static str, bool), Retained<AnyObject>>,
}

#[derive(Default)]
struct Heard {
    samples: Vec<f32>,
    rate: u32,
}

impl Voice for Platform {
    fn say(&mut self, words: &Words) -> Option<Clip> {
        autoreleasepool(|_| self.hear(words))
    }
}

impl Platform {
    fn hear(&mut self, words: &Words) -> Option<Clip> {
        let text = CString::new(words.text.as_str()).ok()?;
        let wanted = (words.language, words.female);
        if !self.voices.contains_key(&wanted) {
            self.voices.insert(wanted, pick(words)?);
        }
        let voice = &**self.voices.get(&wanted)?;
        let heard = Arc::new(Mutex::new(Heard::default()));
        let (done, ended) = mpsc::channel();
        let into = Arc::clone(&heard);
        let block = RcBlock::new(move |buffer: *mut AnyObject| {
            // SAFETY: AVFoundation calls this with an `AVAudioPCMBuffer`.
            let more = unsafe {
                append(
                    buffer,
                    &mut into.lock().unwrap_or_else(PoisonError::into_inner),
                )
            };
            if !more {
                let _ = done.send(());
            }
        });
        // SAFETY: the classes and methods are AVFoundation's and
        // Foundation's, with the types their headers say.
        unsafe {
            let text: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()];
            let line: *mut AnyObject =
                msg_send![class!(AVSpeechUtterance), speechUtteranceWithString: text];
            let _: () = msg_send![line, setVoice: voice];
            let rate = (PACE * words.speed).clamp(0.0, 1.0);
            let _: () = msg_send![line, setRate: rate];
            let speaker = match &self.speaker {
                Some(speaker) => speaker,
                None => {
                    let made: Retained<AnyObject> = msg_send![class!(AVSpeechSynthesizer), new];
                    self.speaker.insert(made)
                }
            };
            let _: () = msg_send![&**speaker, writeUtterance: line, toBufferCallback: &*block];
        }
        ended.recv_timeout(PATIENCE).ok()?;
        let heard = std::mem::take(&mut *heard.lock().unwrap_or_else(PoisonError::into_inner));
        Some(Clip {
            samples: heard.samples,
            channels: 1,
            rate: heard.rate,
        })
    }
}

/// The best voice on this phone for `words`. Of those that fit as well as
/// each other it's the one the system would take, or else the first. When
/// the list has none, it is whatever the system has for the language.
fn pick(words: &Words) -> Option<Retained<AnyObject>> {
    let language = CString::new(words.language).ok()?;
    // SAFETY: the classes and methods are AVFoundation's and Foundation's,
    // with the types their headers say; what they give is there until the
    // caller's pool ends, and the one picked is kept.
    unsafe {
        let language: *mut AnyObject =
            msg_send![class!(NSString), stringWithUTF8String: language.as_ptr()];
        let usual: *mut AnyObject =
            msg_send![class!(AVSpeechSynthesisVoice), voiceWithLanguage: language];
        let usual_name = text_of(usual, |voice| msg_send![voice, identifier]);
        let all: *mut AnyObject = msg_send![class!(AVSpeechSynthesisVoice), speechVoices];
        let count: usize = msg_send![all, count];
        let mut best = None;
        for at in 0..count {
            let voice: *mut AnyObject = msg_send![all, objectAtIndex: at];
            let Some(language) = text_of(voice, |voice| msg_send![voice, language]) else {
                continue;
            };
            let gender: isize = msg_send![voice, gender];
            let female = match gender {
                MALE => Some(false),
                FEMALE => Some(true),
                _ => None,
            };
            let Some(fits) = words.fit(&language, female) else {
                continue;
            };
            let name = text_of(voice, |voice| msg_send![voice, identifier]);
            let fits = (fits, name.is_some() && name == usual_name);
            if best.as_ref().is_none_or(|(known, _)| fits > *known) {
                best = Some((fits, voice));
            }
        }
        Retained::retain(best.map_or(usual, |(_, voice)| voice))
    }
}

/// The `NSString` that `read` gives for `of`, if there is one.
///
/// # Safety
/// `of` is an object or null, and `read` gives an `NSString` of it or null.
unsafe fn text_of(
    of: *mut AnyObject,
    read: impl FnOnce(*mut AnyObject) -> *mut AnyObject,
) -> Option<String> {
    if of.is_null() {
        return None;
    }
    let text = read(of);
    if text.is_null() {
        return None;
    }
    let bytes: *const c_char = msg_send![text, UTF8String];
    (!bytes.is_null()).then(|| CStr::from_ptr(bytes).to_string_lossy().into_owned())
}

/// Adds the first channel of `buffer`; `false` for the empty one that ends a
/// line, or one in a format it can't read.
///
/// # Safety
/// `buffer` is an `AVAudioPCMBuffer` or null.
unsafe fn append(buffer: *mut AnyObject, heard: &mut Heard) -> bool {
    if buffer.is_null() {
        return false;
    }
    let length: u32 = msg_send![buffer, frameLength];
    if length == 0 {
        return false;
    }
    let length = length as usize;
    let format: *mut AnyObject = msg_send![buffer, format];
    let rate: f64 = msg_send![format, sampleRate];
    heard.rate = rate as u32;
    let floats: *const *const f32 = msg_send![buffer, floatChannelData];
    if !floats.is_null() {
        let first = std::slice::from_raw_parts(*floats, length);
        heard.samples.extend_from_slice(first);
        return true;
    }
    let whole: *const *const i16 = msg_send![buffer, int16ChannelData];
    if whole.is_null() {
        return false;
    }
    let first = std::slice::from_raw_parts(*whole, length);
    let samples = first.iter().map(|sample| f32::from(*sample) / 32768.0);
    heard.samples.extend(samples);
    true
}
