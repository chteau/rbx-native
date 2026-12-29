//! `upload_audio`, ours: local sound files to Roblox as the signed-in user,
//! for them or a group they can upload to. Studio's server has nothing like
//! it, only a raw Open Cloud call.

use std::path::Path;

use rbx_cloud::{Client, CloudError, Owner};
use serde_json::{json, Map, Value};

use super::super::Outcome;
use super::{client, describe, key_owner};
use crate::mcp::Session;

pub(super) const NAME: &str = "upload_audio";

const DESCRIPTION: &str = "Uploaded by rbx-native.";
/// More would outlast the client's wait for an answer.
const MAX_BATCH: usize = 20;
/// Uploads going at once: Roblox allows far fewer of these per minute than
/// of images.
const AT_ONCE: usize = 4;

pub(super) fn upload(arguments: &Value, session: &mut Session) -> Outcome {
    let Some(files) = arguments.get("filePaths").and_then(Value::as_array) else {
        return Err("missing the `filePaths` argument: a list of local audio files".to_owned());
    };
    let files: Vec<String> = files
        .iter()
        .map(|file| file.as_str().map(str::to_owned))
        .collect::<Option<_>>()
        .ok_or("`filePaths` takes only strings")?;
    if files.is_empty() {
        return Err("`filePaths` is empty".to_owned());
    }
    if files.len() > MAX_BATCH {
        return Err(format!(
            "at most {MAX_BATCH} files per call: every upload waits on Roblox's processing"
        ));
    }
    let group = match arguments.get("groupId") {
        None | Some(Value::Null) => None,
        Some(id) => Some(
            id.as_u64()
                .or_else(|| id.as_str()?.parse().ok())
                .ok_or("`groupId` is a group's number")?,
        ),
    };
    session.deferred = Some(Box::new(move || upload_all(&files, group)));
    Ok(Value::Null)
}

fn upload_all(files: &[String], group: Option<u64>) -> Result<Value, String> {
    let client = client()?;
    let owner = match group {
        Some(id) => Owner::Group(id),
        None => Owner::User(key_owner(&client)?),
    };
    let mut answer = Map::new();
    for batch in files.chunks(AT_ONCE) {
        let outcomes: Vec<Result<u64, String>> = std::thread::scope(|scope| {
            let workers: Vec<_> = batch
                .iter()
                .map(|file| {
                    let client = &client;
                    scope.spawn(move || upload_one(client, owner, Path::new(file)))
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|_| Err("upload crashed".to_owned()))
                })
                .collect()
        });
        for (file, outcome) in batch.iter().zip(outcomes) {
            let value = match outcome {
                Ok(id) => format!("rbxassetid://{id}"),
                Err(why) => format!("Error Upload: {why}"),
            };
            answer.insert(file.clone(), json!(value));
        }
    }
    Ok(Value::String(Value::Object(answer).to_string()))
}

fn upload_one(client: &Client, owner: Owner, file: &Path) -> Result<u64, String> {
    if !file.is_absolute() {
        return Err("give the file's full path".to_owned());
    }
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    client
        .create_audio_asset(&name, DESCRIPTION, owner, file)
        .map_err(|err| match err {
            // The file itself, turned down before anything was sent.
            CloudError::Refused { status: 0, message } => message,
            err => describe(&err),
        })
}
