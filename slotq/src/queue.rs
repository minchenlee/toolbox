//! Slots and the line, kept as files under `SLOTQ_DIR`; no daemon.
//!
//! A slot is `pools/<pool>/slots/<n>.slot`. Whoever holds an exclusive `flock` on it owns it and writes the job it
//! runs into it. A place in line is `pools/<pool>/queue/<nanos>-<id>.ticket`, locked by its waiter for as long as it
//! waits. The kernel drops a `flock` when its holder ends, `kill -9` included, so a slot or ticket that someone else
//! can lock is free or left over, and nothing has to be reclaimed by hand.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::machine::Machine;
use crate::signals;
use crate::util::{duration, now_ms, now_nanos};

/// A job as the slot and ticket files record it. Times are Unix milliseconds.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Job {
    pub id: String,
    pub pool: String,
    pub who: String,
    pub cmd: String,
    pub cwd: String,
    /// The `slotq` process that waits or runs; `cancel` signals it.
    pub pid: u32,
    pub queued: u64,
    #[serde(default)]
    pub started: Option<u64>,
    #[serde(default)]
    pub max_min: Option<u64>,
    /// The herdr-core terminal the job came from (`HC_TERMINAL_ID`, e.g. `t1g`), so a UI can open the agent's
    /// tab. None outside Herdr.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
}

pub fn try_lock(f: &File) -> bool {
    // SAFETY: flock on a file descriptor we own.
    unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

pub fn unlock(f: &File) {
    // SAFETY: as above.
    unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) };
}

fn open_rw(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)
}

fn read_job(f: &mut File) -> Option<Job> {
    let mut s = String::new();
    f.seek(SeekFrom::Start(0)).ok()?;
    f.read_to_string(&mut s).ok()?;
    serde_json::from_str(&s).ok()
}

fn write_job(f: &mut File, job: &Job) {
    let _ = f.set_len(0);
    let _ = f.seek(SeekFrom::Start(0));
    let _ = f.write_all(serde_json::to_string(job).unwrap_or_default().as_bytes());
    let _ = f.flush();
}

pub fn pool_dir(cfg: &Config, pool: &str) -> PathBuf {
    cfg.root.join("pools").join(pool)
}

fn paused_path(cfg: &Config) -> PathBuf {
    cfg.root.join("PAUSED")
}

pub fn paused(cfg: &Config) -> bool {
    paused_path(cfg).exists()
}

pub fn set_paused(on: bool) -> i32 {
    let cfg = Config::load();
    let path = paused_path(&cfg);
    let r = if on {
        fs::create_dir_all(&cfg.root).and_then(|_| fs::write(&path, b""))
    } else {
        match fs::remove_file(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    };
    match r {
        Ok(()) => {
            eprintln!(
                "slotq: {}",
                if on { "paused: no new job starts until `slotq resume`; running jobs go on" } else { "resumed" }
            );
            0
        }
        Err(e) => {
            eprintln!("slotq: {}: {e}", path.display());
            1
        }
    }
}

/// A slot someone holds.
pub struct Holder {
    pub index: usize,
    /// `None` while the holder is between emptying the file and writing it.
    pub job: Option<Job>,
}

/// Every held slot of a pool, by index.
pub fn holders(cfg: &Config, pool: &str) -> Vec<Holder> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(pool_dir(cfg, pool).join("slots")) else {
        return out;
    };
    for e in entries.flatten() {
        let path = e.path();
        let Some(index) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".slot"))
            .and_then(|n| n.parse::<usize>().ok())
        else {
            continue;
        };
        let Ok(mut f) = open_rw(&path) else { continue };
        if try_lock(&f) {
            unlock(&f);
            continue;
        }
        out.push(Holder { index, job: read_job(&mut f) });
    }
    out.sort_by_key(|h| h.index);
    out
}

/// A slot this process holds; dropping it (or ending) frees it.
pub struct Held {
    _file: File,
}

