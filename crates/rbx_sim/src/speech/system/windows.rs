//! Windows: the voices of its settings (`Windows.Media.SpeechSynthesis`).
//! Never run yet.

use windows::core::{Result, HSTRING};
use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceGender, VoiceInformation};
use windows::Storage::Streams::DataReader;

use super::{Voice, Words};
use crate::audio::{decode, Clip};

/// More than 300 characters take: some minutes of sound.
const MOST_BYTES: u64 = 64 << 20;

#[derive(Default)]
pub(super) struct Platform {}

impl Voice for Platform {
    fn say(&mut self, words: &Words) -> Option<Clip> {
        decode(wav(words).ok()??).ok()
    }
}

/// The best there is for `words`: its language, then its country, then a
/// man's or a woman's.
fn voice(words: &Words) -> Result<Option<VoiceInformation>> {
    let gender = match words.female {
        true => VoiceGender::Female,
        false => VoiceGender::Male,
    };
    let mut best = None;
    for voice in SpeechSynthesizer::AllVoices()? {
        let language = voice.Language()?.to_string();
        if !language.starts_with(words.short()) {
            continue;
        }
        let fits = (language == words.language, voice.Gender()? == gender);
        if best.as_ref().is_none_or(|(known, _)| fits > *known) {
            best = Some((fits, voice));
        }
    }
    Ok(best.map(|(_, voice)| voice))
}

fn wav(words: &Words) -> Result<Option<Vec<u8>>> {
    let Some(voice) = voice(words)? else {
        return Ok(None);
    };
    let speaker = SpeechSynthesizer::new()?;
    speaker.SetVoice(&voice)?;
    let speed = f64::from(words.speed).clamp(0.5, 6.0);
    speaker.Options()?.SetSpeakingRate(speed)?;
    let text = HSTRING::from(words.text.as_str());
    let stream = speaker.SynthesizeTextToStreamAsync(&text)?.join()?;
    let size = stream.Size()?;
    if size > MOST_BYTES {
        return Ok(None);
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(Some(bytes))
}
