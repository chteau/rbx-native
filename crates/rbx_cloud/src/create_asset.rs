//! `POST /assets/user-auth/v1/assets` and `GET
//! /assets/user-auth/v1/operations/{id}`: upload a new asset as the
//! signed-in user (the Assets API's signed-in route, the one Studio uses),
//! then wait for Roblox to finish processing it.
//!
//! Two types are wrapped: `Decal` for PNGs (the Figma import's images) and
//! `Model` for geometry. `Model` is the one route the Assets API opens
//! to geometry nobody downloaded from Roblox first (`creator-docs`,
//! `cloud/guides/usage-assets.md`): a `Mesh` upload "only accepts content
//! downloaded from the Asset delivery API", while a `Model` takes `.fbx` or
//! glTF and is imported as a `Model` holding one `MeshPart` per mesh, each
//! with a freshly created mesh asset of its own.
//!
//! Never call [`Client::create_model_asset`] from a test, it creates a real
//! asset in the signed-in user's inventory. Request construction and response
//! parsing are unit-tested instead; the one live check is `#[ignore]`d.

use std::io::{Cursor, Read};
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::client::{Auth, Client};
use crate::error::{self, CloudError};
use crate::universes::Owner;

const CREATE_PATH: &str = "/assets/user-auth/v1/assets";

/// How long processing may take before giving up. Roblox documents no
/// bound; a one-mesh model is usually done within a few seconds.
const PROCESSING_LIMIT: Duration = Duration::from_secs(120);

/// A file for [`Client::create_model_asset`], with the content type the
/// guide's table pairs with it (`model/gltf+json`, `model/fbx`, …).
pub struct ModelFile<'a> {
    pub name: &'a str,
    pub content_type: &'a str,
    pub content: FileContent<'a>,
}

