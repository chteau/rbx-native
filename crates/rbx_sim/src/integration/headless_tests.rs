//! What headless test runs add to integration specs: players joined
//! first, a per-test limit, repeats over seeds, worker threads, the
//! simulated clock's speed and DataStore fault injection.

use std::time::Instant;

use rbx_lua::test_runner::Status;

use super::tests::{add, place, result, run_with, service};
use super::*;

fn statuses(report: &Report) -> Vec<(Option<u64>, Vec<Status>, String)> {
    report
        .files
        .iter()
        .map(|f| {
            let statuses = f.results.iter().map(|r| r.status).collect();
            (f.seed, statuses, f.output.text())
        })
        .collect()
}

#[test]
fn players_join_before_the_spec_runs() {
    let dom = place(
        r#"
local count = #game:GetService("Players"):GetPlayers()
return function()
    it("has them", function()
        expect(count).to.equal(2)
        expect(game:GetService("Players"):GetPlayers()[1].Character).to.be.ok()
    end)
end
"#,
    );
    let config = Config {
        players: 2,
        ..Config::default()
    };
    let report = run_with(&dom, &config);
    assert_eq!(
        result(&report, "has them").status,
        Status::Passed,
        "{report:#?}"
    );
}

#[test]
fn the_time_limit_is_per_test() {
    let dom = place(
        r#"
return function()
    it("first", function() task.wait(15) end)
    it("second", function() task.wait(15) end)
    it("too long", function() task.wait(25) end)
end
"#,
    );
    let config = Config {
        timeout: 20.0,
        ..Config::default()
    };
    let report = run_with(&dom, &config);
    assert_eq!(result(&report, "first").status, Status::Passed);
    assert_eq!(result(&report, "second").status, Status::Passed);
    let long = result(&report, "too long");
    assert_eq!(long.status, Status::Failed);
    assert_eq!(
        long.message.as_deref(),
        Some("still waiting after 20 s of simulated time")
    );
}

const COIN_FLIP: &str = r#"
return function()
    it("flips heads", function()
        expect(math.random(1, 2)).to.equal(1)
    end)
end
"#;

#[test]
fn repeats_run_on_consecutive_seeds_and_fail_the_same_way_each_time() {
    let dom = place(COIN_FLIP);
    let config = Config {
        seed: 10,
        repeat: 6,
        ..Config::default()
    };
    let report = run_with(&dom, &config);
    let seeds: Vec<_> = report.files.iter().map(|f| f.seed).collect();
    assert_eq!(seeds, (10..16).map(Some).collect::<Vec<_>>());
    let failed: Vec<_> = report
        .files
        .iter()
        .filter(|f| f.results[0].status == Status::Failed)
        .map(|f| f.seed.unwrap())
        .collect();
    assert!(!failed.is_empty() && failed.len() < 6, "{failed:?}");
    for f in &report.files {
        let alone = run_with(
            &dom,
            &Config {
                seed: f.seed.unwrap(),
                ..Config::default()
            },
        );
        assert_eq!(alone.files[0].results[0].status, f.results[0].status);
    }
}

#[test]
fn worker_threads_give_the_same_report_as_one() {
    let dom = place(COIN_FLIP);
    let config = |jobs| Config {
        repeat: 4,
        jobs,
        ..Config::default()
    };
    assert_eq!(
        statuses(&run_with(&dom, &config(1))),
        statuses(&run_with(&dom, &config(3)))
    );
}

#[test]
fn a_minute_of_waiting_takes_a_fraction_of_that() {
    let dom = place(
        r#"
return function()
    it("waits", function()
        local started = time()
        task.wait(60)
        print(time() - started >= 60)
    end)
end
"#,
    );
    let started = Instant::now();
    let report = run_with(&dom, &Config::default());
    let wall = started.elapsed().as_secs_f64();
    assert_eq!(report.files[0].output.text().trim(), "true");
    // 3600 frames of an empty server: tens of milliseconds in release,
    // a second or two in a debug build.
    assert!(wall < 20.0, "{wall} s");
}