fn try_take(cfg: &Config, pool: &str, index: usize, job: &mut Job) -> Option<Held> {
    let dir = pool_dir(cfg, pool).join("slots");
    fs::create_dir_all(&dir).ok()?;
    let mut f = open_rw(&dir.join(format!("{index}.slot"))).ok()?;
    if !try_lock(&f) {
        return None;
    }
    job.started = Some(now_ms());
    write_job(&mut f, job);
    Some(Held { _file: f })
}

/// A place in line; dropping it leaves the line.
pub struct Ticket {
    pub path: PathBuf,
    _file: File,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        // The file closes after this, which drops the lock.
        let _ = fs::remove_file(&self.path);
    }
}

fn take_ticket(cfg: &Config, job: &Job) -> io::Result<Ticket> {
    let queue = pool_dir(cfg, &job.pool).join("queue");
    let tmp = cfg.root.join("tmp");
    fs::create_dir_all(&queue)?;
    fs::create_dir_all(&tmp)?;
    let name = format!("{:020}-{}.ticket", now_nanos(), job.id);
    let staging = tmp.join(&name);
    let mut f = OpenOptions::new().read(true).write(true).create_new(true).open(&staging)?;
    write_job(&mut f, job);
    if !try_lock(&f) {
        let _ = fs::remove_file(&staging);
        return Err(io::Error::other("could not lock a new ticket"));
    }
    // Locked before it shows in the line, so nobody takes it for a leftover.
    let path = queue.join(&name);
    fs::rename(&staging, &path)?;
    Ok(Ticket { path, _file: f })
}

/// Everyone waiting in a pool, first in line first; clears tickets whose waiter has ended.
pub fn line_up(cfg: &Config, pool: &str) -> Vec<(PathBuf, Job)> {
    let Ok(entries) = fs::read_dir(pool_dir(cfg, pool).join("queue")) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> =
        entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ticket")).collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let Ok(mut f) = OpenOptions::new().read(true).write(true).open(&path) else { continue };
        if try_lock(&f) {
            // Its waiter has ended.
            let _ = fs::remove_file(&path);
            continue;
        }
        if let Some(job) = read_job(&mut f) {
            out.push((path, job));
        }
    }
    out
}

/// Why a job may not start yet.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Paused,
    Disk(f64),
    Slots,
    Memory(u32),
    Load(f64),
    Settle,
}

impl Block {
    /// The `blocked_by` value in `status --json`.
    pub fn key(&self) -> &'static str {
        match self {
            Block::Paused => "paused",
            Block::Disk(_) => "disk",
            Block::Slots => "slots",
            Block::Memory(_) => "memory",
            Block::Load(_) => "load",
            Block::Settle => "settle",
        }
    }

    pub fn describe(&self, cfg: &Config, m: &Machine) -> String {
        match self {
            Block::Paused => "slotq is paused (`slotq resume` starts new jobs again)".into(),
            Block::Disk(free) => format!(
                "the disk has {free:.1} GiB free, below {} GiB (SLOTQ_MIN_DISK_GB); no job starts until space is freed",
                cfg.min_disk_gb
            ),
            Block::Slots => "every slot of the pool is taken".into(),
            Block::Memory(free) => format!(
                "memory is {free}% free; another job in this pool starts at {}% (SLOTQ_MIN_FREE_PCT)",
                cfg.min_free_pct
            ),
            Block::Load(load) => format!(
                "the load is {load:.1} on {} cores; another job in this pool starts below {:.1} (SLOTQ_LOAD_FRAC)",
                m.cores,
                cfg.load_frac * m.cores as f64
            ),
            Block::Settle => format!(
                "the newest job in this pool started under {}s ago; waiting to see its load (SLOTQ_SETTLE_SEC)",
                cfg.settle_ms / 1000
            ),
        }
    }
}

