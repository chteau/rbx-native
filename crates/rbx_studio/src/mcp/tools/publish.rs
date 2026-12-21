//! `publish_new_experience`, ours: File › Publish as New Experience… for a
//! client. The arguments are checked here; the shell creates the
//! experience as the signed-in user, uploads the place over its start
//! place and links the file to it (`shell::mcp::publish`).

use rbx_cloud::{NewExperience, PublishMode, PLAYABLE_DEVICES};
use serde_json::Value;

use super::{required_text, text_argument, Outcome};
use crate::mcp::{Job, Session};

pub(super) const NAME: &str = "publish_new_experience";

/// Roblox's limits on an experience's name and description, in characters.
const NAME_MAX: usize = 50;
const DESCRIPTION_MAX: usize = 1000;

pub(super) fn run(arguments: &Value, session: &mut Session) -> Outcome {
    session.job = Some(job(arguments)?);
    Ok(Value::Null)
}

fn job(arguments: &Value) -> Result<Job, String> {
    let name = required_text(arguments, "name")?.trim().to_owned();
    match name.chars().count() {
        0 => return Err("`name` is empty".to_owned()),
        n if n > NAME_MAX => return Err(format!("`name` is over {NAME_MAX} characters")),
        _ => {}
    }
    let description = text_argument(arguments, "description")
        .unwrap_or_default()
        .trim()
        .to_owned();
    if description.chars().count() > DESCRIPTION_MAX {
        return Err(format!(
            "`description` is over {DESCRIPTION_MAX} characters"
        ));
    }
    let group = match arguments.get("groupId") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|id| id.trim().parse().ok()))
                .ok_or("`groupId` must be a group id")?,
        ),
    };
    let group_name = text_argument(arguments, "groupName")
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    if group.is_some() && group_name.is_some() {
        return Err("give `groupId` or `groupName`, not both".to_owned());
    }
    let devices = match arguments.get("devices") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            let mut devices = Vec::new();
            for item in items {
                let wanted = item.as_str().unwrap_or_default().trim();
                let device = PLAYABLE_DEVICES
                    .iter()
                    .find(|device| device.eq_ignore_ascii_case(wanted))
                    .ok_or_else(|| {
                        format!("unknown device {item}: use {}", PLAYABLE_DEVICES.join(", "))
                    })?;
                devices.push((*device).to_owned());
            }
            if devices.is_empty() {
                return Err("`devices` is empty: leave it out for Roblox's default".to_owned());
            }
            devices
        }
        Some(_) => return Err("`devices` must be a list of device names".to_owned()),
    };
    let mode = match text_argument(arguments, "mode").map(str::trim) {
        None | Some("publish") => PublishMode::Published,
        Some("save") => PublishMode::Saved,
        Some(other) => return Err(format!("unknown mode {other}: use \"publish\" or \"save\"")),
    };
    Ok(Job::PublishNew {
        details: NewExperience {
            group,
            name,
            description,
            devices,
        },
        group_name,
        mode,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_full_call_becomes_the_job() {
        let job = job(&json!({
            "name": " My game ",
            "description": "About",
            "groupId": "5",
            "devices": ["computer", "VR"],
            "mode": "save",
        }))
        .unwrap();
        assert_eq!(
            job,
            Job::PublishNew {
                details: NewExperience {
                    group: Some(5),
                    name: "My game".into(),
                    description: "About".into(),
                    devices: vec!["Computer".into(), "VR".into()],
                },
                group_name: None,
                mode: PublishMode::Saved,
            }
        );
    }

    #[test]
    fn the_defaults_publish_a_user_owned_experience() {
        let Job::PublishNew {
            details,
            group_name,
            mode,
        } = job(&json!({ "name": "G", "groupName": "Builders" })).unwrap()
        else {
            panic!("not a publish");
        };
        assert_eq!(details.group, None);
        assert!(details.devices.is_empty());
        assert_eq!(group_name.as_deref(), Some("Builders"));
        assert_eq!(mode, PublishMode::Published);
    }

    #[test]
    fn bad_arguments_are_refused_before_anything_is_sent() {
        for arguments in [
            json!({}),
            json!({ "name": "  " }),
            json!({ "name": "a".repeat(51) }),
            json!({ "name": "G", "description": "d".repeat(1001) }),
            json!({ "name": "G", "devices": ["Toaster"] }),
            json!({ "name": "G", "devices": [] }),
            json!({ "name": "G", "groupId": 5, "groupName": "B" }),
            json!({ "name": "G", "mode": "live" }),
        ] {
            assert!(job(&arguments).is_err(), "{arguments}");
        }
    }
}
