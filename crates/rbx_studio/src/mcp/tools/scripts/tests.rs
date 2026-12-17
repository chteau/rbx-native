use serde_json::json;

use super::super::tests::{place, run};

const GAME_LOOP: &str = "game.ServerScriptService.GameLoop";

#[test]
fn script_read_numbers_lines_as_studio_does_and_reads_a_range() {
    let dom = place();
    let (_, whole) = run(&dom, "script_read", json!({ "target_file": GAME_LOOP }));
    // Right-aligned to six, and the empty line after the last newline kept,
    // exactly as Studio printed TestPlace's scripts.
    assert_eq!(
        whole,
        "     1\u{2192}local rounds = 0\n     2\u{2192}print(\"Round start\")\n     \
         3\u{2192}rounds += 1\n     4\u{2192}"
    );
    let (_, middle) = run(
        &dom,
        "script_read",
        json!({
            "target_file": GAME_LOOP,
            "should_read_entire_file": false,
            "start_line_one_indexed": 2,
            "end_line_one_indexed_inclusive": 2,
        }),
    );
    assert_eq!(middle, "     2\u{2192}print(\"Round start\")");
    let (failed, _) = run(
        &dom,
        "script_read",
        json!({ "target_file": GAME_LOOP, "should_read_entire_file": false }),
    );
    assert!(failed, "a partial read needs both line numbers");
    let (failed, _) = run(
        &dom,
        "script_read",
        json!({ "target_file": GAME_LOOP, "start_line_one_indexed": 9 }),
    );
    assert!(failed);
}

/// Lines and the flag exactly as MCP clients have sent them: numbers as
/// floats or strings, the flag as a string.
#[test]
fn script_read_takes_a_range_in_every_shape_clients_send() {
    let dom = place();
    for arguments in [
        r#"{"target_file":"game.ServerScriptService.GameLoop","should_read_entire_file":false,"start_line_one_indexed":2,"end_line_one_indexed_inclusive":3}"#,
        r#"{"target_file":"game.ServerScriptService.GameLoop","should_read_entire_file":false,"start_line_one_indexed":2.0,"end_line_one_indexed_inclusive":3.0}"#,
        r#"{"target_file":"game.ServerScriptService.GameLoop","should_read_entire_file":"false","start_line_one_indexed":"2","end_line_one_indexed_inclusive":"3"}"#,
    ] {
        let arguments: serde_json::Value = serde_json::from_str(arguments).unwrap();
        let (failed, text) = run(&dom, "script_read", arguments.clone());
        assert!(!failed, "{arguments}: {text}");
        assert_eq!(
            text, "     2\u{2192}print(\"Round start\")\n     3\u{2192}rounds += 1",
            "{arguments}"
        );
    }
    let (failed, _) = run(
        &dom,
        "script_read",
        json!({
            "target_file": GAME_LOOP,
            "should_read_entire_file": false,
            "start_line_one_indexed": 1.5,
            "end_line_one_indexed_inclusive": "x",
        }),
    );
    assert!(failed, "a fraction or a word is no line number");
}

#[test]
fn script_read_takes_an_unwritten_script_as_empty_and_refuses_the_rest() {
    let dom = place();
    assert_eq!(
        run(
            &dom,
            "script_read",
            json!({ "target_file": "game.ServerScriptService.Empty" })
        ),
        (false, String::new())
    );
    let (failed, text) = run(
        &dom,
        "script_read",
        json!({ "target_file": "game.Workspace.Tower.Door" }),
    );
    assert!(failed);
    assert!(text.contains("not a script"), "{text}");
    assert_eq!(
        run(
            &dom,
            "script_read",
            json!({ "target_file": "game.ServerScriptService.Nope" })
        ),
        (
            true,
            "Script not found at path: game.ServerScriptService.Nope".to_owned()
        )
    );
}

