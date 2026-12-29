//! Command-line interface for Roblox's APIs, signed in as the session
//! `rbxstudio` stored (Sign in with Roblox): whoami, list experiences,
//! download a place, save a place file as a new (unpublished) version, fetch
//! an asset by id, or upload audio.

#[path = "main/upload_audio.rs"]
mod upload_audio;

use std::process::ExitCode;

use rbx_cloud::{Client, Owner, PublishMode, Visibility};

/// A fully parsed command line. Built before the keyring is touched, so a
/// typo or a missing argument never unlocks the user's credential store.
#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Whoami,
    List,
    Download { place_id: u64, out: String },
    Save { place_id: u64, file: String },
    Asset { asset_id: u64, out: String },
    UploadAudio(upload_audio::Options),
}

fn parse(mut args: impl Iterator<Item = String>, usage: &str) -> Result<Command, String> {
    let command = args.next().ok_or_else(|| usage.to_string())?;
    match command.as_str() {
        "--help" | "-h" => Ok(Command::Help),
        "whoami" => Ok(Command::Whoami),
        "list" => Ok(Command::List),
        "download" => Ok(Command::Download {
            place_id: next_u64_arg(&mut args, "placeId")?,
            out: args.next().ok_or("missing <out.rbxl> argument")?,
        }),
        "save" => Ok(Command::Save {
            place_id: next_u64_arg(&mut args, "placeId")?,
            file: args.next().ok_or("missing <file.rbxl> argument")?,
        }),
        "asset" => Ok(Command::Asset {
            asset_id: next_u64_arg(&mut args, "assetId")?,
            out: args.next().ok_or("missing <out> argument")?,
        }),
        "upload-audio" => upload_audio::parse(args).map(Command::UploadAudio),
        other => Err(format!("unknown command '{other}'\n{usage}")),
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args();
    let program = args.next().unwrap_or_else(|| "rbxcloud".to_string());
    let usage =
        format!("usage: {program} <whoami|list|download|save|asset|upload-audio> [args...]");

    let command = match parse(args, &usage) {
        Ok(Command::Help) => {
            println!("{usage}");
            return ExitCode::SUCCESS;
        }
        Ok(command) => command,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };

    // Neither a file Roblox would refuse nor a sign-in for this run alone
    // needs the user's credential store.
    if let Command::UploadAudio(options) = &command {
        let result = upload_audio::check(options).and_then(|()| {
            if !options.sign_in {
                return Ok(None);
            }
            let client = upload_audio::sign_in()?;
            let done = upload_audio::run(&client, options);
            if let Err(err) = client.end_session() {
                eprintln!("could not sign out: {err}");
            }
            done.map(Some)
        });
        match result {
            Ok(None) => {}
            Ok(Some(())) => return ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    rbx_cloud::session::install_stored();
    if std::env::var_os("RBX_API_KEY").is_none() {
        rbx_cloud::ApiKey::install(rbx_cloud::keyring::stored_api_key());
    }
    let client = Client::signed_in();

    let result = match command {
        Command::Help => Ok(()),
        Command::Whoami => run_whoami(&client),
        Command::List => run_list(&client),
        Command::Download { place_id, out } => run_download(&client, place_id, &out),
        Command::Save { place_id, file } => run_save(&client, place_id, &file),
        Command::Asset { asset_id, out } => run_asset(&client, asset_id, &out),
        Command::UploadAudio(options) => upload_audio::run(&client, &options),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_whoami(client: &Client) -> Result<(), String> {
    let account = client.whoami().map_err(|err| err.to_string())?;
    println!(
        "signed in as {} (@{}, user {})",
        account.display_name, account.name, account.id
    );
    Ok(())
}

fn run_list(client: &Client) -> Result<(), String> {
    let listing = client.list_experiences().map_err(|err| err.to_string())?;
    let mut experiences = listing.experiences.clone();
    // One group at a time: the group listing is rate-limited per IP, and
    // the client's retry waits out each 429.
    for group in &listing.groups {
        experiences.extend(
            client
                .group_experiences(group.id)
                .map_err(|err| err.to_string())?,
        );
    }
    let experiences = &experiences;
    if experiences.is_empty() {
        println!("no experiences found");
        return Ok(());
    }

    println!(
        "{:<14} {:<16} {:<9} {:<14} NAME",
        "UNIVERSE_ID", "ROOT_PLACE_ID", "VISIBILITY", "OWNER"
    );
    for experience in experiences {
        let owner = match experience.owner {
            Owner::User(id) => format!("user {id}"),
            Owner::Group(id) => format!("group {id}"),
        };
        println!(
            "{:<14} {:<16} {:<9} {:<14} {}",
            experience.universe_id,
            experience.root_place_id,
            format_visibility(&experience.visibility),
            owner,
            experience.name
        );
    }
    Ok(())
}

fn format_visibility(visibility: &Visibility) -> String {
    match visibility {
        Visibility::Public => "PUBLIC".to_string(),
        Visibility::Private => "PRIVATE".to_string(),
        Visibility::Other(raw) => raw.clone(),
    }
}

fn run_download(client: &Client, place_id: u64, out: &str) -> Result<(), String> {
    let bytes = client
        .download_place(place_id)
        .map_err(|err| err.to_string())?;
    std::fs::write(out, &bytes).map_err(|err| format!("failed to write '{out}': {err}"))?;
    println!("wrote {} bytes to {out}", bytes.len());
    Ok(())
}

/// `save <placeId> <file>`: uploads `file` as a Saved version,
/// it does not go live, and prints the version number or Roblox's refusal.
fn run_save(client: &Client, place_id: u64, file: &str) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|err| format!("failed to read '{file}': {err}"))?;
    let version = client
        .publish_place(place_id, &bytes, PublishMode::Saved)
        .map_err(|err| err.to_string())?;
    println!("saved as version {version}");
    Ok(())
}

fn run_asset(client: &Client, asset_id: u64, out: &str) -> Result<(), String> {
    let content = client.asset(asset_id).map_err(|err| err.to_string())?;
    std::fs::write(out, &content.bytes).map_err(|err| format!("failed to write '{out}': {err}"))?;
    match content.asset_type_id {
        Some(id) => println!("assetTypeId: {id}"),
        None => println!("assetTypeId: unknown"),
    }
    println!("wrote {} bytes to {out}", content.bytes.len());
    Ok(())
}

fn next_u64_arg(args: &mut impl Iterator<Item = String>, name: &str) -> Result<u64, String> {
    let raw = args
        .next()
        .ok_or_else(|| format!("missing <{name}> argument"))?;
    raw.parse::<u64>()
        .map_err(|_| format!("'{raw}' is not a valid {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &[&str]) -> Result<Command, String> {
        parse(line.iter().map(|s| s.to_string()), "usage")
    }

    #[test]
    fn help_flags_ask_for_the_usage_text() {
        assert_eq!(parsed(&["--help"]), Ok(Command::Help));
        assert_eq!(parsed(&["-h"]), Ok(Command::Help));
    }

    #[test]
    fn unknown_command_fails_before_any_key_is_needed() {
        let err = parsed(&["bogus"]).unwrap_err();
        assert!(err.starts_with("unknown command 'bogus'"));
        assert_eq!(parsed(&[]).unwrap_err(), "usage");
    }

    #[test]
    fn known_commands_check_their_arguments_up_front() {
        assert_eq!(parsed(&["whoami"]), Ok(Command::Whoami));
        assert_eq!(
            parsed(&["download", "7", "o.rbxl"]),
            Ok(Command::Download {
                place_id: 7,
                out: "o.rbxl".into()
            })
        );
        assert!(parsed(&["download", "x", "o"])
            .unwrap_err()
            .contains("placeId"));
        assert!(parsed(&["save", "1"]).unwrap_err().contains("file.rbxl"));
        assert!(parsed(&["asset", "5"]).unwrap_err().contains("<out>"));
    }
}