/// Where an upload's bytes come from. Either way they are streamed into the
/// request as it goes out, never copied into one whole body first.
#[derive(Clone, Copy)]
pub enum FileContent<'a> {
    Bytes(&'a [u8]),
    /// Read from disk while sending, so a video of several gigabytes keeps
    /// the editor's memory flat.
    Disk(&'a Path),
}

impl Client {
    /// Uploads `file` as a new `Model` asset owned by `creator` (a user, or a
    /// group the key may upload to) and waits for Roblox to process it.
    /// Returns the new asset's id.
    pub fn create_model_asset(
        &self,
        display_name: &str,
        description: &str,
        creator: Owner,
        file: &ModelFile,
    ) -> Result<u64, CloudError> {
        self.create_asset("Model", display_name, description, creator, file)
    }

    /// Uploads a PNG, JPEG or BMP (told apart by their first bytes, since a
    /// Figma image fill comes back in whatever format went in; a file on disk
    /// is streamed, only its first bytes read up front) as a new
    /// `Decal` asset owned by `user_id` and waits for
    /// Roblox to process it. Returns the new asset's id, used as
    /// `rbxassetid://<id>` in `ImageLabel.Image`; the creator docs do not
    /// say in as many words that a decal upload's id is the image itself,
    /// which `image_round_trip` checks live.
    pub fn create_image_asset(
        &self,
        display_name: &str,
        description: &str,
        user_id: u64,
        image: FileContent,
    ) -> Result<u64, CloudError> {
        let (name, content_type) = match image {
            FileContent::Bytes(bytes) => Self::image_kind(bytes),
            FileContent::Disk(path) => {
                let mut magic = Vec::with_capacity(3);
                std::fs::File::open(path)
                    .and_then(|file| file.take(3).read_to_end(&mut magic))
                    .map_err(|err| CloudError::Transport(format!("{}: {err}", path.display())))?;
                Self::image_kind(&magic)
            }
        };
        let file = ModelFile {
            name,
            content_type,
            content: image,
        };
        self.create_asset(
            "Decal",
            display_name,
            description,
            Owner::User(user_id),
            &file,
        )
    }

    /// Uploads a binary `.rbxm` holding one `KeyframeSequence` as a new
    /// `Animation` asset owned by `creator` (a user, or a group the key may
    /// upload to) and waits for Roblox to process it. Returns the new asset's
    /// id, used as `rbxassetid://<id>` in `Animation.AnimationId`. The creator
    /// docs' asset table lists Animation with `.rbxm`/`.rbxmx` and
    /// `model/x-rbxm`, and warns that files written outside Studio "might not
    /// upload or function"; whether ours do is UNVERIFIED until a live upload.
    pub fn create_animation_asset(
        &self,
        display_name: &str,
        description: &str,
        creator: Owner,
        rbxm: &[u8],
    ) -> Result<u64, CloudError> {
        let file = ModelFile {
            name: "animation.rbxm",
            content_type: "model/x-rbxm",
            content: FileContent::Bytes(rbxm),
        };
        self.create_asset("Animation", display_name, description, creator, &file)
    }

    /// Uploads `file` as a new asset of `asset_type` (`Audio`, `Decal`,
    /// `Model`, `Animation`: the ones the usage guide's table lists) owned by
    /// `creator` and waits for Roblox to process it. Returns its id.
    pub fn create_file_asset(
        &self,
        asset_type: &str,
        display_name: &str,
        description: &str,
        creator: Owner,
        file: &ModelFile,
    ) -> Result<u64, CloudError> {
        self.create_asset(asset_type, display_name, description, creator, file)
    }

    /// Unknown bytes go up as PNG and Roblox's own check names the problem.
    pub(crate) fn image_kind(bytes: &[u8]) -> (&'static str, &'static str) {
        match bytes {
            [0xFF, 0xD8, 0xFF, ..] => ("image.jpg", "image/jpeg"),
            [b'B', b'M', ..] => ("image.bmp", "image/bmp"),
            _ => ("image.png", "image/png"),
        }
    }

    pub(crate) fn create_asset(
        &self,
        asset_type: &str,
        display_name: &str,
        description: &str,
        creator: Owner,
        file: &ModelFile,
    ) -> Result<u64, CloudError> {
        let response =
            self.create_asset_priced(asset_type, display_name, description, creator, file, None)?;
        asset_id(&response)
    }

    /// [`Client::create_asset`]'s upload and wait, answering the finished
    /// operation's `response`; `price` is the `expectedPrice` Roblox may not
    /// exceed for a paid asset type.
    pub(crate) fn create_asset_priced(
        &self,
        asset_type: &str,
        display_name: &str,
        description: &str,
        creator: Owner,
        file: &ModelFile,
        price: Option<u64>,
    ) -> Result<Value, CloudError> {
        let boundary = match file.content {
            FileContent::Bytes(bytes) => boundary(bytes),
            FileContent::Disk(_) => random_boundary(),
        };
        let request = request(asset_type, display_name, description, creator, price);
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let create_url = self.apis_url(CREATE_PATH);
        let response =
            self.upload_stream_raw(&create_url, Auth::Session, false, &content_type, || {
                multipart(&request, file, &boundary)
            })?;
        self.wait_operation(answer(&create_url, response)?)
    }

    /// Polls an Assets API operation until Roblox finishes it; its result.
    /// Being told to slow down only makes it wait: the upload itself was taken,
    /// and a caller who sees [`CloudError::RateLimited`] may send it again.
    pub(crate) fn wait_operation(&self, operation: Value) -> Result<Value, CloudError> {
        let started = Instant::now();
        let mut delay = Duration::from_millis(500);
        let mut current = operation;
        loop {
            if let Some(done) = finished(&current)? {
                return Ok(done);
            }
            if started.elapsed() > PROCESSING_LIMIT {
                return Err(CloudError::UnexpectedShape(format!(
                    "Roblox was still processing the upload after {}s",
                    PROCESSING_LIMIT.as_secs()
                )));
            }
            std::thread::sleep(delay);
            delay = (delay * 2).min(Duration::from_secs(5));
            let url = self.apis_url(&operation_path(&current)?);
            let polled = self
                .get_raw(&url, Auth::Session, true)
                .and_then(|response| answer(&url, response));
            match polled {
                Err(CloudError::RateLimited { retry_after }) => {
                    std::thread::sleep(Duration::from_secs(retry_after.unwrap_or(1).min(30)));
                }
                polled => current = polled?,
            }
        }
    }
}

/// A 2xx body as JSON; anything else as an error carrying Roblox's own words
/// where the body has them.
pub(crate) fn answer(url: &str, response: crate::client::RawResponse) -> Result<Value, CloudError> {
    if (200..300).contains(&response.status) {
        return Ok(serde_json::from_slice(&response.body)?);
    }
    let said = serde_json::from_slice::<Value>(&response.body)
        .ok()
        .as_ref()
        .and_then(crate::assets::complaint);
    match said {
        Some(message) if response.status != 429 => Err(CloudError::Refused {
            status: response.status,
            message,
        }),
        _ => Err(error::error_for_status(
            url,
            response.status,
            &response.headers,
        )),
    }
}

/// `None` while the operation runs; its `response` once it is done.
fn finished(operation: &Value) -> Result<Option<Value>, CloudError> {
    if !operation
        .get("done")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(None);
    }
    if let Some(error) = operation.get("error").filter(|e| !e.is_null()) {
        let message = crate::assets::complaint(error).unwrap_or_else(|| error.to_string());
        return Err(CloudError::Refused {
            status: error.get("code").and_then(Value::as_u64).unwrap_or(0) as u16,
            message,
        });
    }
    let response = operation.get("response").unwrap_or(&Value::Null);
    let state = response
        .pointer("/moderationResult/moderationState")
        .and_then(Value::as_str)
        .unwrap_or("");
    // The guide's sample says `MODERATION_STATE_APPROVED`, the schema
    // `Approved`: match the word, not the spelling.
    if state.to_ascii_lowercase().contains("rejected") {
        return Err(CloudError::Refused {
            status: 0,
            message: "Roblox moderation rejected the upload".to_string(),
        });
    }
    Ok(Some(response.clone()))
}

