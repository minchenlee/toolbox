//! `status`: for people (text, `--watch`) and for dashboards and scripts (`--json`, schema `slotq.status/v1`).
//!
//! The JSON is the stable interface. Fields may be added within v1; renaming or removing one means v2.

use std::collections::HashMap;
use std::io::Write;
use std::time::Duration;

use serde_json::{json, Value};

use crate::config::Config;
use crate::machine::Machine;
use crate::queue::{self, Block, Holder};
use crate::usage::{self, CpuTicks, Tree, Usage};
use crate::util::{duration, iso, now_ms, short};

pub const SCHEMA: &str = "slotq.status/v1";

const GIB: f64 = (1u64 << 30) as f64;
const MIB: f64 = (1u64 << 20) as f64;

/// The last reading, so `--watch` can show CPU as a share of the time between two readings.
pub struct Prev {
    at_ms: u64,
    ticks: Option<CpuTicks>,
    jobs: HashMap<String, u64>,
}

/// One reading of the machine and the jobs' process trees, and the CPU share since `prev`.
struct Reading {
    m: Machine,
    ticks: Option<CpuTicks>,
    mem: Option<usage::Memory>,
    tree: Option<Tree>,
    now: u64,
    cpu_pct: Option<f64>,
}

impl Reading {
    fn take(cfg: &Config, pools: &[(String, Vec<Holder>)], prev: Option<&Prev>) -> Reading {
        let now = now_ms();
        let ticks = usage::cpu_ticks();
        let busy = pools.iter().any(|(_, held)| held.iter().any(|h| h.job.is_some()));
        let cpu_pct = match (prev.and_then(|p| p.ticks), ticks) {
            (Some(before), Some(t)) => t.pct_since(&before),
            _ => None,
        };
        Reading { m: Machine::measure(cfg), ticks, mem: usage::memory(), tree: busy.then(Tree::take), now, cpu_pct }
    }

    fn job(&self, pid: u32) -> Option<Usage> {
        self.tree.as_ref()?.usage(pid)
    }

    /// One core fully busy is 100.
    fn job_cpu_pct(&self, id: &str, u: &Usage, prev: Option<&Prev>) -> Option<f64> {
        let p = prev?;
        let before = *p.jobs.get(id)?;
        let wall_ns = self.now.checked_sub(p.at_ms)?.checked_mul(1_000_000)?;
        if wall_ns == 0 {
            return None;
        }
        Some(u.cpu_ns.checked_sub(before)? as f64 * 100.0 / wall_ns as f64)
    }

    fn remember(&self, pools: &[(String, Vec<Holder>)]) -> Prev {
        let mut jobs = HashMap::new();
        for (_, held) in pools {
            for j in held.iter().filter_map(|h| h.job.as_ref()) {
                if let Some(u) = self.job(j.pid) {
                    jobs.insert(j.id.clone(), u.cpu_ns);
                }
            }
        }
        Prev { at_ms: self.now, ticks: self.ticks, jobs }
    }
}

fn round(v: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (v * f).round() / f
}

fn held_pools(cfg: &Config) -> Vec<(String, Vec<Holder>)> {
    queue::pools(cfg).into_iter().map(|p| (p.clone(), queue::holders(cfg, &p))).collect()
}

