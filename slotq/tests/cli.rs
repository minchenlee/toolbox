//! End-to-end tests of the slotq binary. Each test has its own SLOTQ_DIR; the memory, load and settle gates are
//! switched off unless a test is about them, so the tests do not depend on how busy the machine is.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static N: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let d =
        std::env::temp_dir().join(format!("slotq-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn slotq(d: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_slotq"));
    c.env("SLOTQ_DIR", d)
        .env_remove("CI")
        .env_remove("SLOTQ_HELD")
        .env_remove("SLOTQ_WHO")
        .env_remove("SLOTQ_POOL")
        .env_remove("SLOTQ_POOL_DEFAULT")
        .env_remove("HC_TERMINAL_ID")
        .env("SLOTQ_MIN_DISK_GB", "0")
        .env("SLOTQ_MIN_FREE_PCT", "0")
        .env("SLOTQ_LOAD_FRAC", "1000")
        .env("SLOTQ_SETTLE_SEC", "0");
    c
}

fn out(mut c: Command) -> Output {
    c.output().unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn status_json(d: &Path) -> serde_json::Value {
    let mut c = slotq(d);
    c.args(["status", "--json"]);
    serde_json::from_slice(&out(c).stdout).unwrap()
}

/// Waits until `f` holds, or fails the test after 10 s.
fn until(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn running(d: &Path, pool: &str) -> usize {
    let s = status_json(d);
    s["pools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == pool)
        .map(|p| p["running"].as_array().unwrap().len())
        .unwrap_or(0)
}

fn waiting(d: &Path, pool: &str) -> usize {
    let s = status_json(d);
    s["pools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == pool)
        .map(|p| p["waiting"].as_array().unwrap().len())
        .unwrap_or(0)
}

/// Starts a job that holds a slot of `pool` (with `slots` slots) for `secs`, and waits until it runs.
fn hold(d: &Path, pool: &str, slots: &str, secs: &str) -> Child {
    let mut c = slotq(d);
    c.env(format!("SLOTQ_POOL_{}", pool.to_uppercase()), slots)
        .args(["run", "--pool", pool, "--who", "holder", "--", "sleep", secs])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = c.spawn().unwrap();
    until("the holder runs", || running(d, pool) == 1);
    child
}

#[test]
fn passes_output_and_exit_status() {
    let d = dir();
    let mut c = slotq(&d);
    c.args(["run", "--", "sh", "-c", "echo hi; echo err >&2; exit 7"]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(7));
    assert_eq!(stdout(&o), "hi\n");
    assert!(stderr(&o).contains("err"));
}

#[test]
fn missing_command_is_127() {
    let d = dir();
    let mut c = slotq(&d);
    c.args(["run", "--", "no-such-command-slotq-test"]);
    assert_eq!(out(c).status.code(), Some(127));
}

#[test]
fn full_pool_makes_the_next_job_wait_and_time_out() {
    let d = dir();
    let mut h = hold(&d, "default", "1", "3");
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "1").args(["run", "--timeout", "1", "--", "true"]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(75), "{}", stderr(&o));
    assert!(stderr(&o).contains("every slot of the pool is taken"), "{}", stderr(&o));
    h.wait().unwrap();
}

#[test]
fn on_timeout_run_runs_without_a_slot() {
    let d = dir();
    let mut h = hold(&d, "default", "1", "3");
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "1").args(["run", "--timeout", "1", "--on-timeout", "run", "--", "sh", "-c", "exit 0"]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(0));
    assert!(stderr(&o).contains("without a slot"));
    h.wait().unwrap();
}

#[test]
fn a_killed_holder_frees_its_slot() {
    let d = dir();
    let mut h = hold(&d, "default", "1", "5");
    h.kill().unwrap(); // SIGKILL to slotq itself: no cleanup runs
    h.wait().unwrap();
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "1").args(["run", "--timeout", "3", "--", "true"]);
    assert_eq!(out(c).status.code(), Some(0));
}

#[test]
fn low_disk_stops_every_job_and_shows_in_status() {
    let d = dir();
    let mut c = slotq(&d);
    c.env("SLOTQ_MIN_DISK_GB", "100000000").args(["run", "--timeout", "1", "--", "true"]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(75));
    assert!(stderr(&o).contains("disk"), "{}", stderr(&o));

    let mut c = slotq(&d);
    c.env("SLOTQ_MIN_DISK_GB", "100000000").args(["status", "--json"]);
    let s: serde_json::Value = serde_json::from_slice(&out(c).stdout).unwrap();
    assert_eq!(s["paused"]["reason"], "disk");
}

#[test]
fn a_second_job_needs_free_memory_but_the_first_does_not() {
    let d = dir();
    // The first job of the pool starts even with an impossible memory floor.
    let mut h = {
        let mut c = slotq(&d);
        c.env("SLOTQ_POOL_DEFAULT", "2")
            .env("SLOTQ_MIN_FREE_PCT", "101")
            .args(["run", "--", "sleep", "3"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c.spawn().unwrap()
    };
    until("the first job runs", || running(&d, "default") == 1);
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "2").env("SLOTQ_MIN_FREE_PCT", "101").args(["run", "--timeout", "1", "--", "true"]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(75));
    assert!(stderr(&o).contains("memory"), "{}", stderr(&o));
    h.wait().unwrap();
}

#[test]
fn a_second_job_waits_for_the_first_to_settle() {
    let d = dir();
    let mut h = {
        let mut c = slotq(&d);
        c.env("SLOTQ_POOL_DEFAULT", "2")
            .env("SLOTQ_SETTLE_SEC", "60")
            .args(["run", "--", "sleep", "3"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c.spawn().unwrap()
    };
    until("the first job runs", || running(&d, "default") == 1);
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "2").env("SLOTQ_SETTLE_SEC", "60").args(["run", "--timeout", "1", "--", "true"]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(75));
    assert!(stderr(&o).contains("SLOTQ_SETTLE_SEC"), "{}", stderr(&o));
    h.wait().unwrap();
}

#[test]
fn pause_stops_new_jobs_until_resume() {
    let d = dir();
    let mut c = slotq(&d);
    c.arg("pause");
    assert_eq!(out(c).status.code(), Some(0));
    let mut c = slotq(&d);
    c.args(["run", "--timeout", "1", "--", "true"]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(75));
    assert!(stderr(&o).contains("paused"));
    assert_eq!(status_json(&d)["paused"]["reason"], "manual");
    let mut c = slotq(&d);
    c.arg("resume");
    assert_eq!(out(c).status.code(), Some(0));
    let mut c = slotq(&d);
    c.args(["run", "--timeout", "2", "--", "true"]);
    assert_eq!(out(c).status.code(), Some(0));
}

#[test]
fn the_line_is_first_come_first_served() {
    let d = dir();
    let log = d.join("order.txt");
    let mut h = hold(&d, "default", "1", "2");
    let mut waiters = Vec::new();
    for (i, name) in ["B", "C", "D"].iter().enumerate() {
        let mut c = slotq(&d);
        c.env("SLOTQ_POOL_DEFAULT", "1")
            .args(["run", "--", "sh", "-c", &format!("echo {name} >> '{}'", log.display())])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        waiters.push(c.spawn().unwrap());
        until("the waiter joins the line", || waiting(&d, "default") == i + 1);
    }
    h.wait().unwrap();
    for mut w in waiters {
        assert!(w.wait().unwrap().success());
    }
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "B\nC\nD\n");
}

#[test]
fn a_nested_call_in_the_same_pool_does_not_deadlock() {
    let d = dir();
    let mut c = slotq(&d);
    let exe = env!("CARGO_BIN_EXE_slotq");
    c.env("SLOTQ_POOL_DEFAULT", "1").args([
        "run",
        "--timeout",
        "5",
        "--",
        exe,
        "run",
        "--timeout",
        "2",
        "--",
        "echo",
        "inner",
    ]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(stdout(&o), "inner\n");
}

#[test]
fn ci_skips_the_queue() {
    let d = dir();
    let mut c = slotq(&d);
    c.env("CI", "true").env("SLOTQ_MIN_DISK_GB", "100000000").args(["run", "--timeout", "1", "--", "true"]);
    assert_eq!(out(c).status.code(), Some(0));
}

#[test]
fn status_json_lists_running_and_waiting_jobs() {
    let d = dir();
    let mut h = hold(&d, "build", "1", "3");
    let mut w = {
        let mut c = slotq(&d);
        c.env("SLOTQ_POOL_BUILD", "1")
            .args(["run", "--pool", "build", "--who", "tester", "--", "true"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c.spawn().unwrap()
    };
    until("the waiter joins the line", || waiting(&d, "build") == 1);
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_BUILD", "1").args(["status", "--json"]);
    let s: serde_json::Value = serde_json::from_slice(&out(c).stdout).unwrap();
    assert_eq!(s["schema"], "slotq.status/v1");
    assert!(s["paused"].is_null());
    let pool = s["pools"].as_array().unwrap().iter().find(|p| p["name"] == "build").unwrap();
    assert_eq!(pool["slots"], 1);
    assert_eq!(pool["running"][0]["who"], "holder");
    assert_eq!(pool["running"][0]["cmd"], "sleep 3");
    assert_eq!(pool["waiting"][0]["who"], "tester");
    assert_eq!(pool["waiting"][0]["pos"], 1);
    assert_eq!(pool["waiting"][0]["blocked_by"], "slots");
    h.wait().unwrap();
    assert!(w.wait().unwrap().success());
}

fn submit(d: &Path, extra_env: &[(&str, &str)], cmd: &[&str]) -> String {
    let mut c = slotq(d);
    for (k, v) in extra_env {
        c.env(k, v);
    }
    c.arg("submit").arg("--").args(cmd);
    let o = out(c);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    stdout(&o).trim().to_string()
}

fn wait(d: &Path, id: &str, timeout: &str) -> Output {
    let mut c = slotq(d);
    c.args(["wait", id, "--timeout", timeout]);
    out(c)
}

#[test]
fn submit_then_wait_reports_the_exit_status_and_output() {
    let d = dir();
    let id = submit(&d, &[], &["sh", "-c", "echo out; exit 4"]);
    assert!(id.starts_with("j-"), "{id}");
    let o = wait(&d, &id, "10");
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let s = stdout(&o);
    assert!(s.contains("out"), "{s}");
    assert!(s.contains("finished: exit 4"), "{s}");
}

#[test]
fn wait_returns_3_while_running_and_cancel_stops_it() {
    let d = dir();
    let id = submit(&d, &[], &["sleep", "30"]);
    until("the submitted job runs", || running(&d, "default") == 1);
    let o = wait(&d, &id, "1");
    assert_eq!(o.status.code(), Some(3), "{}", stderr(&o));
    assert!(stderr(&o).contains("is running"));
    let mut c = slotq(&d);
    c.args(["cancel", &id]);
    assert_eq!(out(c).status.code(), Some(0));
    let o = wait(&d, &id, "10");
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).contains("finished: exit 143"), "{}", stdout(&o));
}

#[test]
fn cancel_takes_a_waiting_job_out_of_the_line() {
    let d = dir();
    let mut h = hold(&d, "default", "1", "4");
    let id = submit(&d, &[("SLOTQ_POOL_DEFAULT", "1")], &["true"]);
    until("the submitted job waits", || waiting(&d, "default") == 1);
    let mut c = slotq(&d);
    c.args(["cancel", &id]);
    assert_eq!(out(c).status.code(), Some(0));
    let o = wait(&d, &id, "5");
    assert!(stdout(&o).contains("finished: exit 143"), "{}", stdout(&o));
    assert_eq!(waiting(&d, "default"), 0);
    h.wait().unwrap();
}

#[test]
fn bad_usage_is_2() {
    let d = dir();
    for args in [vec!["run"], vec!["run", "--pool", "Bad Name", "--", "true"], vec!["frobnicate"]] {
        let mut c = slotq(&d);
        c.args(&args);
        assert_eq!(out(c).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn a_job_submitted_from_inside_a_job_of_the_same_pool_does_not_deadlock() {
    let d = dir();
    let exe = env!("CARGO_BIN_EXE_slotq");
    let script = format!("id=$('{exe}' submit -- echo inner) && '{exe}' wait \"$id\" --timeout 5");
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "1").args(["run", "--timeout", "5", "--", "sh", "-c", &script]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(0), "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("finished: exit 0"), "{}", stdout(&o));
}

#[test]
fn cancel_stops_the_children_of_a_submitted_shell() {
    let d = dir();
    let (up, mark) = (d.join("up"), d.join("survivor"));
    let script = format!("(touch '{}'; sleep 2; touch '{}') & wait", up.display(), mark.display());
    let id = submit(&d, &[], &["sh", "-c", &script]);
    until("the child of the shell runs", || up.exists());
    let mut c = slotq(&d);
    c.args(["cancel", &id]);
    assert_eq!(out(c).status.code(), Some(0));
    let o = wait(&d, &id, "5");
    assert!(stdout(&o).contains("finished: exit 143"), "{}", stdout(&o));
    std::thread::sleep(Duration::from_secs(3));
    assert!(!mark.exists(), "a child of the cancelled shell kept running");
}

fn history(d: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(d.join("history.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn history_has_a_line_for_every_outcome() {
    let d = dir();
    let mut c = slotq(&d);
    c.args(["run", "--", "true"]);
    out(c);
    let mut h = hold(&d, "default", "1", "3");
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "1").args(["run", "--timeout", "1", "--", "true"]);
    out(c);
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "1").args(["run", "--timeout", "1", "--on-timeout", "run", "--", "true"]);
    out(c);
    let id = submit(&d, &[("SLOTQ_POOL_DEFAULT", "1")], &["true"]);
    until("the submitted job waits", || waiting(&d, "default") == 1);
    let mut c = slotq(&d);
    c.args(["cancel", &id]);
    out(c);
    wait(&d, &id, "5");
    h.wait().unwrap();
    let outcomes: Vec<String> = history(&d).iter().map(|l| l["outcome"].as_str().unwrap().to_string()).collect();
    for want in ["ran", "timeout", "timeout_ran", "cancelled"] {
        assert!(outcomes.iter().any(|o| o == want), "no '{want}' in {outcomes:?}");
    }
}

#[test]
fn pool_names_with_a_hyphen_are_refused() {
    let d = dir();
    let mut c = slotq(&d);
    c.args(["run", "--pool", "foo-bar", "--", "true"]);
    assert_eq!(out(c).status.code(), Some(2));
}

#[test]
fn a_nested_submitted_job_can_be_cancelled_and_is_in_history() {
    let d = dir();
    let exe = env!("CARGO_BIN_EXE_slotq");
    let idfile = d.join("id");
    let script = format!(
        "id=$('{exe}' submit -- sleep 30) && echo \"$id\" > '{}' && '{exe}' wait \"$id\" --timeout 10",
        idfile.display()
    );
    let outer = {
        let mut c = slotq(&d);
        c.env("SLOTQ_POOL_DEFAULT", "1")
            .args(["run", "--", "sh", "-c", &script])
            .stderr(Stdio::piped())
            .stdout(Stdio::piped());
        c.spawn().unwrap()
    };
    until("the nested job is submitted", || std::fs::read_to_string(&idfile).is_ok_and(|s| s.ends_with('\n')));
    let id = std::fs::read_to_string(&idfile).unwrap().trim().to_string();
    let mut c = slotq(&d);
    c.args(["cancel", &id]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let o = outer.wait_with_output().unwrap();
    assert!(stdout(&o).contains("finished: exit 143"), "{}{}", stdout(&o), stderr(&o));
    assert!(history(&d).iter().any(|l| l["id"] == id.as_str() && l["outcome"] == "direct"));
}

#[test]
fn cancel_right_after_submit_still_leaves_an_exit_status() {
    let d = dir();
    for _ in 0..5 {
        let id = submit(&d, &[], &["sleep", "30"]);
        let mut c = slotq(&d);
        c.args(["cancel", &id]);
        let o = out(c);
        assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
        let o = wait(&d, &id, "5");
        assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
        assert!(stdout(&o).contains("finished: exit 143"), "{}", stdout(&o));
    }
}

#[test]
fn a_ci_job_is_in_history_even_in_a_new_state_directory() {
    let d = dir().join("not-yet");
    let mut c = slotq(&d);
    c.env("CI", "true").args(["run", "--", "true"]);
    assert_eq!(out(c).status.code(), Some(0));
    assert_eq!(history(&d).len(), 1);
    assert_eq!(history(&d)[0]["outcome"], "direct");
}

fn write_config(d: &Path, text: &str) {
    std::fs::write(d.join("slotq-config"), text).unwrap();
}

#[test]
fn the_config_file_wins_over_the_environment() {
    let d = dir();
    write_config(&d, "# one at a time\nexport SLOTQ_POOL_DEFAULT=1\n");
    let mut holder = hold(&d, "default", "5", "5");
    // The caller's environment asks for 5 slots; the file says 1, so this one waits and gives up.
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_DEFAULT", "5").args(["run", "--timeout", "1", "--", "true"]);
    assert_eq!(out(c).status.code(), Some(75));
    assert_eq!(status_json(&d)["pools"][0]["slots"], 1);
    let _ = holder.kill();
    let _ = holder.wait();
}

#[test]
fn config_problems_are_reported_and_jobs_still_run() {
    let d = dir();
    write_config(&d, "SLOTQ_WHO=me\nSLOTQ_LOAD_FRAC=abc\nnonsense\n");
    let mut c = slotq(&d);
    c.args(["run", "--", "true"]);
    let o = out(c);
    assert_eq!(o.status.code(), Some(0));
    let e = stderr(&o);
    assert!(e.contains("slotq-config:1: SLOTQ_WHO is not a machine-wide limit"), "{e}");
    assert!(e.contains("slotq-config:2: SLOTQ_LOAD_FRAC=abc"), "{e}");
    assert!(e.contains("slotq-config:3: expected KEY=VALUE"), "{e}");
    assert_eq!(status_json(&d)["config"]["problems"].as_array().unwrap().len(), 3);
    let mut c = slotq(&d);
    c.arg("config");
    assert_eq!(out(c).status.code(), Some(1));
}

#[test]
fn config_shows_each_value_and_where_it_came_from() {
    let d = dir();
    write_config(&d, "SLOTQ_SETTLE_SEC=7 SLOTQ_POOL_BUILD=2\n");
    let mut c = slotq(&d);
    c.env_remove("SLOTQ_POOL_BUILD").arg("config");
    let o = out(c);
    assert_eq!(o.status.code(), Some(0), "{}", stdout(&o));
    let rows: Vec<Vec<String>> = stdout(&o).lines().map(|l| l.split_whitespace().map(String::from).collect()).collect();
    let row = |k: &str| rows.iter().find(|r| r.first().map(String::as_str) == Some(k)).cloned().unwrap();
    assert_eq!(row("SLOTQ_SETTLE_SEC")[1..], ["7", "file"]);
    assert_eq!(row("SLOTQ_POOL_BUILD")[1..], ["2", "file"]);
    assert_eq!(row("SLOTQ_LOAD_FRAC")[1..], ["1000", "env"]);
    assert_eq!(row("SLOTQ_POOL_DEFAULT")[1..], ["3", "default"]);
}

#[test]
fn a_quoted_disk_path_may_hold_spaces() {
    let d = dir();
    let spaced = d.join("a b");
    std::fs::create_dir_all(&spaced).unwrap();
    write_config(&d, &format!("SLOTQ_DISK_PATH=\"{}\"\n", spaced.display()));
    let s = status_json(&d);
    assert_eq!(s["machine"]["disk_path"], spaced.display().to_string());
    assert_eq!(s["config"]["problems"].as_array().unwrap().len(), 0);
}

#[test]
fn bad_config_values_are_reported_not_misread() {
    let d = dir();
    write_config(
        &d,
        "SLOTQ_POOL_build=2\nSLOTQ_SETTLE_SEC=18446744073709552\nSLOTQ_MIN_FREE_PCT=4294967296\nSLOTQ_LOAD_FRAC='0.5\n",
    );
    let s = status_json(&d);
    let problems: Vec<String> =
        s["config"]["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert!(problems[0].contains("write SLOTQ_POOL_build in capitals: SLOTQ_POOL_BUILD"), "{problems:?}");
    assert!(problems[1].contains("SLOTQ_SETTLE_SEC=18446744073709552 is not a valid value"), "{problems:?}");
    assert!(problems[2].contains("SLOTQ_MIN_FREE_PCT=4294967296 is not a valid value"), "{problems:?}");
    assert!(problems[3].contains("a quote is not closed"), "{problems:?}");
}

#[test]
fn a_quoted_path_works_beside_other_settings_on_one_line() {
    let d = dir();
    let spaced = d.join("Build Outputs");
    std::fs::create_dir_all(&spaced).unwrap();
    write_config(&d, &format!("export SLOTQ_DISK_PATH='{}' SLOTQ_POOL_DEFAULT=1\n", spaced.display()));
    let s = status_json(&d);
    assert_eq!(s["config"]["problems"].as_array().unwrap().len(), 0, "{s}");
    assert_eq!(s["machine"]["disk_path"], spaced.display().to_string());
    assert_eq!(s["pools"][0]["slots"], 1);
}

#[test]
fn status_shows_what_a_running_job_uses_and_its_terminal() {
    let d = dir();
    let mut c = slotq(&d);
    c.env("HC_TERMINAL_ID", "t7")
        .args(["run", "--pool", "build", "--who", "worker", "--", "sh", "-c", "sleep 3; true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut job = c.spawn().unwrap();
    until("the job runs", || running(&d, "build") == 1);
    let s = status_json(&d);
    let m = &s["machine"];
    assert!(m["mem_total_gib"].as_f64().unwrap() > 0.0, "{m}");
    assert!(m["mem_used_gib"].as_f64().unwrap() <= m["mem_total_gib"].as_f64().unwrap(), "{m}");
    assert!(m["cpu_ticks"]["total"].as_u64().unwrap() >= m["cpu_ticks"]["busy"].as_u64().unwrap(), "{m}");
    assert!(m.get("cpu_pct").is_none(), "one reading has no CPU share: {m}");
    let pool = s["pools"].as_array().unwrap().iter().find(|p| p["name"] == "build").unwrap();
    let r = &pool["running"][0];
    assert_eq!(r["terminal"], "t7");
    // slotq itself, sh and sleep
    assert!(r["usage"]["procs"].as_u64().unwrap() >= 2, "{r}");
    assert!(r["usage"]["mem_mib"].as_f64().unwrap() > 0.0, "{r}");
    assert!(r["usage"]["cpu_sec"].as_f64().is_some(), "{r}");
    assert!(job.wait().unwrap().success());
    let h = std::fs::read_to_string(d.join("history.jsonl")).unwrap();
    let last: serde_json::Value = serde_json::from_str(h.lines().last().unwrap()).unwrap();
    assert_eq!(last["terminal"], "t7");
}

#[test]
fn a_job_outside_herdr_has_no_terminal() {
    let d = dir();
    let mut h = hold(&d, "build", "1", "2");
    let s = status_json(&d);
    let pool = s["pools"].as_array().unwrap().iter().find(|p| p["name"] == "build").unwrap();
    assert!(pool["running"][0]["terminal"].is_null());
    h.wait().unwrap();
}

#[test]
fn watch_json_adds_cpu_shares_from_the_second_reading() {
    use std::io::BufRead;
    let d = dir();
    let mut h = hold(&d, "build", "1", "4");
    let mut c = slotq(&d);
    c.env("SLOTQ_POOL_BUILD", "1").args(["status", "--watch", "--json"]).stdout(Stdio::piped());
    let mut w = c.spawn().unwrap();
    let mut lines = std::io::BufReader::new(w.stdout.take().unwrap()).lines();
    let first: serde_json::Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    let second: serde_json::Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    let _ = w.kill();
    let _ = w.wait();
    assert!(first["machine"].get("cpu_pct").is_none());
    let pct = second["machine"]["cpu_pct"].as_f64().unwrap();
    assert!((0.0..=100.0).contains(&pct), "{pct}");
    let pool = second["pools"].as_array().unwrap().iter().find(|p| p["name"] == "build").unwrap();
    assert!(pool["running"][0]["usage"]["cpu_pct"].as_f64().unwrap() >= 0.0, "{pool}");
    h.wait().unwrap();
}

#[test]
fn a_jobs_cpu_time_does_not_drop_when_a_child_exits() {
    let d = dir();
    let mut c = slotq(&d);
    // A busy child for about a second, then the shell idles.
    c.args([
        "run",
        "--pool",
        "build",
        "--who",
        "worker",
        "--",
        "sh",
        "-c",
        "i=0; while [ $i -lt 200000 ]; do i=$((i+1)); done & wait; sleep 3",
    ])
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    let mut job = c.spawn().unwrap();
    let cpu = |d: &Path| -> Option<f64> {
        let s = status_json(d);
        let pool = s["pools"].as_array()?.iter().find(|p| p["name"] == "build")?.clone();
        pool["running"].get(0)?["usage"]["cpu_sec"].as_f64()
    };
    until("the job runs", || cpu(&d).is_some());
    let mut last = 0.0;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(3500) {
        if let Some(now) = cpu(&d) {
            assert!(now + 0.02 >= last, "cpu_sec went back from {last} to {now}");
            last = now;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(last > 0.1, "the busy child was counted: {last}");
    assert!(job.wait().unwrap().success());
}
