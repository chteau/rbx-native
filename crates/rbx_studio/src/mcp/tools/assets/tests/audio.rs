use serde_json::{json, Value};

use super::super::super::tests::{place, run};
use super::{json_body, mock};

#[test]
fn upload_audio_puts_each_file_in_the_group_or_says_why_not() {
    let seen = mock(|target, body| match target {
        t if t.starts_with("POST /assets/user-auth/v1/assets") && body.is_empty() => {
            (200, b"{}".to_vec())
        }
        t if t.starts_with("POST /assets/user-auth/v1/assets") => json_body(json!({
            "path": "operations/op1",
            "done": true,
            "response": { "assetId": "72" },
        })),
        _ => (404, Vec::new()),
    });
    let dir = std::env::temp_dir().join(format!("rbx-mcp-audio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let door = dir.join("door.ogg");
    std::fs::write(&door, b"OggS").unwrap();
    let wrong = dir.join("door.m4a");
    std::fs::write(&wrong, b"m4a").unwrap();
    let (error, text) = run(
        &place(),
        "upload_audio",
        json!({ "filePaths": [door, wrong, "door.ogg"], "groupId": "7" }),
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer[door.to_str().unwrap()], "rbxassetid://72");
    assert_eq!(
        answer[wrong.to_str().unwrap()],
        "Error Upload: Roblox takes audio as .mp3, .ogg, .wav or .flac"
    );
    assert_eq!(
        answer["door.ogg"],
        "Error Upload: give the file's full path"
    );
    let seen = seen.lock().unwrap();
    let sent: Vec<_> = seen
        .iter()
        .filter(|(target, body)| target.starts_with("POST /assets/") && !body.is_empty())
        .map(|(_, body)| String::from_utf8_lossy(body).into_owned())
        .collect();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("\"groupId\"") && sent[0].contains("\"Audio\""));
    assert!(sent[0].contains("\"expectedPrice\":0"), "{}", sent[0]);
}

#[test]
fn upload_audio_checks_its_arguments_before_calling_roblox() {
    for (arguments, says) in [
        (json!({}), "filePaths"),
        (json!({ "filePaths": [] }), "empty"),
        (json!({ "filePaths": [1] }), "strings"),
        (json!({ "filePaths": vec!["/a.ogg"; 21] }), "at most 20"),
        (
            json!({ "filePaths": ["/a.ogg"], "groupId": "x" }),
            "groupId",
        ),
    ] {
        let (error, text) = run(&place(), "upload_audio", arguments);
        assert!(error && text.contains(says), "{text}");
    }
}
