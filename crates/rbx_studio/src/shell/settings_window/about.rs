//! The About page (`Help › About RbxNative`): the version, where the source
//! lives, and the credits, one section per group of `crate::credits`.

use gpui_kit::*;

use crate::credits;
use crate::updater;

use super::kit::{ghost_icon, Row, Section};
use super::SettingsWindow;

const REPOSITORY: &str = "https://github.com/chteau/rbx-native";
const RELEASES: &str = "https://github.com/chteau/rbx-native/releases";

/// "v0.2.3" for a release, with a note for a local build.
pub(super) fn version() -> String {
    updater::current()
        .map(|v| format!("v{v}"))
        .unwrap_or_else(|| {
            t!(
                "settingswindow-about-dev-build",
                version = env!("CARGO_PKG_VERSION")
            )
        })
}

/// A row's link out, opened in the browser.
fn link(id: impl Into<ElementId>, label: &'static str, url: &'static str) -> impl IntoElement {
    ghost_icon(id, "external-link", label).on_click(move |_, _, cx| cx.open_url(url))
}

impl SettingsWindow {
    pub(super) fn about_page(&self) -> Vec<Section> {
        let mut help = Vec::new();
        // Touch builds: the first-run walkthrough, again.
        if crate::mobile::layout::enabled() {
            let shell = self.shell.clone();
            help.push(
                Row::new(
                    t!("mobileui-walk-again"),
                    ghost_icon(
                        "about-walkthrough",
                        "graduation-cap",
                        t!("mobileui-walk-start"),
                    )
                    .on_click(move |_, _, cx| {
                        shell.update(cx, |shell, cx| shell.start_walkthrough(cx));
                    }),
                )
                .describe(t!("mobileui-walk-again-describe")),
            );
        }
        let app = Section::new(
            "RbxNative",
            help.into_iter()
                .chain([
                    Row::new(
                        t!("settingswindow-about-version"),
                        link(
                            "about-releases",
                            t!("settingswindow-about-releases"),
                            RELEASES,
                        ),
                    )
                    .describe(version()),
                    Row::new(
                        t!("settingswindow-about-source"),
                        link(
                            "about-source",
                            t!("settingswindow-about-repository"),
                            REPOSITORY,
                        ),
                    )
                    .describe(t!("settingswindow-about-source-describe")),
                    Row::new(t!("settingswindow-about-licences"), div())
                        .describe(t!("settingswindow-about-licences-describe")),
                ])
                .collect(),
        );
        let groups = credits::groups().iter().enumerate().map(|(g, group)| {
            let rows = group
                .entries
                .iter()
                .enumerate()
                .map(|(e, credit)| {
                    Row::new(
                        credit.name.as_str(),
                        link(
                            ("about-credit", g * 100 + e),
                            t!("settingswindow-about-open-page"),
                            credit.url.as_str(),
                        ),
                    )
                    .chip(credit.license.as_str())
                    .describe(format!("{} \u{b7} {}", credit.owner, credit.used_for))
                })
                .collect();
            Section::new(group.title.as_str(), rows)
        });
        std::iter::once(app).chain(groups).collect()
    }
}
