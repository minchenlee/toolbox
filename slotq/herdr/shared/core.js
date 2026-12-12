// slotq for the Herdr app: reading `slotq status --json` and turning it into what the panel and the bar show.
// This file is copied into each mod folder by `npm run sync`; edit it in herdr/shared/.
//
// The mod is only a view: the queue lives in the slotq CLI. Every action runs the CLI.

export const POLL_MS = 3000;
export const SCHEMA = "slotq.status/v1";

/** Where slotq may be when the app's PATH does not have it. */
export function candidates(home) {
  return ["slotq", `${home}/.local/bin/slotq`, `${home}/.cargo/bin/slotq`, "/opt/homebrew/bin/slotq", "/usr/local/bin/slotq"];
}

/** Keeps the last two readings, so CPU can be a share of the time between them. */
export class Feed {
  constructor() {
    this.bin = null;
    this.snap = null;
    this.error = null;
    this.cpu = null; // machine CPU %, null until the second reading
    this.jobCpu = {}; // job id -> CPU % (100 = one core)
    this.last = null; // { at, ticks, jobs: { id: cpu_sec } }
  }

  /** Runs `slotq <args>` with the first binary that starts. Rejects when none does. */
  async slotq(exec, home, args) {
    const list = this.bin ? [this.bin] : candidates(home);
    let lastErr = null;
    for (const bin of list) {
      try {
        const r = await exec(bin, args);
        this.bin = bin;
        return r;
      } catch (e) {
        lastErr = e;
      }
    }
    this.bin = null;
    throw lastErr ?? new Error("slotq not found");
  }

  /** One reading. Returns true when what the mod shows may have changed. */
  async read(exec, home, now = Date.now()) {
    let r;
    try {
      r = await this.slotq(exec, home, ["status", "--json"]);
    } catch {
      return this.fail("not-found");
    }
    if (r.code !== 0) return this.fail("failed", (r.stderr || "").trim());
    let snap;
    try {
      snap = JSON.parse(r.stdout);
    } catch {
      return this.fail("failed", "status --json did not print JSON");
    }
    if (snap?.schema !== SCHEMA) {
      return this.fail("failed", `unknown schema ${snap?.schema}`);
    }
    this.take(snap, now);
    return true;
  }

  fail(kind, detail = "") {
    this.error = { kind, detail };
    this.snap = null;
    this.last = null;
    this.cpu = null;
    this.jobCpu = {};
    return true;
  }

  take(snap, now) {
    const ticks = snap.machine?.cpu_ticks ?? null;
    const jobs = {};
    for (const p of snap.pools ?? []) for (const j of p.running ?? []) if (j.id && j.usage) jobs[j.id] = j.usage.cpu_sec;
    const prev = this.last;
    this.cpu = null;
    this.jobCpu = {};
    if (prev) {
      if (prev.ticks && ticks) {
        const busy = ticks.busy - prev.ticks.busy;
        const total = ticks.total - prev.ticks.total;
        if (total > 0 && busy >= 0 && busy <= total) this.cpu = (busy * 100) / total;
      }
      const secs = (now - prev.at) / 1000;
      if (secs > 0) {
        for (const [id, sec] of Object.entries(jobs)) {
          const before = prev.jobs[id];
          if (typeof before === "number" && typeof sec === "number" && sec >= before) this.jobCpu[id] = ((sec - before) * 100) / secs;
        }
      }
    }
    this.last = { at: now, ticks, jobs };
    this.snap = snap;
    this.error = null;
  }
}

/** 0:08, 3:40, 64:05, 2h05. */
export function clock(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(s / 60);
  if (m >= 100) return `${Math.floor(m / 60)}h${String(m % 60).padStart(2, "0")}`;
  return `${m}:${String(s % 60).padStart(2, "0")}`;
}

/** 310M, 3.1G. */
export function mem(mib) {
  if (typeof mib !== "number") return "";
  return mib >= 1024 ? `${(mib / 1024).toFixed(1)}G` : `${Math.round(mib)}M`;
}

const since = (iso, now) => {
  const t = Date.parse(iso ?? "");
  return Number.isFinite(t) ? Math.max(0, now - t) : 0;
};

/** Waiting for these needs no word: the full slots say it. */
const PLAIN = new Set([null, undefined, "slots"]);

/**
 * What to show. `state`: "error" | "disk" | "paused" | "idle" | "busy".
 * Each pool: { name, slots, used, rows }, rows running first, then waiting in line order.
 */