#[test]
fn script_search_ranks_closer_names_first_across_keywords() {
    let dom = place();
    assert_eq!(
        run(&dom, "script_search", json!({ "keywords": "round" })),
        (
            false,
            "Name: RoundConfig | Type: ModuleScript | Path: ServerScriptService.RoundConfig"
                .to_owned()
        )
    );
    let (_, fuzzy) = run(&dom, "script_search", json!({ "keywords": "glp" }));
    assert!(fuzzy.starts_with("Name: GameLoop |"), "{fuzzy}");
    let (_, either) = run(&dom, "script_search", json!({ "keywords": "zzz, empty" }));
    assert!(either.starts_with("Name: Empty |"), "{either}");
    assert_eq!(
        run(&dom, "script_search", json!({ "keywords": "zzz" })),
        (false, "No matches found for the given query.".to_owned())
    );
}

#[test]
fn script_grep_matches_luau_patterns_line_by_line() {
    let dom = place();
    let grep = |query: &str| run(&dom, "script_grep", json!({ "query": query })).1;
    assert_eq!(
        grep("rounds"),
        "Path: ServerScriptService.GameLoop | Line: 1 | local rounds = 0\n\
         Path: ServerScriptService.GameLoop | Line: 3 | rounds += 1"
    );
    let lines = |query: &str| -> Vec<String> {
        grep(query)
            .lines()
            .map(|row| row.split(" | ").take(2).collect::<Vec<_>>().join(" "))
            .collect()
    };
    let game_loop = |line: u32| format!("Path: ServerScriptService.GameLoop Line: {line}");
    // As in Luau, a plain string is case-sensitive.
    assert_eq!(lines("Round"), [game_loop(2)]);
    assert_eq!(lines("^local"), [game_loop(1)]);
    assert_eq!(
        lines("%d+"),
        [
            game_loop(1),
            game_loop(3),
            "Path: ServerScriptService.RoundConfig Line: 1".to_owned()
        ]
    );
    assert_eq!(lines("%+= 1"), [game_loop(3)]);
    assert_eq!(grep("zzz"), "No matches found for the given query.");

    let (failed, text) = run(&dom, "script_grep", json!({ "query": "%" }));
    assert!(failed);
    assert!(text.contains("malformed pattern"), "{text}");
}

#[test]
fn repeated_wildcards_are_counted_and_escaped_or_set_dots_are_not() {
    use super::repeated_wildcards;
    assert_eq!(repeated_wildcards("print"), 0);
    assert_eq!(repeated_wildcards("a.c"), 0, "a single `.` does not repeat");
    assert_eq!(repeated_wildcards(".-.*.+"), 3);
    assert_eq!(repeated_wildcards("%.*%.-"), 0, "`%.` is the dot itself");
    assert_eq!(repeated_wildcards("[.]*[^.]-"), 0, "so is a `.` in a set");
    assert_eq!(
        repeated_wildcards("[]].*"),
        1,
        "a `]` first in a set is a member"
    );
    assert_eq!(repeated_wildcards("[%]].-x.-"), 2);
}

#[test]
fn script_grep_refuses_a_pattern_that_would_backtrack_for_minutes() {
    let dom = place();
    let (failed, text) = run(&dom, "script_grep", json!({ "query": ".-.-.-.-x" }));
    assert!(failed);
    assert!(text.contains("4 times"), "{text}");
    let (failed, _) = run(&dom, "script_grep", json!({ "query": "local.-=.-%d.-$" }));
    assert!(!failed);
}

#[test]
fn script_grep_matches_off_the_calling_thread_over_a_copy() {
    use crate::mcp::Session;
    use crate::properties::Properties;
    use rbx_reflection::ReflectionDatabase;

    let dom = place();
    let properties = Properties::new(ReflectionDatabase::embedded());
    let studio = super::super::tests::studio();
    let mut session = Session::new(&dom, &properties, &studio);
    super::grep(&json!({ "query": "rounds" }), &mut session).unwrap();
    let work = session.deferred.take().expect("matching is deferred");
    // The place is free to change before the work runs.
    drop(dom);
    let found = std::thread::spawn(work).join().unwrap().unwrap();
    assert_eq!(found.as_str().unwrap().lines().count(), 2, "{found}");
}