/// The JSON, with CPU shares (`cpu_pct`) only when there is an earlier reading to compare with.
pub fn snapshot(cfg: &Config, prev: Option<&Prev>) -> (Value, Prev) {
    let held_by_pool = held_pools(cfg);
    let r = Reading::take(cfg, &held_by_pool, prev);
    let m = &r.m;
    let now = r.now;
    let paused = if queue::paused(cfg) {
        json!({ "reason": "manual", "detail": "paused with `slotq pause`" })
    } else if m.disk_free_gib < cfg.min_disk_gb {
        json!({ "reason": "disk", "detail": Block::Disk(m.disk_free_gib).describe(cfg, m) })
    } else {
        Value::Null
    };
    let pools: Vec<Value> = held_by_pool
        .iter()
        .map(|(pool, held)| {
            let running: Vec<Value> = held
                .iter()
                .map(|h| match &h.job {
                    Some(j) => {
                        let mut v = json!({
                            "id": j.id, "slot": h.index, "who": j.who, "cmd": j.cmd, "cwd": j.cwd, "pid": j.pid,
                            "terminal": j.terminal,
                            "queued": iso(j.queued), "started": j.started.map(iso),
                            "overdue": match (j.started, j.max_min) {
                                (Some(s), Some(max)) => now.saturating_sub(s) > max * 60_000,
                                _ => false,
                            },
                            "usage": Value::Null,
                        });
                        if let Some(u) = r.job(j.pid) {
                            let mut uv = json!({
                                "procs": u.procs,
                                "mem_mib": round(u.mem as f64 / MIB, 1),
                                "cpu_sec": round(u.cpu_ns as f64 / 1e9, 2),
                            });
                            if let Some(pct) = r.job_cpu_pct(&j.id, &u, prev) {
                                uv["cpu_pct"] = json!(round(pct, 1));
                            }
                            v["usage"] = uv;
                        }
                        v
                    }
                    None => json!({ "slot": h.index }),
                })
                .collect();
            let waiting: Vec<Value> = queue::line_up(cfg, pool)
                .iter()
                .enumerate()
                .map(|(pos, (_, j))| {
                    let blocked = queue::admit(cfg, m, pool, pos, held).err();
                    json!({
                        "id": j.id, "pos": pos + 1, "who": j.who, "cmd": j.cmd, "cwd": j.cwd, "pid": j.pid,
                        "terminal": j.terminal,
                        "since": iso(j.queued),
                        "blocked_by": blocked.as_ref().map(Block::key),
                        "why": blocked.map(|b| b.describe(cfg, m)),
                    })
                })
                .collect();
            json!({ "name": pool, "slots": cfg.slots(pool), "running": running, "waiting": waiting })
        })
        .collect();
    let mut machine = json!({
        "cores": m.cores,
        "load1": round(m.load1, 2),
        "mem_free_pct": m.mem_free_pct,
        "mem_total_gib": r.mem.map(|x| round(x.total as f64 / GIB, 2)),
        "mem_used_gib": r.mem.map(|x| round(x.used as f64 / GIB, 2)),
        "cpu_ticks": r.ticks.map(|t| json!({ "busy": t.busy, "total": t.total })),
        "disk_free_gib": if m.disk_free_gib.is_finite() { json!(round(m.disk_free_gib, 1)) } else { Value::Null },
        "disk_path": cfg.disk_path.display().to_string(),
    });
    if let Some(pct) = r.cpu_pct {
        machine["cpu_pct"] = json!(round(pct, 1));
    }
    let v = json!({
        "schema": SCHEMA,
        "time": iso(now),
        "paused": paused,
        "machine": machine,
        "limits": {
            "min_disk_gb": cfg.min_disk_gb,
            "min_free_pct": cfg.min_free_pct,
            "load_frac": cfg.load_frac,
            "settle_sec": cfg.settle_ms / 1000,
        },
        "config": {
            "path": cfg.file_path().display().to_string(),
            "exists": cfg.file_path().exists(),
            "problems": cfg.problems,
        },
        "pools": pools,
    });
    (v, r.remember(&held_by_pool))
}

/// Memory as a person reads it: 812M, 1.2G.
fn mem_short(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.1}G", b / GIB)
    } else {
        format!("{:.0}M", b / MIB)
    }
}