export function model(feed, now = Date.now()) {
  if (feed.error || !feed.snap) {
    return { state: "error", error: feed.error ?? { kind: "starting", detail: "" }, pools: [], running: 0, waiting: 0, foot: null };
  }
  const s = feed.snap;
  let running = 0;
  let waiting = 0;
  const pools = (s.pools ?? []).map((p) => {
    const run = (p.running ?? []).filter((j) => j.id);
    const wait = p.waiting ?? [];
    running += run.length;
    waiting += wait.length;
    const rows = [
      ...run.map((j) => ({
        kind: "run",
        id: j.id,
        who: j.who,
        cmd: j.cmd,
        terminal: j.terminal ?? null,
        time: clock(since(j.started ?? j.queued, now)),
        overdue: Boolean(j.overdue),
        mem: mem(j.usage?.mem_mib),
        cpu: typeof feed.jobCpu[j.id] === "number" ? `${Math.round(feed.jobCpu[j.id])}%` : "",
      })),
      ...wait.map((j) => ({
        kind: "wait",
        id: j.id,
        who: j.who,
        cmd: j.cmd,
        terminal: j.terminal ?? null,
        time: clock(since(j.since, now)),
        overdue: false,
        mem: "",
        cpu: "",
      })),
    ];
    const first = wait[0];
    const why = first && !PLAIN.has(first.blocked_by) && first.blocked_by !== "paused" && first.blocked_by !== "disk" ? first.why : null;
    return { name: p.name, slots: p.slots, used: (p.running ?? []).length, waiting: wait.length, rows, why };
  });
  const m = s.machine ?? {};
  const low = typeof m.disk_free_gib === "number" && m.disk_free_gib < (s.limits?.min_disk_gb ?? 0);
  const foot = {
    cpu: typeof feed.cpu === "number" ? `cpu ${Math.round(feed.cpu)}%` : null,
    mem: typeof m.mem_used_gib === "number" && typeof m.mem_total_gib === "number" ? `mem ${m.mem_used_gib.toFixed(1)}/${Math.round(m.mem_total_gib)} GB` : null,
    disk: typeof m.disk_free_gib === "number" ? `disk ${m.disk_free_gib.toFixed(1)} GiB` : null,
    lowDisk: low,
  };
  const state = s.paused?.reason === "disk" ? "disk" : s.paused ? "paused" : running + waiting === 0 ? "idle" : "busy";
  return {
    state,
    paused: s.paused ?? null,
    disk: { free: m.disk_free_gib, floor: s.limits?.min_disk_gb },
    pools,
    running,
    waiting,
    problems: s.config?.problems ?? [],
    configPath: s.config?.path ?? null,
    foot,
  };
}

/** "4 running · 3 waiting". */
export function headline(v) {
  if (v.state === "error") return "";
  const parts = [];
  if (v.running) parts.push(`${v.running} running`);
  if (v.waiting) parts.push(`${v.waiting} waiting`);
  return parts.join(" · ") || "idle";
}

/** Why the panel cannot show the queue, for a person. */
export function errorText(e) {
  if (e.kind === "not-found") return { title: "slotq not found", body: "Install slotq and put it on PATH, or in ~/.local/bin." };
  if (e.kind === "starting") return { title: "Reading the queue…", body: "" };
  return { title: "slotq status failed", body: e.detail || "" };
}

/**
 * The notifications to post now, given the keys already posted. Returns { posts, seen }.
 * On by default: disk pause (once per pause), a job over its --max (once per job), config problems (once per text).
 */
export function alerts(v, seen) {
  const next = new Set();
  const posts = [];
  const post = (key, n) => {
    next.add(key);
    if (!seen.includes(key)) posts.push(n);
  };
  if (v.state === "error") return { posts, seen };
  if (v.state === "disk") {
    const n = v.pools.reduce((a, p) => a + p.waiting, 0);
    post("disk", {
      title: "slotq paused: disk",
      body: `${fmt(v.disk.free)} GiB free, floor is ${v.disk.floor} GiB. ${n} ${n === 1 ? "job waits" : "jobs wait"}.`,
      level: "error",
    });
  }
  for (const p of v.pools) {
    for (const r of p.rows) {
      if (r.kind !== "run" || !r.overdue) continue;
      post(`over:${r.id}`, {
        title: `${r.who} is over its time`,
        body: `${r.cmd} has run ${r.time}. slotq does not stop it.`,
        level: "warning",
        ...(r.terminal ? { action: { name: "pane.focus", args: { terminal: r.terminal } } } : {}),
      });
    }
  }
  if (v.problems.length) {
    const n = v.problems.length;
    post(`config:${v.problems.join("\n")}`, {
      title: `slotq-config has ${n} ${n === 1 ? "problem" : "problems"}`,
      body: v.problems[0],
      level: "warning",
    });
  }
  // Keep only what still holds, so a new disk pause or the same problem coming back posts again.
  return { posts, seen: [...next] };
}

const fmt = (x) => (typeof x === "number" ? x.toFixed(1) : "?");
