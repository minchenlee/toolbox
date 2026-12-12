//! `run`, `submit`, `wait` and `cancel`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::{valid_pool, Config};
use crate::queue::{self, Job, Outcome};
use crate::signals;
use crate::util::{duration, join_cmd, new_id, now_ms};

/// Exit status of `run` when it gave up waiting (`EX_TEMPFAIL`).
pub const EXIT_TIMEOUT: i32 = 75;
/// Exit status of `wait` when the job has not finished.
pub const EXIT_NOT_DONE: i32 = 3;

struct Opts {
    pool: String,
    who: Option<String>,
    timeout: Option<u64>,
    on_timeout_run: bool,
    max: Option<u64>,
    cmd: Vec<String>,
}

fn parse(args: &[String], submit: bool) -> Result<Opts, String> {
    let mut o = Opts {
        pool: std::env::var("SLOTQ_POOL").unwrap_or_else(|_| "default".into()),
        who: None,
        timeout: None,
        on_timeout_run: std::env::var("SLOTQ_ON_TIMEOUT").is_ok_and(|v| v == "run"),
        max: None,
        cmd: Vec::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            o.cmd = args[i + 1..].to_vec();
            break;
        }
        if !a.starts_with("--") {
            o.cmd = args[i..].to_vec();
            break;
        }
        let value = |i: usize| args.get(i + 1).cloned().ok_or_else(|| format!("{a} needs a value"));
        match a {
            "--pool" => o.pool = value(i)?,
            "--who" => o.who = Some(value(i)?),
            "--max" => o.max = Some(value(i)?.parse().map_err(|_| "--max takes whole minutes".to_string())?),
            "--timeout" if !submit => {
                o.timeout = Some(value(i)?.parse().map_err(|_| "--timeout takes whole seconds".to_string())?)
            }
            "--on-timeout" if !submit => match value(i)?.as_str() {
                "fail" => o.on_timeout_run = false,
                "run" => o.on_timeout_run = true,
                _ => return Err("--on-timeout takes fail or run".into()),
            },
            _ => return Err(format!("unknown option {a}")),
        }
        i += 2;
    }
    if !valid_pool(&o.pool) {
        return Err(format!("pool names use a-z, 0-9 and _: '{}'", o.pool));
    }
    if o.cmd.is_empty() {
        return Err("no command given (put it after --)".into());
    }
    Ok(o)
}

fn cwd() -> String {
    std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default()
}

/// Who runs the job: `--who`, else `SLOTQ_WHO`, else the folder's name.
fn who(opt: &Option<String>) -> String {
    opt.clone().or_else(|| std::env::var("SLOTQ_WHO").ok().filter(|s| !s.is_empty())).unwrap_or_else(|| {
        std::env::current_dir()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "?".into())
    })
}

fn new_job(o: &Opts) -> Job {
    Job {
        id: new_id(),
        pool: o.pool.clone(),
        who: who(&o.who),
        cmd: join_cmd(&o.cmd),
        cwd: cwd(),
        pid: std::process::id(),
        queued: now_ms(),
        started: None,
        max_min: o.max,
        terminal: std::env::var("HC_TERMINAL_ID").ok().filter(|t| !t.is_empty()),
    }
}

fn held_pools() -> Vec<String> {
    std::env::var("SLOTQ_HELD").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(String::from).collect()
}

/// A CI machine is its own, so the queue is skipped there.
fn on_ci() -> bool {
    std::env::var("CI").is_ok_and(|v| !v.is_empty() && v != "false") && std::env::var_os("SLOTQ_NO_SKIP_CI").is_none()
}

/// Runs the command with signals passed on; returns its exit status (128 + n for a signal).
fn exec(cmd: &[String], pool: &str, id: &str) -> i32 {
    let mut held = held_pools();
    if !held.iter().any(|p| p == pool) {
        held.push(pool.to_string());
    }
    let mut c = Command::new(&cmd[0]);
    c.args(&cmd[1..]).env("SLOTQ_HELD", held.join(",")).env("SLOTQ_JOB", id);
    match c.spawn() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            eprintln!("slotq: {}: command not found", cmd[0]);
            127
        }
        Err(e) => {
            eprintln!("slotq: {}: {e}", cmd[0]);
            126
        }
        Ok(mut child) => {
            signals::set_child(child.id());
            match child.wait() {
                Ok(st) => st.code().unwrap_or_else(|| 128 + st.signal().unwrap_or(0)),
                Err(e) => {
                    eprintln!("slotq: waiting for {}: {e}", cmd[0]);
                    1
                }
            }
        }
    }
}

