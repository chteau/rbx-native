//! The Output panel's two filters, as `studio/output.md` lists them: by
//! message type ([`OutputFilter`]) and by context ([`ContextFilter`]).

use super::row_kind::RowKind;
use super::{game, OutputEntry};

/// Which entries [`super::OutputLog::filtered`] shows by type, Studio's own
/// Output window "filters output by type, such as **Error** or **Warning**".
/// One bucket per kind this editor produces: a `print`/successful run, an
/// info line (`TestService.Message` in a running game), a warning and an
/// error.
///
/// One bucket means exactly one kind, which is why a warning does not show
/// under `Output`: a bucket that quietly held two kinds would make the
/// warnings one unable to answer "what is *only* a warning".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum OutputFilter {
    #[default]
    All,
    Output,
    Info,
    Warnings,
    Errors,
}

impl OutputFilter {
    pub(super) const ALL: [OutputFilter; 5] = [
        OutputFilter::All,
        OutputFilter::Output,
        OutputFilter::Info,
        OutputFilter::Warnings,
        OutputFilter::Errors,
    ];

    pub(super) fn matches(self, entry: &OutputEntry) -> bool {
        match self {
            OutputFilter::All => true,
            OutputFilter::Output => entry.kind() == RowKind::Success,
            OutputFilter::Info => entry.kind() == RowKind::Info,
            OutputFilter::Warnings => entry.kind() == RowKind::Warning,
            OutputFilter::Errors => entry.is_error(),
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            OutputFilter::All => t!("output-filter-all"),
            OutputFilter::Output => t!("output-filter-output"),
            OutputFilter::Info => t!("output-filter-info"),
            OutputFilter::Warnings => t!("output-filter-warnings"),
            OutputFilter::Errors => t!("output-filter-errors"),
        }
    }
}

/// Which entries show by where they came from, Studio "filters output by
/// context, such as **Client**, **Server**, or **User Plugin**". Everything
/// that is not a message from the running game (a Command Bar run, an app
/// warning) is `Edit`, Studio's name for edit-mode output; what a plugin
/// printed is `User Plugin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ContextFilter {
    #[default]
    All,
    Edit,
    Server,
    Client,
    UserPlugin,
    /// One of several sandbox clients, by its number (see
    /// `game::GameMessage::client`).
    ClientNumber(u8),
}

impl ContextFilter {
    pub(super) const ALL: [ContextFilter; 5] = [
        ContextFilter::All,
        ContextFilter::Edit,
        ContextFilter::Server,
        ContextFilter::Client,
        ContextFilter::UserPlugin,
    ];

    pub(super) fn matches(self, entry: &OutputEntry) -> bool {
        match self {
            ContextFilter::All => true,
            ContextFilter::Edit => entry.context().is_none() && !entry.is_plugin(),
            // A local run is both sides at once.
            ContextFilter::Server => matches!(
                entry.context(),
                Some(game::Context::Server | game::Context::LocalRun)
            ),
            ContextFilter::Client => matches!(
                entry.context(),
                Some(game::Context::Client | game::Context::LocalRun)
            ),
            ContextFilter::UserPlugin => entry.is_plugin(),
            ContextFilter::ClientNumber(n) => entry.client() == Some(n),
        }
    }

    pub(super) fn label(self) -> String {
        match self {
            ContextFilter::ClientNumber(n) => client_label(n),
            fixed => fixed.fixed_label().to_owned(),
        }
    }

    fn fixed_label(self) -> &'static str {
        match self {
            ContextFilter::ClientNumber(_) => t!("output-context-client"),
            ContextFilter::All => t!("output-context-all"),
            ContextFilter::Edit => t!("output-context-edit"),
            ContextFilter::Server => t!("output-context-server"),
            ContextFilter::Client => t!("output-context-client"),
            ContextFilter::UserPlugin => t!("output-context-user-plugin"),
        }
    }
}

/// "Client 2": a numbered sandbox client, as its rows and the picker name it.
pub(crate) fn client_label(n: u8) -> String {
    t!("output-context-client-n", n = n)
}
