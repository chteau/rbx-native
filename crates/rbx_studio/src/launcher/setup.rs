//! Whether a launch needs the "Sign in with Roblox" window, from the state
//! of the one credential: the Roblox sign-in.

/// The sign-in as a launch finds it. A check that could not reach Roblox
/// counts as `Present`: only a definite refusal is `Expired`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cred {
    Missing,
    Present,
    Expired,
}

/// The sign-in window to show, and why it shows again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SetupPlan {
    pub(crate) session_expired: bool,
}

impl SetupPlan {
    /// Home's "Sign in with Roblox".
    pub(crate) const SIGN_IN: SetupPlan = SetupPlan {
        session_expired: false,
    };

    /// The line saying why sign-in opened again; `None` the first time.
    pub(crate) fn reason(&self) -> Option<&'static str> {
        self.session_expired
            .then(|| t!("launcher5-reason-session-expired"))
    }
}

/// The sign-in window a launch without a place path needs, or `None` for
/// Home. `skipped` is "Skip for now" remembered; `forced` is `--setup`. A
/// skipped launch still opens it once the sign-in has expired.
pub(crate) fn plan(session: Cred, skipped: bool, forced: bool) -> Option<SetupPlan> {
    let wanted = match session {
        Cred::Present => forced,
        Cred::Missing => forced || !skipped,
        Cred::Expired => true,
    };
    wanted.then_some(SetupPlan {
        session_expired: session == Cred::Expired,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Cred::{Expired, Missing, Present};

    #[test]
    fn a_signed_in_launch_goes_home_unless_forced() {
        assert_eq!(plan(Present, false, false), None);
        assert_eq!(plan(Present, true, true), Some(SetupPlan::SIGN_IN));
    }

    #[test]
    fn a_skip_is_remembered_until_forced() {
        assert_eq!(plan(Missing, false, false), Some(SetupPlan::SIGN_IN));
        assert_eq!(plan(Missing, true, false), None);
        assert_eq!(plan(Missing, true, true), Some(SetupPlan::SIGN_IN));
    }

    #[test]
    fn an_expired_sign_in_always_comes_back_and_says_why() {
        let expired = plan(Expired, true, false).unwrap();
        assert!(expired.session_expired);
        assert_eq!(expired.reason(), Some("Your Roblox sign-in expired."));
        assert_eq!(SetupPlan::SIGN_IN.reason(), None);
    }
}
