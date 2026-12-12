//! `POST auth.roblox.com/v1/authentication-ticket`: a one-use ticket that
//! signs a Roblox client in as the session's account for one join, the way
//! roblox.com's Play button starts the player. The ticket is a secret for
//! the minute it lives: it goes to the client's launch URI and nowhere else.

use crate::client::{Auth, Client};
use crate::error::{self, CloudError};

/// The answer header carrying the ticket.
const TICKET_HEADER: &str = "rbx-authentication-ticket";

impl Client {
    /// A fresh join ticket for the session's account.
    pub fn authentication_ticket(&self) -> Result<String, CloudError> {
        let url = self.web_url("auth", "/v1/authentication-ticket");
        let response = self.write(
            Auth::Session,
            &url,
            |agent| {
                agent
                    .post(&url)
                    .content_type("application/json")
                    // Roblox refuses a ticket asked for without a roblox.com referer.
                    .header("Referer", "https://www.roblox.com/")
            },
            |req| req.send(&b"{}"[..]),
        )?;
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                &url,
                response.status,
                &response.headers,
            ));
        }
        response
            .headers
            .get(TICKET_HEADER)
            .and_then(|v| v.to_str().ok())
            .filter(|ticket| !ticket.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| CloudError::UnexpectedShape(format!("{url} answered without a ticket")))
    }
}

#[cfg(test)]
mod tests {
    use crate::heartbeats::SessionCookie;
    use crate::web::serve::serve;
    use crate::Client;

    #[test]
    fn the_ticket_comes_from_the_header_after_the_csrf_retry() {
        let (root, served) = serve(vec![
            (403, "x-csrf-token: fresh\r\n", "{}"),
            (200, "rbx-authentication-ticket: one-use\r\n", ""),
        ]);
        let client = Client::with_session(SessionCookie::mock()).with_web_root(&root);
        assert_eq!(client.authentication_ticket().unwrap(), "one-use");
        let requests = served.join().unwrap();
        assert_eq!(requests.len(), 2);
        let last = requests[1].to_lowercase();
        assert!(
            last.starts_with("post /auth/v1/authentication-ticket "),
            "{last}"
        );
        assert!(last.contains("referer: https://www.roblox.com/"), "{last}");
        assert!(last.contains("x-csrf-token: fresh"), "{last}");
    }

    #[test]
    fn an_answer_without_a_ticket_is_an_error() {
        let (root, served) = serve(vec![(200, "", "")]);
        let client = Client::with_session(SessionCookie::mock()).with_web_root(&root);
        assert!(client.authentication_ticket().is_err());
        served.join().unwrap();
    }

    #[test]
    fn signed_out_sends_nothing() {
        assert!(Client::anonymous().authentication_ticket().is_err());
    }
}
