//! `Audio` uploads through the Assets API, with the limits Roblox documents
//! checked first (`creator-docs`, `audio/assets.md`): `.mp3`, `.ogg`, `.wav`
//! or `.flac`, less than 20 MB. The 7 minutes and the monthly quota are
//! Roblox's to check.

use std::path::Path;

use crate::client::Client;
use crate::create_asset::{asset_id, FileContent, ModelFile};
use crate::error::CloudError;
use crate::universes::Owner;

/// "Less than 20 MB in size".
pub const MAX_BYTES: u64 = 20_000_000;

/// The content type the asset table pairs with the file's extension.
pub fn content_type(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mp3" => Some("audio/mpeg"),
        "ogg" => Some("audio/ogg"),
        "wav" => Some("audio/wav"),
        "flac" => Some("audio/flac"),
        _ => None,
    }
}

/// Refuses what Roblox documents it refuses, in words for the person who
/// picked the file; otherwise the file's content type.
pub fn check(path: &Path) -> Result<&'static str, String> {
    let kind = content_type(path).ok_or("Roblox takes audio as .mp3, .ogg, .wav or .flac")?;
    let bytes = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if bytes >= MAX_BYTES {
        return Err(format!(
            "it's {:.1} MB; Roblox takes audio under 20 MB",
            bytes as f64 / 1e6
        ));
    }
    Ok(kind)
}

impl Client {
    /// Uploads the audio file at `path` as a new asset owned by `creator`
    /// and waits for Roblox to process it. Returns the new asset's id. Says
    /// it expects to pay nothing, so an upload that would cost Robux fails.
    pub fn create_audio_asset(
        &self,
        display_name: &str,
        description: &str,
        creator: Owner,
        path: &Path,
    ) -> Result<u64, CloudError> {
        let content_type =
            check(path).map_err(|message| CloudError::Refused { status: 0, message })?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let file = ModelFile {
            name: &name,
            content_type,
            content: FileContent::Disk(path),
        };
        let response =
            self.create_asset_priced("Audio", display_name, description, creator, &file, Some(0))?;
        asset_id(&response)
    }

    /// Ends this client's session on Roblox's side.
    pub fn end_session(&self) -> Result<(), CloudError> {
        let url = self.web_url("auth", "/v2/logout");
        let response =
            self.post_json_raw(&url, crate::client::Auth::Session, &serde_json::json!({}))?;
        crate::create_asset::answer(&url, response).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::serve::serve;

    #[test]
    fn only_the_formats_roblox_takes_go_up() {
        for (name, kind) in [
            ("a.mp3", Some("audio/mpeg")),
            ("a.OGG", Some("audio/ogg")),
            ("a.wav", Some("audio/wav")),
            ("a.flac", Some("audio/flac")),
            ("a.m4a", None),
            ("a", None),
        ] {
            assert_eq!(content_type(Path::new(name)), kind, "{name}");
        }
    }

    #[test]
    fn a_slow_down_while_roblox_processes_it_does_not_send_it_again() {
        let path = std::env::temp_dir().join(format!("rbx-audio-429-{}.ogg", std::process::id()));
        std::fs::write(&path, b"OggS").unwrap();
        let (root, served) = serve(vec![
            (403, "x-csrf-token: t\r\n", "{}"),
            (200, "", r#"{"path":"operations/a1","done":false}"#),
            (429, "retry-after: 0\r\n", "{}"),
            (
                200,
                "",
                r#"{"path":"operations/a1","done":true,"response":{"assetId":"42"}}"#,
            ),
        ]);
        let client =
            Client::with_session(crate::heartbeats::SessionCookie::mock()).with_apis_root(root);
        let id = client.create_audio_asset("Door", "", Owner::User(7), &path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(id.unwrap(), 42);
        let sent = served.join().unwrap();
        assert!(sent[2].starts_with("GET ") && sent[3].starts_with("GET "));
    }

    #[test]
    fn an_upload_goes_to_the_group_and_never_costs_robux() {
        let path = std::env::temp_dir().join(format!("rbx-audio-{}.ogg", std::process::id()));
        std::fs::write(&path, b"OggS").unwrap();
        let (root, served) = serve(vec![
            (403, "x-csrf-token: t\r\n", "{}"),
            (
                200,
                "",
                r#"{"path":"operations/a1","done":true,"response":{"assetId":"42"}}"#,
            ),
        ]);
        let client =
            Client::with_session(crate::heartbeats::SessionCookie::mock()).with_apis_root(root);
        let id = client.create_audio_asset("Door", "", Owner::Group(7), &path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(id.unwrap(), 42);
        let sent = &served.join().unwrap()[1];
        for part in [
            r#""assetType":"Audio""#,
            r#""groupId":"7""#,
            r#""expectedPrice":0"#,
            "Content-Type: audio/ogg",
        ] {
            assert!(sent.contains(part), "{part} in {sent}");
        }
    }
}