/// The new asset's id in a finished operation's `response`.
pub(crate) fn asset_id(response: &Value) -> Result<u64, CloudError> {
    // The schema says int64, the guide's sample a string: take either.
    let id = match response.get("assetId") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    };
    id.ok_or_else(|| CloudError::UnexpectedShape("finished upload names no assetId".to_string()))
}

fn operation_path(operation: &Value) -> Result<String, CloudError> {
    let id = operation
        .get("operationId")
        .and_then(Value::as_str)
        .or_else(|| {
            operation
                .get("path")
                .and_then(Value::as_str)
                .and_then(|path| path.strip_prefix("operations/"))
        })
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .ok_or_else(|| CloudError::UnexpectedShape("upload answered no operation".to_string()))?;
    Ok(format!("/assets/user-auth/v1/operations/{id}"))
}

/// The `request` field's JSON.
fn request(
    asset_type: &str,
    display_name: &str,
    description: &str,
    creator: Owner,
    price: Option<u64>,
) -> Value {
    let creator = match creator {
        Owner::User(id) => json!({ "userId": id.to_string() }),
        Owner::Group(id) => json!({ "groupId": id.to_string() }),
    };
    let mut context = json!({ "creator": creator });
    if let Some(price) = price {
        context["expectedPrice"] = json!(price);
    }
    json!({
        "assetType": asset_type,
        "displayName": display_name,
        "description": description,
        "creationContext": context,
    })
}

/// The `request` and `fileContent` fields the endpoint takes, as
/// `multipart/form-data`: the body's length and a reader that sends the
/// framing around the file's own bytes as they are read.
pub(crate) fn multipart<'a>(
    request: &Value,
    file: &ModelFile<'a>,
    boundary: &str,
) -> std::io::Result<(u64, impl Read + Send + 'a)> {
    // A header value cannot hold a quote or a line break.
    let name: String = file
        .name
        .chars()
        .filter(|c| !matches!(c, '"' | '\r' | '\n'))
        .collect();
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"request\"\r\n\
         Content-Type: application/json\r\n\r\n{request}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"fileContent\"; filename=\"{name}\"\r\n\
         Content-Type: {}\r\n\r\n",
        file.content_type
    )
    .into_bytes();
    let tail = format!("\r\n--{boundary}--\r\n").into_bytes();
    let (length, content): (u64, Box<dyn Read + Send + 'a>) = match file.content {
        FileContent::Bytes(bytes) => (bytes.len() as u64, Box::new(bytes)),
        FileContent::Disk(path) => {
            let opened = std::fs::File::open(path)?;
            let length = opened.metadata()?.len();
            // `take` holds the body to the length already announced even if
            // the file grows while it uploads.
            (length, Box::new(opened.take(length)))
        }
    };
    let total = head.len() as u64 + length + tail.len() as u64;
    Ok((
        total,
        Cursor::new(head).chain(content).chain(Cursor::new(tail)),
    ))
}

/// A boundary for a file too big to scan: 128 random bits, which no real
/// file will happen to contain.
fn random_boundary() -> String {
    let mut bits = [0u8; 16];
    getrandom::fill(&mut bits).expect("OS random number generator");
    let hex: String = bits.iter().map(|b| format!("{b:02x}")).collect();
    format!("rbx-native-{hex}")
}