/// Whether the job at `pos` in a pool's line may start now, and if so, the free slots.
///
/// 1. Nothing starts while slotq is paused or the disk is below its floor.
/// 2. Each pool runs at most its number of slots, first in line first.
/// 3. The first job of a pool always starts; any further one also needs free memory, a load below the
///    ceiling, and the pool's newest job to have settled.
pub fn admit(cfg: &Config, m: &Machine, pool: &str, pos: usize, held: &[Holder]) -> Result<Vec<usize>, Block> {
    if paused(cfg) {
        return Err(Block::Paused);
    }
    if m.disk_free_gib < cfg.min_disk_gb {
        return Err(Block::Disk(m.disk_free_gib));
    }
    let free: Vec<usize> = (0..cfg.slots(pool)).filter(|i| !held.iter().any(|h| h.index == *i)).collect();
    if pos >= free.len() {
        return Err(Block::Slots);
    }
    if held.len() + pos >= 1 {
        if m.mem_free_pct < cfg.min_free_pct {
            return Err(Block::Memory(m.mem_free_pct));
        }
        if m.load1 >= cfg.load_frac * m.cores as f64 {
            return Err(Block::Load(m.load1));
        }
        let now = now_ms();
        let settling = held
            .iter()
            .filter_map(|h| h.job.as_ref().and_then(|j| j.started))
            .any(|s| now.saturating_sub(s) < cfg.settle_ms);
        if settling {
            return Err(Block::Settle);
        }
    }
    Ok(free)
}

pub enum Outcome {
    Got(Held),
    TimedOut,
    Cancelled(i32),
}

fn running_summary(held: &[Holder]) -> String {
    let now = now_ms();
    let parts: Vec<String> = held
        .iter()
        .map(|h| match &h.job {
            Some(j) => format!(
                "{}: {} ({})",
                j.who,
                crate::util::short(&j.cmd, 60),
                duration(now.saturating_sub(j.started.unwrap_or(now)))
            ),
            None => "?".into(),
        })
        .collect();
    if parts.is_empty() {
        "nothing".into()
    } else {
        parts.join(" | ")
    }
}

/// Waits in line for a slot of `job.pool`, says why while it waits, and takes the slot.
pub fn acquire(cfg: &Config, job: &mut Job, timeout: Option<Duration>) -> io::Result<Outcome> {
    let pool = job.pool.clone();
    let ticket = take_ticket(cfg, job)?;
    let start = Instant::now();
    let mut said = String::new();
    let mut said_at = start;
    let pause = Duration::from_millis(400 + u64::from(std::process::id() % 200));
    loop {
        let sig = signals::pending();
        if sig != 0 {
            return Ok(Outcome::Cancelled(sig));
        }
        let line = line_up(cfg, &pool);
        let pos = line.iter().position(|(p, _)| *p == ticket.path).unwrap_or(line.len());
        let held = holders(cfg, &pool);
        let m = Machine::measure(cfg);
        match admit(cfg, &m, &pool, pos, &held) {
            Ok(free) => {
                for i in free {
                    if let Some(h) = try_take(cfg, &pool, i, job) {
                        drop(ticket);
                        if start.elapsed() >= Duration::from_secs(1) {
                            eprintln!(
                                "slotq: got slot {i} of pool '{}' after {}",
                                pool,
                                duration(start.elapsed().as_millis() as u64)
                            );
                        }
                        return Ok(Outcome::Got(h));
                    }
                }
            }
            Err(b) => {
                let key = format!("{}#{pos}", b.key());
                if key != said || said_at.elapsed() >= Duration::from_secs(60) {
                    eprintln!(
                        "slotq: waiting, #{} in line for pool '{}': {}; running: {}",
                        pos + 1,
                        pool,
                        b.describe(cfg, &m),
                        running_summary(&held)
                    );
                    said = key;
                    said_at = Instant::now();
                }
            }
        }
        if timeout.is_some_and(|t| start.elapsed() >= t) {
            return Ok(Outcome::TimedOut);
        }
        std::thread::sleep(pause);
    }
}

/// Pools that exist on disk or in the environment, `default` first.
pub fn pools(cfg: &Config) -> Vec<String> {
    let mut out = vec!["default".to_string()];
    if let Ok(entries) = fs::read_dir(cfg.root.join("pools")) {
        for e in entries.flatten() {
            if let Some(n) = e.file_name().to_str() {
                out.push(n.to_string());
            }
        }
    }
    out.extend(cfg.named_pools());
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| crate::config::valid_pool(p) && seen.insert(p.clone()));
    out[1..].sort();
    out
}