/// The same facts as text for a person.
pub fn text(cfg: &Config, prev: Option<&Prev>) -> (String, Prev) {
    let held_by_pool = held_pools(cfg);
    let r = Reading::take(cfg, &held_by_pool, prev);
    let m = &r.m;
    let now = r.now;
    let cpu = r.cpu_pct.map(|p| format!("cpu {p:.0}% · ")).unwrap_or_default();
    let mem = match r.mem {
        Some(x) => format!("memory {:.1}/{:.1} GiB used", x.used as f64 / GIB, x.total as f64 / GIB),
        None => format!("memory {}% free", m.mem_free_pct),
    };
    let mut out = format!(
        "slotq · {cpu}load {:.1}/{} cores · {mem} · disk {:.1} GiB free (min {})\n",
        m.load1, m.cores, m.disk_free_gib, cfg.min_disk_gb
    );
    if queue::paused(cfg) {
        out.push_str("PAUSED: no new job starts until `slotq resume`\n");
    } else if m.disk_free_gib < cfg.min_disk_gb {
        out.push_str(&format!("PAUSED: {}\n", Block::Disk(m.disk_free_gib).describe(cfg, m)));
    }
    for p in &cfg.problems {
        out.push_str(&format!("config problem: {p}\n"));
    }
    for (pool, held) in &held_by_pool {
        let line = queue::line_up(cfg, pool);
        out.push_str(&format!("\n{pool}  {}/{} running, {} waiting\n", held.len(), cfg.slots(pool), line.len()));
        for h in held {
            let Some(j) = &h.job else {
                out.push_str(&format!("  [{}] ?\n", h.index));
                continue;
            };
            let ran = j.started.map(|s| now.saturating_sub(s)).unwrap_or(0);
            let overdue = j.max_min.is_some_and(|max| ran > max * 60_000);
            let use_col = match r.job(j.pid) {
                Some(u) => match r.job_cpu_pct(&j.id, &u, prev) {
                    Some(p) => format!(" {:>6} {:>4.0}%", mem_short(u.mem), p),
                    None => format!(" {:>6}", mem_short(u.mem)),
                },
                None => String::new(),
            };
            out.push_str(&format!(
                "  [{}] {:<16} {:<44} {:>7}{}  {}{}\n",
                h.index,
                short(&j.who, 16),
                short(&j.cmd, 44),
                duration(ran),
                use_col,
                j.id,
                if overdue { "  OVERDUE" } else { "" }
            ));
        }
        for (pos, (_, j)) in line.iter().enumerate() {
            let why = queue::admit(cfg, m, pool, pos, held).err();
            out.push_str(&format!(
                "  #{} {:<16} {:<44} {:>7}  {}  waits for {}\n",
                pos + 1,
                short(&j.who, 16),
                short(&j.cmd, 44),
                duration(now.saturating_sub(j.queued)),
                j.id,
                why.as_ref().map(Block::key).unwrap_or("its turn")
            ));
        }
    }
    (out, r.remember(&held_by_pool))
}

pub fn cmd_status(args: &[String]) -> i32 {
    let mut as_json = false;
    let mut watch = false;
    for a in args {
        match a.as_str() {
            "--json" => as_json = true,
            "--watch" => watch = true,
            other => {
                eprintln!("slotq: unknown option {other}\nusage: slotq status [--json] [--watch]");
                return 2;
            }
        }
    }
    let cfg = Config::load();
    let render = |prev: Option<&Prev>| {
        if as_json {
            let (v, p) = snapshot(&cfg, prev);
            (v.to_string(), p)
        } else {
            text(&cfg, prev)
        }
    };
    if !watch {
        println!("{}", render(None).0.trim_end());
        return 0;
    }
    let mut prev: Option<Prev> = None;
    loop {
        let (body, next) = render(prev.as_ref());
        prev = Some(next);
        let mut stdout = std::io::stdout();
        if !as_json {
            let _ = write!(stdout, "\x1b[H\x1b[2J");
        }
        let _ = writeln!(stdout, "{}", body.trim_end());
        let _ = stdout.flush();
        std::thread::sleep(Duration::from_secs(2));
    }
}
