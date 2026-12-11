//! Canned answers for scripted captures of the launcher, so every screen
//! state can be shot without a network, a sign-in, or a particular account:
//!
//! - `RBX_STUDIO_LAUNCHER_GAMES=list|loading|empty|signedout` answers My
//!   Games, signed in as [`OWNER`] except for `signedout`.
//! - `RBX_STUDIO_LAUNCHER_SHARED=list|loading|empty|signedout|failed`
//!   answers Shared with me (see `home_window::shared`).
//! - `RBX_STUDIO_LAUNCHER_FOLDER=<dir>` answers the folder picker.
//!
//! The data matches the design mock-ups, so a capture diffs against them.

use rbx_cloud::{Experience, Experiences, Group, Owner, Visibility};

pub(super) const FOLDER_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_FOLDER";
pub(super) const GAMES_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_GAMES";

/// Who the canned Home is signed in as.
pub(super) const OWNER: &str = "Builderman";

pub(super) fn games(which: &str) -> Option<Experiences> {
    let game = |universe_id, root_place_id, name: &str, visibility, owner| Experience {
        universe_id,
        root_place_id,
        name: name.to_string(),
        visibility,
        owner,
    };
    let me = Owner::User(925308243);
    let group = Owner::Group(35120411);
    match which {
        "loading" => None,
        "empty" => Some(Experiences::default()),
        _ => Some(Experiences {
            experiences: vec![
                game(
                    9828239630,
                    12840211733,
                    "Fragment - Demo",
                    Visibility::Public,
                    me,
                ),
                game(
                    9440522195,
                    10982334120,
                    "[NEW] MARKED",
                    Visibility::Public,
                    me,
                ),
                game(
                    6053515322,
                    15530827741,
                    "Copy of Test",
                    Visibility::Private,
                    me,
                ),
                game(
                    3401771940,
                    9211457608,
                    "Swim For Treasure",
                    Visibility::Public,
                    me,
                ),
                game(
                    5537139473,
                    16004419372,
                    "Knife Combat",
                    Visibility::Public,
                    me,
                ),
                game(5078320679, 14471190058, "Echoes", Visibility::Private, me),
                game(
                    4760001234,
                    13377020641,
                    "[BETA!] Cardverse",
                    Visibility::Public,
                    group,
                ),
                game(
                    4760001235,
                    13377101844,
                    "Cardverse Lobby",
                    Visibility::Public,
                    group,
                ),
            ],
            groups: vec![Group {
                id: 35120411,
                name: "Cardverse Community".to_string(),
            }],
        }),
    }
}
