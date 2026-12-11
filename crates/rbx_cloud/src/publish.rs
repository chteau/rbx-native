//! Uploading a place file as a new saved or published version, signed in,
//! and restarting an experience's servers.
//!
//! Never call [`Client::publish_place`] from a test or ad-hoc script, it
//! mutates a real experience. This module is exercised only through
//! request-construction/response-parsing unit tests.

use crate::client::{Auth, Client};
use crate::create_asset::{answer, boundary, multipart};
use crate::error::CloudError;
use crate::{FileContent, ModelFile};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishMode {
    Saved,
    Published,
}

impl Client {
    /// Uploads `bytes` as `place_id`'s newest version, as the signed-in user,
    /// through the Assets API's signed-in route, the way Studio's Save to
    /// Roblox and Publish to Roblox do: one multipart `PATCH`, whose request
    /// part says `"published": true` for a publish, then the operation it
    /// starts (seen in Studio 0.750's traffic, 2026-12-11).
    pub fn publish_place(
        &self,
        place_id: u64,
        bytes: &[u8],
        mode: PublishMode,
    ) -> Result<u64, CloudError> {
        let url = self.apis_url(&format!("/assets/user-auth/v1/assets/{place_id}"));
        let request = upload_request(place_id, mode);
        let file = ModelFile {
            name: "place",
            content_type: content_type_for(bytes),
            content: FileContent::Bytes(bytes),
        };
        let boundary = boundary(bytes);
        let (length, body) = multipart(&request, &file, &boundary)
            .map_err(|err| CloudError::Transport(err.to_string()))?;
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let response =
            self.upload_stream_raw(&url, Auth::Session, true, &content_type, length, body)?;
        let done = self.wait_operation(answer(&url, response)?)?;
        if mode == PublishMode::Published && done.get("isPublished") != Some(&true.into()) {
            return Err(CloudError::UnexpectedShape(
                "the upload was saved but not published".into(),
            ));
        }
        saved_version(&done)
    }

    /// Restarts the experience's running servers so the next join gets the
    /// newest version (Play's sandbox, after each publish): Creator Hub's
    /// "Restart servers for updates", `POST
    /// matchmaking-api/v1/game-instances/launch-update`. With
    /// `close_all_versions` every server goes, not only outdated ones.
    pub fn restart_servers(
        &self,
        universe_id: u64,
        close_all_versions: bool,
    ) -> Result<(), CloudError> {
        let url = self.apis_url(RESTART_PATH);
        let body = restart_body(universe_id, close_all_versions);
        let response = self.post_json_raw(&url, Auth::Session, &body)?;
        answer(&url, response).map(|_| ())
    }
}

/// The upload's `request` part: Studio names the place as a number, and a
/// publish adds `"published": true`.
fn upload_request(place_id: u64, mode: PublishMode) -> serde_json::Value {
    let mut request = serde_json::json!({ "assetType": "Place", "assetId": place_id });
    if mode == PublishMode::Published {
        request["published"] = true.into();
    }
    request
}

const RESTART_PATH: &str = "/matchmaking-api/v1/game-instances/launch-update";

fn restart_body(universe_id: u64, close_all_versions: bool) -> serde_json::Value {
    serde_json::json!({
        "universeId": universe_id,
        "closeOldVersionsOnly": !close_all_versions,
        "bleedOffServers": false,
    })
}

/// The version an upload operation made: its `response.revisionId`.
fn saved_version(done: &serde_json::Value) -> Result<u64, CloudError> {
    done.get("revisionId")
        .and_then(|v| v.as_str().and_then(|s| s.parse().ok()).or(v.as_u64()))
        .ok_or_else(|| CloudError::UnexpectedShape("the save answered no revisionId".into()))
}

