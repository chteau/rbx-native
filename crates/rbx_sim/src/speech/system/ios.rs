//! iOS: `AVSpeechSynthesizer`, handing over its sound. Never run on a phone
//! yet: Apple doesn't say which thread the sound comes on, and if it is the
//! one the game waits on, the line comes too late and our own voice says it.

use std::ffi::CString;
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

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}

#[derive(Default)]
pub(super) struct Platform {
    speaker: Option<Retained<AnyObject>>,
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
        let language = CString::new(words.language).ok()?;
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
            let language: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: language.as_ptr()];
            let voice: *mut AnyObject =
                msg_send![class!(AVSpeechSynthesisVoice), voiceWithLanguage: language];
            if voice.is_null() {
                return None;
            }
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