/// A boundary that does not occur in `bytes`, as RFC 2046 requires.
pub(crate) fn boundary(bytes: &[u8]) -> String {
    (0u32..)
        .map(|n| format!("rbx-native-{n:08x}"))
        .find(|candidate| {
            !bytes
                .windows(candidate.len())
                .any(|window| window == candidate.as_bytes())
        })
        .expect("some boundary is absent from any finite body")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole body `multipart` streams, checked against its stated length.
    fn sent(request: &Value, file: &ModelFile, boundary: &str) -> Vec<u8> {
        let (length, mut reader) = multipart(request, file, boundary).unwrap();
        let mut body = Vec::new();
        reader.read_to_end(&mut body).unwrap();
        assert_eq!(body.len() as u64, length);
        body
    }

    #[test]
    fn a_file_on_disk_is_streamed_whole_between_the_framing() {
        let dir = std::env::temp_dir().join(format!("rbx-cloud-stream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clip.mp4");
        let content: Vec<u8> = (0..200_000u32).map(|n| n as u8).collect();
        std::fs::write(&path, &content).unwrap();
        let file = ModelFile {
            name: "clip.mp4",
            content_type: "video/mp4",
            content: FileContent::Disk(&path),
        };
        let boundary = random_boundary();
        let body = sent(
            &request("Video", "Clip", "", Owner::User(1), Some(2000)),
            &file,
            &boundary,
        );
        std::fs::remove_dir_all(&dir).unwrap();
        let marker = b"Content-Type: video/mp4\r\n\r\n";
        let start = body
            .windows(marker.len())
            .position(|w| w == marker)
            .unwrap()
            + marker.len();
        assert_eq!(&body[start..start + content.len()], &content[..]);
        assert_eq!(
            &body[start + content.len()..],
            format!("\r\n--{boundary}--\r\n").as_bytes()
        );
        assert_ne!(boundary, random_boundary());
        assert!(
            boundary.len() > 32 && boundary.len() <= 70,
            "RFC 2046 caps a boundary at 70"
        );
    }

    #[test]
    fn the_body_carries_the_request_then_the_file() {
        let file = ModelFile {
            name: "freeze\".gltf",
            content_type: "model/gltf+json",
            content: FileContent::Bytes(b"{}"),
        };
        let body = sent(
            &request("Model", "Name", "Desc", Owner::User(42), None),
            &file,
            "B",
        );
        let text = String::from_utf8(body).unwrap();
        assert!(text.starts_with("--B\r\nContent-Disposition: form-data; name=\"request\""));
        assert!(text.contains("\"assetType\":\"Model\""));
        assert!(text.contains("\"userId\":\"42\""));
        assert!(text.contains(
            "filename=\"freeze.gltf\"\r\nContent-Type: model/gltf+json\r\n\r\n{}\r\n--B--\r\n"
        ));
    }

    #[test]
    fn an_animation_goes_up_as_rbxm_for_a_group() {
        let file = ModelFile {
            name: "animation.rbxm",
            content_type: "model/x-rbxm",
            content: FileContent::Bytes(b"<roblox!"),
        };
        let body = sent(
            &request("Animation", "Walk", "", Owner::Group(7), None),
            &file,
            "B",
        );
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains("\"assetType\":\"Animation\""));
        assert!(text.contains("\"creator\":{\"groupId\":\"7\"}"));
        assert!(!text.contains("userId"));
        assert!(text.contains("Content-Type: model/x-rbxm\r\n\r\n<roblox!"));
    }

    #[test]
    fn image_bytes_are_sniffed() {
        assert_eq!(Client::image_kind(b"\xFF\xD8\xFF\xE0jfif").1, "image/jpeg");
        assert_eq!(Client::image_kind(b"BM...").1, "image/bmp");
        assert_eq!(Client::image_kind(b"\x89PNG\r\n").1, "image/png");
    }

    #[test]
    fn an_image_goes_up_as_a_png_decal() {
        let file = ModelFile {
            name: "image.png",
            content_type: "image/png",
            content: FileContent::Bytes(b"png"),
        };
        let body = sent(
            &request("Decal", "Icon", "", Owner::User(7), None),
            &file,
            "B",
        );
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains("\"assetType\":\"Decal\""));
        assert!(text.contains("filename=\"image.png\"\r\nContent-Type: image/png\r\n\r\npng\r\n"));
    }

    /// Uploads a 1 × 1 PNG as a `Decal` through the stored key (it needs
    /// `asset:read` and `asset:write`) and checks the id it returns
    /// downloads as the image itself, not a decal model wrapping one.
    /// Creates a real asset in the signed-in user's inventory, hence ignored:
    /// `cargo test -p rbx_cloud image_round_trip -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn image_round_trip() {
        const PNG: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99,
            0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let client = Client::signed_in();
        let user = client.whoami().unwrap().id;
        let id = client
            .create_image_asset("rbx-native image test", "", user, FileContent::Bytes(PNG))
            .unwrap();
        std::thread::sleep(Duration::from_secs(5));
        let content = client.asset(id).unwrap();
        eprintln!(
            "decal upload gave asset {id}: {} bytes",
            content.bytes.len()
        );
        assert!(
            content.bytes.starts_with(b"\x89PNG"),
            "asset {id} is not the image itself"
        );
    }

    #[test]
    fn a_model_upload_posts_then_polls_until_done() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        // The first answers the empty request that fetches a CSRF token.
        let answers = [
            r#"{}"#,
            r#"{"path":"operations/op1","done":false}"#,
            r#"{"path":"operations/op1","done":true,"response":{"assetId":"555"}}"#,
        ];
        let server = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut buf = [0u8; 4096];
                let head_end = loop {
                    if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        break at + 4;
                    }
                    let n = stream.read(&mut buf).unwrap();
                    assert!(n > 0, "client closed before the headers ended");
                    request.extend_from_slice(&buf[..n]);
                };
                let head = String::from_utf8_lossy(&request[..head_end]).to_string();
                let length = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                while request.len() < head_end + length {
                    let n = stream.read(&mut buf).unwrap();
                    assert!(n > 0, "client closed before the body ended");
                    request.extend_from_slice(&buf[..n]);
                }
                let body = String::from_utf8_lossy(&request[head_end..]).to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                    answer.len()
                );
                seen.push((head, body));
            }
            seen
        });
        let file = ModelFile {
            name: "hat.fbx",
            content_type: "model/fbx",
            content: FileContent::Bytes(b"fbx"),
        };
        let client =
            Client::with_session(crate::heartbeats::SessionCookie::mock()).with_apis_root(root);
        let id = client
            .create_model_asset("Hat", "d", Owner::Group(9), &file)
            .unwrap();
        assert_eq!(id, 555);

        let seen = server.join().unwrap();
        assert_eq!(seen[0].1, "");
        let (post, multipart) = &seen[1];
        assert!(
            post.starts_with("POST /assets/user-auth/v1/assets "),
            "{post}"
        );
        assert!(
            post.to_lowercase()
                .contains("cookie: .roblosecurity=rbx-native-mock-session"),
            "{post}"
        );
        assert!(multipart.contains("\"assetType\":\"Model\""), "{multipart}");
        assert!(multipart.contains("\"groupId\":\"9\""), "{multipart}");
        let (poll, _) = &seen[2];
        assert!(
            poll.starts_with("GET /assets/user-auth/v1/operations/op1 "),
            "{poll}"
        );
    }

    #[test]
    fn the_boundary_never_occurs_in_the_file() {
        let clash = b"xx rbx-native-00000000 yy";
        assert_eq!(boundary(clash), "rbx-native-00000001");
        assert_eq!(boundary(b""), "rbx-native-00000000");
    }

    #[test]
    fn a_running_operation_is_not_finished() {
        let running = json!({ "path": "operations/abc-123", "done": false });
        assert_eq!(finished(&running).unwrap(), None);
        assert_eq!(
            operation_path(&running).unwrap(),
            "/assets/user-auth/v1/operations/abc-123"
        );
        let fresh = json!({ "path": "operations/x", "operationId": "abc", "done": false });
        assert!(operation_path(&fresh).unwrap().ends_with("/abc"));
    }

    #[test]
    fn an_operation_id_that_could_change_the_url_is_refused() {
        let hostile = json!({ "path": "operations/../../x?y" });
        assert!(operation_path(&hostile).is_err());
    }

    #[test]
    fn the_guides_sample_answer_gives_its_asset_id() {
        // `creator-docs`, `cloud/guides/usage-assets.md`, "Example Response
        // for Get Operation".
        let done = json!({
            "path": "operations/x",
            "done": true,
            "response": {
                "path": "assets/2205400862",
                "assetId": "2205400862",
                "assetType": "ASSET_TYPE_DECAL",
                "moderationResult": { "moderationState": "MODERATION_STATE_APPROVED" }
            }
        });
        assert_eq!(
            asset_id(&finished(&done).unwrap().unwrap()).unwrap(),
            2205400862
        );
        let numeric = json!({ "done": true, "response": { "assetId": 7 } });
        assert_eq!(asset_id(&finished(&numeric).unwrap().unwrap()).unwrap(), 7);
    }

    #[test]
    fn a_failed_or_rejected_operation_says_why() {
        let failed = json!({ "done": true, "error": { "code": 3, "message": "bad file" } });
        assert!(matches!(
            finished(&failed),
            Err(CloudError::Refused { message, .. }) if message == "bad file"
        ));
        let rejected = json!({
            "done": true,
            "response": { "assetId": "1", "moderationResult": { "moderationState": "Rejected" } }
        });
        assert!(matches!(
            finished(&rejected),
            Err(CloudError::Refused { .. })
        ));
    }
}
