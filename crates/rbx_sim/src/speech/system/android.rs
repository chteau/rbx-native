//! Android: the phone's `TextToSpeech`, writing to a file. Run on an emulated
//! phone so far.

use std::path::Path;
use std::time::{Duration, Instant};

use jni::errors::Result;
use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};

use super::{Voice, Words};
use crate::audio::{decode, Clip};

/// For the phone to start its voice, and for one line. It goes on when the
/// game no longer waits, so the next line finds it ready.
const PATIENCE: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_millis(15);
/// A WAV file's header.
const HEADER: usize = 44;

#[derive(Default)]
pub(super) struct Platform {
    speaker: Option<GlobalRef>,
}

impl Voice for Platform {
    fn say(&mut self, words: &Words) -> Option<Clip> {
        let phone = ndk_context::android_context();
        // SAFETY: the app's machine and context, which `android-activity`
        // keeps for as long as the app runs.
        let machine = unsafe { JavaVM::from_raw(phone.vm().cast()) }.ok()?;
        let context = unsafe { JObject::from_raw(phone.context().cast()) };
        let mut env = machine.attach_current_thread().ok()?;
        let said = self.wav(&mut env, &context, words);
        if said.is_err() {
            // A Java error left standing breaks the next call.
            let _ = env.exception_clear();
        }
        decode(said.ok()??).ok()
    }
}

impl Platform {
    fn wav(
        &mut self,
        env: &mut JNIEnv,
        context: &JObject,
        words: &Words,
    ) -> Result<Option<Vec<u8>>> {
        let speaker = match &self.speaker {
            Some(speaker) => speaker.clone(),
            None => {
                // Without a listener for when it's ready: that would take a
                // Java class of our own. It has no voices until it is.
                let speaker = env.new_object(
                    "android/speech/tts/TextToSpeech",
                    "(Landroid/content/Context;Landroid/speech/tts/TextToSpeech$OnInitListener;)V",
                    &[context.into(), (&JObject::null()).into()],
                )?;
                let speaker = env.new_global_ref(speaker)?;
                self.speaker.insert(speaker).clone()
            }
        };
        let speaker = speaker.as_obj();
        let began = Instant::now();
        while env
            .call_method(speaker, "getVoices", "()Ljava/util/Set;", &[])?
            .l()?
            .is_null()
        {
            if began.elapsed() > PATIENCE {
                return Ok(None);
            }
            std::thread::sleep(LOOK);
        }

        let tag = env.new_string(words.language)?;
        let locale = env
            .call_static_method(
                "java/util/Locale",
                "forLanguageTag",
                "(Ljava/lang/String;)Ljava/util/Locale;",
                &[(&tag).into()],
            )?
            .l()?;
        let known = env
            .call_method(
                speaker,
                "setLanguage",
                "(Ljava/util/Locale;)I",
                &[(&locale).into()],
            )?
            .i()?;
        if known < 0 {
            return Ok(None);
        }
        let speed = JValue::Float(words.speed);
        env.call_method(speaker, "setSpeechRate", "(F)I", &[speed])?;

        let folder = env
            .call_method(context, "getCacheDir", "()Ljava/io/File;", &[])?
            .l()?;
        let folder = env
            .call_method(folder, "getAbsolutePath", "()Ljava/lang/String;", &[])?
            .l()?;
        let folder: String = env.get_string(&JString::from(folder))?.into();
        let path = Path::new(&folder).join("rbxnative-voice.wav");
        let _ = std::fs::remove_file(&path);
        let name = env.new_string(path.to_string_lossy())?;
        let file = env.new_object("java/io/File", "(Ljava/lang/String;)V", &[(&name).into()])?;
        let text = env.new_string(&words.text)?;
        let id = env.new_string("line")?;
        let started = env
            .call_method(
                speaker,
                "synthesizeToFile",
                "(Ljava/lang/CharSequence;Landroid/os/Bundle;Ljava/io/File;Ljava/lang/String;)I",
                &[
                    (&text).into(),
                    (&JObject::null()).into(),
                    (&file).into(),
                    (&id).into(),
                ],
            )?
            .i()?;
        if started != 0 {
            return Ok(None);
        }
        let began = Instant::now();
        while began.elapsed() < PATIENCE {
            std::thread::sleep(LOOK);
            if let Some(bytes) = std::fs::read(&path).ok().filter(|bytes| whole(bytes)) {
                let _ = std::fs::remove_file(&path);
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }
}

/// Whether it's all there: the header gets its length at the very end.
fn whole(bytes: &[u8]) -> bool {
    let Some(length) = bytes.get(HEADER - 4..HEADER) else {
        return false;
    };
    let length = u32::from_le_bytes([length[0], length[1], length[2], length[3]]) as usize;
    length > 0 && bytes.len() >= HEADER + length
}
