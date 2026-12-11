//! `GET users.roblox.com/v1/users/authenticated`: who the signed-in session
//! belongs to.

use serde::Deserialize;

use crate::client::{Auth, Client};
use crate::error::{self, CloudError};

/// The signed-in account.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub id: u64,
    pub name: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
}

impl Client {
    /// The account the session belongs to. A refused session reports
    /// itself through [`crate::expiry`] on the way.
    pub fn whoami(&self) -> Result<Account, CloudError> {
        let url = self.web_url("users", "/v1/users/authenticated");
        let response = self.get_raw(&url, Auth::Session, true)?;
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                &url,
                response.status,
                &response.headers,
            ));
        }
        Ok(serde_json::from_slice(&response.body)?)
    }
}

impl Client {
    /// `GET url` as the signed-in user, for reads only a signed-in user may
    /// make (Local Run's friends lists): the status and body. The session
    /// layer refuses any URL off roblox.com before sending.
    pub fn signed_get(&self, url: &str) -> Result<(u16, String), CloudError> {
        let response = self.get_raw(url, Auth::Session, true)?;
        Ok((
            response.status,
            String::from_utf8_lossy(&response.body).into_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heartbeats::SessionCookie;

    #[test]
    fn whoami_reads_the_authenticated_user() {
        let (root, served) = crate::web::serve::serve(vec![(
            200,
            "",
            r#"{"id":925308243,"name":"Cheeteau","displayName":"Cheeteau"}"#,
        )]);
        let client = Client::with_session(SessionCookie::mock()).with_web_root(&root);
        let account = client.whoami().unwrap();
        assert_eq!(account.id, 925308243);
        assert_eq!(account.display_name, "Cheeteau");
        let request = served.join().unwrap().remove(0);
        assert!(
            request.starts_with("GET /users/v1/users/authenticated "),
            "{request}"
        );
    }

    #[test]
    fn whoami_signed_out_sends_nothing() {
        let client = Client::anonymous();
        assert!(matches!(client.whoami(), Err(CloudError::NotSignedIn)));
    }
}
