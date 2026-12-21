//! `publish_new_experience` (the MCP tool): File › Publish as New
//! Experience… without the forms. The experience is made as the signed-in
//! user, named, the place uploaded over its start place, and the file
//! linked to it like a pick, even when a later step failed, so the next
//! publish goes there rather than making another.

use gpui_kit::{AppContext as _, Context};
use rbx_cloud::{CloudError, Experience, NewExperience, PublishMode, PublishedNew};
use serde_json::json;

use crate::mcp::endpoint::Request;
use crate::mcp::protocol::job_reply;
use crate::mcp::text_content;

use super::upload::{describe, mocked, outcome};
use super::{Failure, Shell, Target, MOCK_VARIABLE, SOURCE};

/// What went wrong before anything existed on Roblox, in words for a
/// client to act on.
pub(super) fn not_created(err: &CloudError) -> String {
    let why = match err {
        CloudError::NotSignedIn | CloudError::Refused { status: 401, .. } => {
            "The editor isn't signed in to Roblox (or the sign-in expired): ask the user to sign \
             in from Settings \u{203a} Account."
        }
        CloudError::Refused { status: 403, .. } => {
            "Roblox refused: this account can't create an experience there. For a group, the \
             user's role needs permission to create experiences."
        }
        CloudError::Refused { status: 429, .. } | CloudError::RateLimited { .. } => {
            "Roblox is rate limiting experience creation: wait a minute before trying again."
        }
        _ => "Roblox refused it.",
    };
    format!("No experience was created. {why} ({err})")
}

/// The group named `name`, ignoring case, among those the user may
/// create experiences in.
pub(super) fn group_by_name(groups: &[rbx_cloud::CreatorGroup], name: &str) -> Result<u64, String> {
    groups
        .iter()
        .find(|group| group.name.eq_ignore_ascii_case(name))
        .map(|group| group.id)
        .ok_or_else(|| {
            let names: Vec<&str> = groups.iter().map(|group| group.name.as_str()).collect();
            match names[..] {
                [] => format!(
                    "No group named {name}: this account can't create experiences in any group."
                ),
                _ => format!(
                    "No group named {name} this account can create experiences in. Its groups \
                     that allow it: {}.",
                    names.join(", ")
                ),
            }
        })
}

/// Blocking: the whole Roblox side, or the mock's stand-in for it.
fn run(
    mut details: NewExperience,
    group_name: Option<String>,
    bytes: &[u8],
    mode: PublishMode,
) -> Result<PublishedNew, String> {
    if let Ok(which) = std::env::var(MOCK_VARIABLE) {
        return Ok(PublishedNew {
            created: rbx_cloud::CreatedExperience {
                universe_id: 1,
                root_place_id: 2,
            },
            naming: None,
            upload: mocked(&which),
        });
    }
    let cookie =
        rbx_cloud::session::current().ok_or_else(|| not_created(&CloudError::NotSignedIn))?;
    if let Some(name) = group_name {
        let groups = rbx_cloud::creator_groups(&cookie).map_err(|err| not_created(&err))?;
        details.group = Some(group_by_name(&groups, &name)?);
    }
    rbx_cloud::publish_new_experience(
        &cookie,
        &rbx_cloud::Client::signed_in(),
        &details,
        bytes,
        mode,
    )
    .map_err(|err| not_created(&err))
}