/// Roblox distinguishes a binary `.rbxl` from an XML `.rbxlx` by
/// `Content-Type`, not by file extension (we only ever see bytes here). The
/// binary magic (`<roblox!`) is unambiguous; anything starting like XML gets
/// the XML content type, everything else defaults to binary.
fn content_type_for(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"<roblox!") {
        "application/octet-stream"
    } else if bytes.starts_with(b"<?xml") || bytes.starts_with(b"<roblox ") {
        "application/xml"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_asks_for_every_server_or_only_old_ones() {
        let all = restart_body(42, true);
        assert_eq!(all["universeId"], 42);
        assert_eq!(all["closeOldVersionsOnly"], false);
        assert_eq!(restart_body(42, false)["closeOldVersionsOnly"], true);
    }

    #[test]
    fn only_a_publish_asks_for_the_version_to_go_live() {
        assert_eq!(
            upload_request(99, PublishMode::Published),
            serde_json::json!({"assetType":"Place","assetId":99,"published":true})
        );
        assert!(upload_request(99, PublishMode::Saved)
            .get("published")
            .is_none());
    }

    #[test]
    fn a_save_reads_the_revision_off_the_finished_operation() {
        // The operation's `response` as seen live on the Play sandbox.
        let done = serde_json::json!({"path":"assets/91999266447328","revisionId":"65","assetType":"Place"});
        assert_eq!(saved_version(&done).unwrap(), 65);
        assert!(saved_version(&serde_json::json!({})).is_err());
    }

    #[test]
    fn a_save_goes_signed_in_as_a_multipart_patch_and_waits() {
        let (root, served) = crate::web::serve::serve(vec![
            (403, "x-csrf-token: t\r\n", "{}"),
            (
                200,
                "",
                r#"{"path":"operations/op1","operationId":"op1","done":false}"#,
            ),
            (
                200,
                "",
                r#"{"path":"operations/op1","done":true,"response":{"revisionId":"7"}}"#,
            ),
        ]);
        let client =
            Client::with_session(crate::heartbeats::SessionCookie::mock()).with_apis_root(root);
        let version = client
            .publish_place(99, b"<roblox!bin", PublishMode::Saved)
            .unwrap();
        assert_eq!(version, 7);
        let requests = served.join().unwrap();
        assert!(requests[0].starts_with("PATCH /assets/user-auth/v1/assets/99 "));
        assert!(requests[1].starts_with("PATCH /assets/user-auth/v1/assets/99 "));
        assert!(requests[1].contains(r#""assetId":99"#));
        assert!(requests[1].contains(r#""assetType":"Place""#));
        assert!(!requests[1].contains("published"));
        assert!(requests[1].contains("<roblox!bin"));
        assert!(requests[2].starts_with("GET /assets/user-auth/v1/operations/op1 "));
    }

    #[test]
    fn a_publish_goes_signed_in_and_checks_it_went_live() {
        let (root, served) = crate::web::serve::serve(vec![
            (
                200,
                "x-csrf-token: t\r\n",
                r#"{"path":"operations/op2","operationId":"op2","done":true,"response":{"revisionId":"68","isPublished":true}}"#,
            ),
            (
                200,
                "",
                r#"{"path":"operations/op3","operationId":"op3","done":true,"response":{"revisionId":"69","isPublished":false}}"#,
            ),
        ]);
        let session = crate::heartbeats::SessionCookie::mock();
        *session.csrf.lock().unwrap() = "t".into();
        let client = Client::with_session(session).with_apis_root(root);
        let version = client.publish_place(99, b"<roblox!bin", PublishMode::Published);
        assert_eq!(version.unwrap(), 68);
        assert!(matches!(
            client.publish_place(99, b"<roblox!bin", PublishMode::Published),
            Err(CloudError::UnexpectedShape(_))
        ));
        let requests = served.join().unwrap();
        assert!(requests[0].starts_with("PATCH /assets/user-auth/v1/assets/99 "));
        assert!(requests[0].contains(r#""published":true"#));
    }

    #[test]
    fn publishing_signed_out_sends_nothing() {
        let client = Client::anonymous();
        assert!(matches!(
            client.publish_place(2, b"<roblox!", PublishMode::Published),
            Err(CloudError::NotSignedIn)
        ));
    }

    #[test]
    fn binary_place_gets_octet_stream() {
        assert_eq!(
            content_type_for(b"<roblox!binarydata"),
            "application/octet-stream"
        );
    }

    #[test]
    fn xml_place_gets_application_xml() {
        assert_eq!(content_type_for(b"<roblox xmlns:..."), "application/xml");
        assert_eq!(
            content_type_for(b"<?xml version=\"1.0\"?>"),
            "application/xml"
        );
    }

    #[test]
    fn unrecognized_bytes_default_to_octet_stream() {
        assert_eq!(content_type_for(b"garbage"), "application/octet-stream");
    }
}
