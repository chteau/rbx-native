//! The "Copy bug report" text: a recording as a short Markdown summary that
//! reads well pasted into Discord or a GitHub issue.

use super::{clock, EventKind, Recording};

/// Rows a section lists before "…and N more": a whole report stays under
/// Discord's 2000-character message limit in the common case.
const SECTION_ROWS: usize = 8;
/// Longest a listed line's text gets before it is cut.
const LINE_CHARS: usize = 160;

fn cut(text: &str) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match one_line.char_indices().nth(LINE_CHARS) {
        Some((at, _)) => format!("{}…", &one_line[..at]),
        None => one_line,
    }
}

fn section(out: &mut String, title: &str, rows: &[String]) {
    if rows.is_empty() {
        return;
    }
    out.push_str(&format!("\n**{title}**\n"));
    for row in rows.iter().take(SECTION_ROWS) {
        out.push_str(&format!("- {row}\n"));
    }
    if rows.len() > SECTION_ROWS {
        out.push_str(&format!(
            "- {}\n",
            tn!(rows.len() - SECTION_ROWS, "playtests-report-more")
        ));
    }
}

/// `note` is the sender's own words, first when given. Times are UTC so
/// they read the same wherever the report is pasted.
pub(crate) fn bug_report(recording: &Recording, note: &str) -> String {
    let name_of = |user: u64| {
        recording
            .players
            .iter()
            .find(|player| player.user == user)
            .map_or_else(
                || t!("playtests-report-player", user = user),
                |player| player.name.clone(),
            )
    };
    let started = chrono::DateTime::from_timestamp(recording.started as i64, 0)
        .map(|at| at.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default();
    let summary = recording.summary();
    let players = recording
        .players
        .iter()
        .map(|player| player.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut out = format!(
        "**{}**\n",
        t!("playtests-report-title", name = cut(&recording.name))
    );
    let note = note.trim();
    if !note.is_empty() {
        out.push_str(&format!("> {}\n", cut(note)));
    }
    out.push_str(&format!(
        "{started} · {} · {}{} · {}\n",
        clock(recording.duration),
        tn!(summary.players, "playtests-players"),
        if players.is_empty() {
            String::new()
        } else {
            format!(" ({players})")
        },
        tn!(summary.deaths, "playtests-deaths"),
    ));
    let at = |t: f32| format!("`{}`", clock(t));
    let rows = |pick: &dyn Fn(&super::Event) -> Option<String>| -> Vec<String> {
        recording.events.iter().filter_map(pick).collect()
    };
    section(
        &mut out,
        t!("playtests-report-errors"),
        &rows(&|event| match event.kind {
            EventKind::Error => Some(format!(
                "{} {}",
                at(event.t),
                t!("playtests-report-error", message = cut(&event.label))
            )),
            EventKind::Warning => Some(format!(
                "{} {}",
                at(event.t),
                t!("playtests-report-warning", message = cut(&event.label))
            )),
            _ => None,
        }),
    );
    section(
        &mut out,
        t!("playtests-deaths"),
        &rows(&|event| {
            (event.kind == EventKind::Death)
                .then(|| format!("{} {}", at(event.t), name_of(event.user)))
        }),
    );
    section(
        &mut out,
        t!("playtests-report-markers"),
        &rows(&|event| {
            (event.kind == EventKind::Mark).then(|| match event.data.trim() {
                "" | "null" => format!("{} {}", at(event.t), cut(&event.label)),
                data => format!("{} {} `{}`", at(event.t), cut(&event.label), cut(data)),
            })
        }),
    );
    out
}
