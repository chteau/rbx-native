//! The `roblox-player:` launch roblox.com's Play button hands the client:
//! a join ticket signs it in as one account for this join, whatever account
//! the client app itself is signed in to. That is how a second client joins
//! the sandbox as a second account.

use percent_encoding::utf8_percent_encode;

use super::LAUNCH_DATA_SET;

/// `roblox-player:1+launchmode:play+gameinfo:<ticket>+…` joining `place_id`,
/// in the server `job_id` when given (`RequestGameJob`), wherever
/// matchmaking puts it otherwise (`RequestGame`). `launch_ms` is the Unix
/// time in milliseconds, `tracker` the browser tracker id the place
/// launcher wants twice. The ticket is a secret: never log the result.
pub fn ticket_join_uri(
    ticket: &str,
    place_id: u64,
    job_id: Option<&str>,
    launch_ms: u64,
    tracker: u64,
) -> String {
    let launcher = match job_id {
        Some(job) => format!(
            "https://www.roblox.com/Game/PlaceLauncher.ashx?request=RequestGameJob\
             &browserTrackerId={tracker}&placeId={place_id}&gameId={job}\
             &isPlayTogetherGame=false"
        ),
        None => format!(
            "https://www.roblox.com/Game/PlaceLauncher.ashx?request=RequestGame\
             &browserTrackerId={tracker}&placeId={place_id}&isPlayTogetherGame=false"
        ),
    };
    let launcher = utf8_percent_encode(&launcher, LAUNCH_DATA_SET);
    format!(
        "roblox-player:1+launchmode:play+gameinfo:{ticket}+launchtime:{launch_ms}\
         +placelauncherurl:{launcher}+browsertrackerid:{tracker}\
         +robloxLocale:en_us+gameLocale:en_us+channel:+LaunchExp:InApp"
    )
}

#[cfg(test)]
mod tests {
    use super::ticket_join_uri;

    fn launcher_of(uri: &str) -> String {
        let encoded = uri
            .split('+')
            .find_map(|part| part.strip_prefix("placelauncherurl:"))
            .unwrap();
        percent_encoding::percent_decode_str(encoded)
            .decode_utf8()
            .unwrap()
            .into_owned()
    }

    #[test]
    fn a_job_id_pins_the_server() {
        let uri = ticket_join_uri("T", 91999266447328, Some("a-b-c"), 1700, 42);
        assert!(uri.starts_with("roblox-player:1+launchmode:play+gameinfo:T+launchtime:1700+"));
        assert!(uri.contains("+browsertrackerid:42+"));
        let launcher = launcher_of(&uri);
        assert!(launcher.contains("request=RequestGameJob"), "{launcher}");
        assert!(
            launcher.contains("&placeId=91999266447328&gameId=a-b-c&"),
            "{launcher}"
        );
    }

    #[test]
    fn without_a_job_matchmaking_picks() {
        let launcher = launcher_of(&ticket_join_uri("T", 7, None, 1, 2));
        assert!(launcher.contains("request=RequestGame&"), "{launcher}");
        assert!(!launcher.contains("gameId"), "{launcher}");
    }

    #[test]
    fn the_launcher_url_stays_one_uri_field() {
        let uri = ticket_join_uri("T", 7, Some("x"), 1, 2);
        let field = uri
            .split('+')
            .find(|p| p.starts_with("placelauncherurl:"))
            .unwrap();
        assert!(!field.contains('&') && !field.contains('?'), "{field}");
    }
}