/// One line per job in `history.jsonl`, to tune slots and limits from. `outcome`: `ran`, `timeout` (did not run),
/// `timeout_ran` (ran without a slot), `cancelled` (stopped while waiting) or `direct` (nested or CI: no queue).
fn record(cfg: &Config, job: &Job, exit: Option<i32>, outcome: &str) {
    let ended = now_ms();
    let line = serde_json::json!({
        "id": job.id, "pool": job.pool, "who": job.who, "cmd": job.cmd, "cwd": job.cwd,
        "queued_ms": job.queued, "started_ms": job.started, "ended_ms": ended,
        "waited_ms": job.started.unwrap_or(ended).saturating_sub(job.queued),
        "ran_ms": job.started.map(|s| ended.saturating_sub(s)),
        "exit": exit, "outcome": outcome, "terminal": job.terminal,
    });
    let _ = fs::create_dir_all(&cfg.root);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(cfg.root.join("history.jsonl")) {
        let _ = writeln!(f, "{line}");
    }
}

/// Runs at once, outside the queue (nested in a job of the same pool, or on CI), and still leaves a history line.
fn exec_direct(cfg: &Config, job: &mut Job, cmd: &[String]) -> i32 {
    job.started = Some(now_ms());
    let code = exec(cmd, &job.pool, &job.id);
    record(cfg, job, Some(code), "direct");
    code
}

fn usage_error(msg: &str) -> i32 {
    eprintln!("slotq: {msg}\nusage: slotq run [--pool P] [--who NAME] [--timeout SEC] [--on-timeout fail|run] [--max MIN] -- <command...>");
    2
}

/// Waits for a slot and runs the job; shared by `run` and the worker behind `submit`.
fn queue_and_exec(cfg: &Config, job: &mut Job, cmd: &[String], timeout: Option<u64>, on_timeout_run: bool) -> i32 {
    match queue::acquire(cfg, job, timeout.map(Duration::from_secs)) {
        Err(e) => {
            eprintln!("slotq: cannot queue in {}: {e}", cfg.root.display());
            1
        }
        Ok(Outcome::Got(held)) => {
            let code = exec(cmd, &job.pool, &job.id);
            drop(held);
            record(cfg, job, Some(code), "ran");
            code
        }
        Ok(Outcome::TimedOut) => {
            let waited = timeout.unwrap_or(0);
            if on_timeout_run {
                eprintln!("slotq: gave up waiting after {waited}s; running without a slot");
                job.started = Some(now_ms());
                let code = exec(cmd, &job.pool, &job.id);
                record(cfg, job, Some(code), "timeout_ran");
                code
            } else {
                eprintln!("slotq: gave up waiting after {waited}s (exit {EXIT_TIMEOUT}); the command did not run");
                record(cfg, job, None, "timeout");
                EXIT_TIMEOUT
            }
        }
        Ok(Outcome::Cancelled(sig)) => {
            eprintln!("slotq: stopped while waiting (signal {sig}); the command did not run");
            record(cfg, job, None, "cancelled");
            128 + sig
        }
    }
}

pub fn cmd_run(args: &[String]) -> i32 {
    let o = match parse(args, false) {
        Ok(o) => o,
        Err(e) => return usage_error(&e),
    };
    signals::install();
    let cfg = Config::load();
    cfg.warn();
    let mut job = new_job(&o);
    // Nested in a job of the same pool, or on CI: run at once.
    if held_pools().contains(&o.pool) || on_ci() {
        return exec_direct(&cfg, &mut job, &o.cmd);
    }
    queue_and_exec(&cfg, &mut job, &o.cmd, o.timeout, o.on_timeout_run)
}

/// What `submit` leaves for its worker, in `jobs/<id>/spec.json`.
#[derive(Serialize, Deserialize)]
struct Spec {
    job: Job,
    argv: Vec<String>,
}

fn job_dir(cfg: &Config, id: &str) -> PathBuf {
    cfg.root.join("jobs").join(id)
}

