//! slotq: a machine-wide queue for heavy commands. See README.md.

mod config;
mod machine;
mod queue;
mod run;
mod signals;
mod status;
mod usage;
mod util;

const USAGE: &str = "\
slotq: heavy commands take turns on a machine shared by agents.

  slotq run    [--pool P] [--who NAME] [--timeout SEC] [--on-timeout fail|run] [--max MIN] -- <command...>
               wait for a slot, run the command unchanged, return its exit status (75: gave up waiting)
  slotq submit [--pool P] [--who NAME] [--max MIN] -- <command...>
               queue it in the background and print its id at once
  slotq wait   <id> [--timeout SEC]     0: finished (prints its exit status and last lines); 3: not yet
  slotq cancel <id>                     leave the line, or stop the running command (SIGTERM)
  slotq status [--json] [--watch]       who runs, who waits and why; --json is schema slotq.status/v1
  slotq pause | slotq resume            stop or restart new jobs; running ones go on
  slotq config                          where the settings file is, and each limit with its source

A job starts when its pool has a free slot, first in line first, and the disk has at least
SLOTQ_MIN_DISK_GB (5) free. A second or later job in a pool also needs SLOTQ_MIN_FREE_PCT (30) % free
memory, a 1-minute load below SLOTQ_LOAD_FRAC (0.9) x cores, and SLOTQ_SETTLE_SEC (60) since the pool's
newest job started. Running jobs are never stopped.

Slots per pool: SLOTQ_POOL_<NAME> (default pool 3, others 1). Put the limits (SLOTQ_POOL_<NAME>,
SLOTQ_MIN_DISK_GB, SLOTQ_DISK_PATH, SLOTQ_MIN_FREE_PCT, SLOTQ_LOAD_FRAC, SLOTQ_SETTLE_SEC) in
$SLOTQ_DIR/slotq-config as KEY=VALUE lines, so every caller uses the same ones; the file wins over the
environment. Per call, in the environment: SLOTQ_DIR, SLOTQ_WHO, SLOTQ_POOL, SLOTQ_ON_TIMEOUT=run,
SLOTQ_NO_SKIP_CI.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let code = match args.first().map(String::as_str) {
        Some("run") => run::cmd_run(rest),
        Some("submit") => run::cmd_submit(rest),
        Some("__worker") => run::cmd_worker(rest),
        Some("wait") => run::cmd_wait(rest),
        Some("cancel") => run::cmd_cancel(rest),
        Some("status") => status::cmd_status(rest),
        Some("config") => config::cmd_config(rest),
        Some("pause") => queue::set_paused(true),
        Some("resume") => queue::set_paused(false),
        Some("--version") | Some("-V") => {
            println!("slotq {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Some("help") | Some("--help") | Some("-h") => {
            print!("{USAGE}");
            0
        }
        None => {
            eprint!("{USAGE}");
            2
        }
        Some(other) => {
            eprint!("slotq: unknown command '{other}'\n\n{USAGE}");
            2
        }
    };
    std::process::exit(code);
}