#[test]
fn queued_datastore_faults_fail_the_next_calls_with_roblox_errors() {
    let dom = place(
        r#"
local store = game:GetService("DataStoreService"):GetDataStore("Faults")
local function try(f, ...)
    local ok, err = pcall(f, store, ...)
    return if ok then "ok" else err
end
return function()
    it("fails, drops and then lets calls through", function()
        rbxnative.datastore.failNext("SetAsync", 2)
        print(try(store.SetAsync, "k", 1))
        print(try(store.SetAsync, "k", 1))
        print(try(store.SetAsync, "k", 1))
        rbxnative.datastore.failNext("GetAsync", 1, "throttle")
        print(try(store.GetAsync, "k"))
        print(try(store.GetAsync, "k"))
        rbxnative.datastore.failNext("UpdateAsync")
        rbxnative.datastore.reset()
        print(try(store.UpdateAsync, "k", function(v) return v + 1 end))
    end)
end
"#,
    );
    let report = run_with(&dom, &Config::default());
    let lines: Vec<String> = report.files[0].output.lines().to_vec();
    let rejected = "502: API Services rejected request with error. Error code: 0 Reason: An internal server error occurred.";
    assert_eq!(
        lines,
        [
            rejected,
            rejected,
            "ok",
            "301: GetAsync request dropped. Request was throttled, but throttled request queue was full.",
            "ok",
            "ok",
        ],
        "{report:#?}"
    );
}

#[test]
fn a_throttled_call_waits_in_the_queue_then_goes_through() {
    let dom = place(
        r#"
local store = game:GetService("DataStoreService"):GetDataStore("Faults")
return function()
    it("waits", function()
        store:SetAsync("k", 7)
        rbxnative.datastore.throttleNext("GetAsync")
        local started = time()
        local value = store:GetAsync("k")
        print(value, time() - started >= 1)
        rbxnative.datastore.throttleNext("GetAsync", 1, 30)
        started = time()
        store:GetAsync("k")
        print(time() - started >= 30)
    end)
end
"#,
    );
    let report = run_with(&dom, &Config::default());
    let text = report.files[0].output.text();
    assert!(text.contains("7 true"), "{text}");
    assert!(
        text.contains("DataStore request was added to queue."),
        "{text}"
    );
    assert!(text.trim_end().ends_with("true"), "{text}");
}

#[test]
fn fault_calls_check_their_arguments() {
    let dom = place(
        r#"
return function()
    it("unknown method", function()
        rbxnative.datastore.failNext("SaveAsync")
    end)
    it("unknown kind", function()
        rbxnative.datastore.failNext("SetAsync", 1, "boom")
    end)
end
"#,
    );
    let report = run_with(&dom, &Config::default());
    let message = |name| result(&report, name).message.clone().unwrap_or_default();
    assert!(
        message("unknown method")
            .contains("rbxnative.datastore.failNext: no DataStore method named 'SaveAsync'"),
        "{report:#?}"
    );
    assert!(
        message("unknown kind").contains("unknown kind 'boom' (error or throttle)"),
        "{report:#?}"
    );
}

#[test]
fn local_run_has_no_rbxnative_and_its_datastores_never_fail_on_purpose() {
    let mut dom = place("return function() end");
    let scripts = service(&dom, "ServerScriptService");
    add(
        &mut dom,
        scripts,
        "Script",
        "Check",
        r#"
print(rbxnative == nil)
local store = game:GetService("DataStoreService"):GetDataStore("Plain")
store:SetAsync("k", 1)
print(store:GetAsync("k"))
"#,
    );
    let mut session = Session::new(dom).unwrap();
    session.set_services(rbx_lua::server::Services::default());
    session.start();
    for _ in 0..10 {
        session.step();
    }
    let printed: String = session
        .take_output()
        .into_iter()
        .map(|(_, output)| output.text())
        .collect();
    assert!(printed.contains("true\n1"), "{printed}");
}