/// Removes finished submitted jobs older than a week.
fn prune_jobs(cfg: &Config) {
    let Ok(entries) = fs::read_dir(cfg.root.join("jobs")) else { return };
    let week = Duration::from_secs(7 * 24 * 3600);
    for e in entries.flatten() {
        let exit = e.path().join("exit");
        let old = fs::metadata(&exit)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > week);
        if old {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

pub fn cmd_submit(args: &[String]) -> i32 {
    let o = match parse(args, true) {
        Ok(o) => o,
        Err(e) => return usage_error(&e),
    };
    let cfg = Config::load();
    cfg.warn();
    prune_jobs(&cfg);
    let job = new_job(&o);
    let dir = job_dir(&cfg, &job.id);
    let started = (|| -> io::Result<()> {
        fs::create_dir_all(&dir)?;
        let spec = Spec { job: job.clone(), argv: o.cmd.clone() };
        fs::write(dir.join("spec.json"), serde_json::to_vec(&spec)?)?;
        // The worker inherits this lock as fd 3 and holds it for its life, so `wait` can tell a worker that
        // died from one that is still going, from the moment `submit` returns.
        let alive = File::create(dir.join("alive"))?;
        if !queue::try_lock(&alive) {
            return Err(io::Error::other("job id taken"));
        }
        let out = File::create(dir.join("output.log"))?;
        let fd = alive.as_raw_fd();
        let mut c = Command::new(std::env::current_exe()?);
        c.arg("__worker").arg(&job.id).stdin(Stdio::null()).stdout(out.try_clone()?).stderr(out);
        // SAFETY: dup2, fcntl and setsid are async-signal-safe.
        unsafe {
            c.pre_exec(move || {
                if fd == 3 {
                    libc::fcntl(3, libc::F_SETFD, 0);
                } else if libc::dup2(fd, 3) < 0 {
                    return Err(io::Error::last_os_error());
                }
                libc::setsid();
                Ok(())
            });
        }
        c.spawn()?;
        Ok(())
    })();
    match started {
        Ok(()) => {
            println!("{}", job.id);
            0
        }
        Err(e) => {
            eprintln!("slotq: cannot submit: {e}");
            1
        }
    }
}

/// The detached process behind `submit`: waits, runs, and leaves the exit status in `jobs/<id>/exit`.
pub fn cmd_worker(args: &[String]) -> i32 {
    let Some(id) = args.first() else { return 2 };
    // Keep the inherited lock on fd 3, but out of the command's reach.
    // SAFETY: fcntl on an fd this process owns.
    unsafe { libc::fcntl(3, libc::F_SETFD, libc::FD_CLOEXEC) };
    signals::install();
    let cfg = Config::load();
    let dir = job_dir(&cfg, id);
    // Only now, with the handlers in place, may `cancel` signal this worker: a SIGTERM still ends in an `exit`.
    let tmp = dir.join("pid.tmp");
    if fs::write(&tmp, std::process::id().to_string()).is_ok() {
        let _ = fs::rename(&tmp, dir.join("pid"));
    }
    let spec: Spec = match fs::read(dir.join("spec.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(s) => s,
        None => {
            eprintln!("slotq: no job {id}");
            return 1;
        }
    };
    let mut job = spec.job;
    job.pid = std::process::id();
    // Submitted from inside a job of the same pool: that job holds the slot and may wait for this one.
    let code = if held_pools().contains(&job.pool) || on_ci() {
        exec_direct(&cfg, &mut job, &spec.argv)
    } else {
        queue_and_exec(&cfg, &mut job, &spec.argv, None, false)
    };
    let tmp = dir.join("exit.tmp");
    if fs::write(&tmp, format!("{code}\n")).is_ok() {
        let _ = fs::rename(&tmp, dir.join("exit"));
    }
    0
}

/// Where a job is now: waiting in line or running, by its id.
fn find(cfg: &Config, id: &str) -> Option<(Job, Option<usize>)> {
    for pool in queue::pools(cfg) {
        if let Some(h) = queue::holders(cfg, &pool).into_iter().find(|h| h.job.as_ref().is_some_and(|j| j.id == id)) {
            return h.job.map(|j| (j, None));
        }
        if let Some((pos, (_, j))) = queue::line_up(cfg, &pool).into_iter().enumerate().find(|(_, (_, j))| j.id == id) {
            return Some((j, Some(pos)));
        }
    }
    None
}

fn tail(path: &Path, lines: usize) -> String {
    let Ok(mut f) = File::open(path) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)));
    let mut s = String::new();
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    s.push_str(&String::from_utf8_lossy(&buf));
    let all: Vec<&str> = s.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

pub fn cmd_wait(args: &[String]) -> i32 {
    let mut id = None;
    let mut timeout = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--timeout" => match args.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                Some(t) => {
                    timeout = Some(Duration::from_secs(t));
                    i += 1;
                }
                None => return usage_error("--timeout takes whole seconds"),
            },
            a if id.is_none() && !a.starts_with("--") => id = Some(a.to_string()),
            a => return usage_error(&format!("unknown argument {a}")),
        }
        i += 1;
    }
    let Some(id) = id else { return usage_error("usage: slotq wait <id> [--timeout SEC]") };
    let cfg = Config::load();
    let dir = job_dir(&cfg, &id);
    if !dir.join("spec.json").exists() {
        eprintln!("slotq: no submitted job {id}");
        return 1;
    }
    let start = Instant::now();
    loop {
        if let Ok(code) = fs::read_to_string(dir.join("exit")) {
            let out = tail(&dir.join("output.log"), 20);
            if !out.is_empty() {
                println!("{out}");
            }
            println!("slotq: {id} finished: exit {}", code.trim());
            println!("slotq: full output: {}", dir.join("output.log").display());
            return 0;
        }
        let alive = File::open(dir.join("alive")).map(|f| {
            let free = queue::try_lock(&f);
            if free {
                queue::unlock(&f);
            }
            !free
        });
        if !alive.unwrap_or(false) && !dir.join("exit").exists() {
            eprintln!(
                "slotq: {id} ended without a result; its worker died. Output: {}",
                dir.join("output.log").display()
            );
            return 1;
        }
        if timeout.is_some_and(|t| start.elapsed() >= t) {
            match find(&cfg, &id) {
                Some((j, Some(pos))) => {
                    eprintln!(
                        "slotq: {id} is waiting, #{} in line for pool '{}' (exit {EXIT_NOT_DONE})",
                        pos + 1,
                        j.pool
                    )
                }
                Some((j, None)) => eprintln!(
                    "slotq: {id} is running for {} (exit {EXIT_NOT_DONE})",
                    duration(now_ms().saturating_sub(j.started.unwrap_or(now_ms())))
                ),
                None => eprintln!("slotq: {id} has not finished (exit {EXIT_NOT_DONE})"),
            }
            return EXIT_NOT_DONE;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

pub fn cmd_cancel(args: &[String]) -> i32 {
    let [id] = args else { return usage_error("usage: slotq cancel <id>") };
    let cfg = Config::load();
    // The pid belongs to a live slotq: it still holds a lock we just saw held. A worker that is still starting
    // (just after `submit`) gets up to 5 s to queue or run.
    let give_up = Instant::now() + Duration::from_secs(5);
    let (pid, state) = loop {
        match find(&cfg, id) {
            Some((j, Some(_))) => break (j.pid, "waiting; it leaves the line"),
            Some((j, None)) => break (j.pid, "running; the command gets the signal"),
            None => match live_worker(&cfg, id) {
                Worker::Ready(pid) => break (pid, "running outside the queue; the command gets the signal"),
                Worker::Starting if Instant::now() < give_up => std::thread::sleep(Duration::from_millis(100)),
                Worker::Starting => {
                    eprintln!("slotq: {id} is still starting; try again");
                    return 1;
                }
                Worker::Gone if job_dir(&cfg, id).join("exit").exists() => {
                    eprintln!("slotq: {id} has already finished");
                    return 0;
                }
                Worker::Gone => {
                    eprintln!("slotq: no waiting or running job {id}");
                    return 1;
                }
            },
        }
    };
    // A submitted job's worker leads its own process group (setsid), so the signal goes to the whole group:
    // a shell's children stop too, not only the shell.
    let pid = pid as i32;
    // SAFETY: getpgid and kill take a pid and a signal number.
    let target = if unsafe { libc::getpgid(pid) } == pid { -pid } else { pid };
    if unsafe { libc::kill(target, libc::SIGTERM) } != 0 {
        eprintln!("slotq: cannot signal {id} (pid {pid}): {}", io::Error::last_os_error());
        return 1;
    }
    eprintln!("slotq: sent SIGTERM to {id} ({state}, pid {pid})");
    0
}

enum Worker {
    Gone,
    Starting,
    Ready(u32),
}

/// A submitted job's worker: alive while it holds `alive`; ready for signals once it has written `pid`.
fn live_worker(cfg: &Config, id: &str) -> Worker {
    let dir = job_dir(cfg, id);
    let Ok(alive) = File::open(dir.join("alive")) else { return Worker::Gone };
    if queue::try_lock(&alive) {
        return Worker::Gone; // dropping the file releases our lock
    }
    match fs::read_to_string(dir.join("pid")).ok().and_then(|s| s.trim().parse().ok()) {
        Some(pid) => Worker::Ready(pid),
        None => Worker::Starting,
    }
}