impl Shell {
    pub(in crate::shell) fn mcp_publish_new(
        &mut self,
        request: Request,
        id: serde_json::Value,
        details: NewExperience,
        group_name: Option<String>,
        mode: PublishMode,
        cx: &mut Context<Self>,
    ) {
        let refuse = |request: Request, message: String| {
            request.answer(Some(job_reply(id.clone(), Err(message))));
        };
        if self.roblox.busy {
            return refuse(
                request,
                "Another upload to Roblox is still running.".to_owned(),
            );
        }
        let (bytes, warning) = match self.encode_upload(cx) {
            Ok(encoded) => encoded,
            Err(message) => {
                return refuse(request, format!("The place couldn't be encoded: {message}"))
            }
        };
        self.roblox.busy = true;
        let name = details.name.clone();
        let group = details.group;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { run(details, group_name, &bytes, mode) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.roblox.busy = false;
                let reply = shell.landed_new(result, name, group, mode, warning, cx);
                request.answer(Some(job_reply(
                    id,
                    reply.map(|text| vec![text_content(&text)]),
                )));
                cx.notify();
            });
        })
        .detach();
    }

    /// Links the file to what was made and reports each step in Output;
    /// the tool's answer.
    fn landed_new(
        &mut self,
        result: Result<PublishedNew, String>,
        name: String,
        group: Option<u64>,
        mode: PublishMode,
        warning: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let done = result?;
        let created = done.created;
        let note = done.naming.as_ref().map(|err| {
            t!(
                "launcher-name-refused",
                id = created.universe_id,
                reason = err
            )
        });
        let experience = Experience {
            universe_id: created.universe_id,
            root_place_id: created.root_place_id,
            name: name.clone(),
            visibility: rbx_cloud::Visibility::Private,
            owner: match group {
                Some(id) => rbx_cloud::Owner::Group(id),
                None => rbx_cloud::Owner::User(0),
            },
        };
        let linked = self.link_picked(experience, note.clone(), cx).is_some();
        let target = Target::of_created(created);
        let upload = done.upload.map_err(|err| Failure {
            message: describe(&err),
            unchanged: false,
        });
        let feedback = outcome(target, mode, &upload);
        self.output.push(SOURCE, feedback.clone());
        self.command_bar.set_feedback(feedback);
        self.roblox.changes += u64::from(upload.is_ok());
        let mut warnings: Vec<String> = note.into_iter().collect();
        if !linked {
            warnings.push("The file couldn't be linked to the new place; see Output.".to_owned());
        }
        match upload {
            Ok(version) => {
                warnings.extend(warning.inspect(|text| {
                    self.output
                        .push(SOURCE, crate::command_bar::Feedback::Warning(text.clone()))
                }));
                let answer = json!({
                    "universeId": created.universe_id,
                    "placeId": created.root_place_id,
                    "name": name,
                    "visibility": "Private",
                    "version": version,
                    "published": mode == PublishMode::Published,
                    "linked": linked,
                    "dashboard": format!(
                        "https://create.roblox.com/dashboard/creations/experiences/{}/overview",
                        created.universe_id
                    ),
                    "warnings": warnings,
                });
                Ok(serde_json::to_string_pretty(&answer).unwrap_or_default())
            }
            Err(failure) => Err(format!(
                "Created private experience {} (start place {}){}, but uploading the place \
                 failed: {}. Don't call this tool again for it: the file is linked, so File \
                 \u{203a} Publish uploads to it. {}",
                created.universe_id,
                created.root_place_id,
                if linked {
                    " and linked the file to it"
                } else {
                    ""
                },
                failure.message,
                warnings.join(" ")
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_is_found_by_name_whatever_its_case() {
        let groups = [rbx_cloud::CreatorGroup {
            id: 5,
            name: "Builders".into(),
        }];
        assert_eq!(group_by_name(&groups, "builders"), Ok(5));
        let missing = group_by_name(&groups, "Other").unwrap_err();
        assert!(missing.contains("Builders"), "{missing}");
        assert!(group_by_name(&[], "Other").is_err());
    }

    #[test]
    fn refusals_before_creating_say_nothing_was_made() {
        let refused = |status| CloudError::Refused {
            status,
            message: "x".into(),
        };
        assert!(not_created(&CloudError::NotSignedIn).contains("sign in"));
        assert!(not_created(&refused(403)).contains("permission"));
        assert!(not_created(&refused(429)).contains("rate limiting"));
        assert!(not_created(&refused(500)).starts_with("No experience was created."));
    }
}
