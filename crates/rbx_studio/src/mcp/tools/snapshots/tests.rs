use rbx_reflection::ReflectionDatabase;
use serde_json::{json, Value};

use super::super::call;
use super::super::tests::{place, studio};
use crate::mcp::{Job, Session, SnapshotJob};
use crate::properties::Properties;

fn job(tool: &str, arguments: Value) -> Result<Job, String> {
    let dom = place();
    let properties = Properties::new(ReflectionDatabase::embedded());
    let studio = studio();
    let mut session = Session::new(&dom, &properties, &studio);
    let result = call(
        &json!({ "name": tool, "arguments": arguments }),
        &mut session,
    )
    .unwrap();
    session.job.ok_or_else(|| {
        assert_eq!(result["isError"], true);
        result["content"][0]["text"].as_str().unwrap().to_owned()
    })
}

#[test]
fn each_tool_leaves_its_job_for_the_shell() {
    let snapshot = |job| Ok(Job::Snapshot(job));
    assert_eq!(
        job("snapshot", json!({ "name": " before boss " })),
        snapshot(SnapshotJob::Take {
            name: Some("before boss".to_owned())
        })
    );
    assert_eq!(
        job("snapshot", json!({ "name": "" })),
        snapshot(SnapshotJob::Take { name: None })
    );
    assert_eq!(
        job("restore", json!({ "snapshot": "snap-1" })),
        snapshot(SnapshotJob::Restore("snap-1".to_owned()))
    );
    assert_eq!(
        job("delete_snapshot", json!({ "snapshot": "before boss" })),
        snapshot(SnapshotJob::Delete("before boss".to_owned()))
    );
    assert_eq!(
        job("list_snapshots", json!({})),
        snapshot(SnapshotJob::List)
    );
}

#[test]
fn restore_and_delete_need_a_snapshot() {
    for tool in ["restore", "delete_snapshot"] {
        assert_eq!(
            job(tool, json!({})),
            Err("missing the `snapshot` argument".to_owned())
        );
    }
}

#[test]
fn the_tools_are_listed() {
    let names = super::super::extra_names();
    for tool in ["snapshot", "restore", "list_snapshots", "delete_snapshot"] {
        assert!(names.iter().any(|name| name == tool), "{tool}");
    }
}
