import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { Feed, model, alerts, clock, mem, headline } from "../shared/core.js";
import SlotqPanel from "../mods/slotq/main.js";
import SlotqBar, { popupHeight } from "../mods/slotq-bar/main.js";

const T0 = Date.parse("2026-11-05T10:00:00Z");

function snap(over = {}) {
  return {
    schema: "slotq.status/v1",
    time: "2026-11-05T10:00:00Z",
    paused: null,
    machine: { cores: 8, load1: 3.3, mem_free_pct: 40, mem_total_gib: 16, mem_used_gib: 11.24, cpu_ticks: { busy: 1000, total: 4000 }, disk_free_gib: 11.5 },
    limits: { min_disk_gb: 5, min_free_pct: 30, load_frac: 0.9, settle_sec: 120 },
    config: { path: "/h/.local/state/slotq/slotq-config", exists: true, problems: [] },
    pools: [
      {
        name: "build",
        slots: 1,
        running: [
          { id: "j-1", slot: 0, who: "c9-main-orch", cmd: "npm run tauri build", terminal: "t1g", started: "2026-11-05T09:58:07Z", overdue: false, usage: { procs: 6, mem_mib: 3174, cpu_sec: 100 } },
        ],
        waiting: [
          { id: "j-2", pos: 1, who: "ui-hcore-dev", cmd: "swift build", terminal: null, since: "2026-11-05T09:56:20Z", blocked_by: "slots", why: "all 1 slots taken" },
        ],
      },
      {
        name: "default",
        slots: 2,
        running: [{ id: "j-3", slot: 0, who: "c9-main-orch/p5", cmd: "cargo test --lib", terminal: "t2", started: "2026-11-05T08:55:55Z", overdue: true, usage: null }],
        waiting: [{ id: "j-4", pos: 1, who: "sr-tether3d-dev", cmd: "bash parc.sh", since: "2026-11-05T09:59:29Z", blocked_by: "memory", why: "memory 22% free, needs 30%" }],
      },
    ],
    ...over,
  };
}

const ok = (s) => ({ code: 0, stdout: JSON.stringify(s), stderr: "" });

beforeEach(() => {
  reset();
  fake.settings = { zoom: 1, font_family: "Menlo" };
});

test("CPU is a share of the time between two readings, for the machine and each job", async () => {
  const f = new Feed();
  let s = snap();
  const exec = async () => ok(s);
  await f.read(exec, "/h", T0);
  assert.equal(f.cpu, null, "one reading has no CPU share");
  assert.deepEqual(f.jobCpu, {});
  s = snap();
  s.machine.cpu_ticks = { busy: 1300, total: 4400 };
  s.pools[0].running[0].usage.cpu_sec = 106;
  await f.read(exec, "/h", T0 + 3000);
  assert.equal(f.cpu, 75);
  assert.equal(f.jobCpu["j-1"], 200, "6 CPU seconds in 3 s is two cores");
});

test("counters that went back give no share instead of a wrong one", async () => {
  const f = new Feed();
  let s = snap();
  await f.read(async () => ok(s), "/h", T0);
  s = snap();
  s.machine.cpu_ticks = { busy: 10, total: 20 };
  s.pools[0].running[0].usage.cpu_sec = 1;
  await f.read(async () => ok(s), "/h", T0 + 3000);
  assert.equal(f.cpu, null);
  assert.equal(f.jobCpu["j-1"], undefined);
});

test("slotq is looked for beyond PATH, and the one found is kept", async () => {
  const f = new Feed();
  const tried = [];
  const exec = async (bin) => {
    tried.push(bin);
    if (bin !== "/h/.local/bin/slotq") throw new Error("ENOENT");
    return ok(snap());
  };
  await f.read(exec, "/h", T0);
  assert.deepEqual(tried, ["slotq", "/h/.local/bin/slotq"]);
  await f.read(exec, "/h", T0 + 3000);
  assert.deepEqual(tried.slice(2), ["/h/.local/bin/slotq"]);
});

test("no slotq, a failing slotq and a foreign schema each say so", async () => {
  const f = new Feed();
  await f.read(async () => {
    throw new Error("ENOENT");
  }, "/h");
  assert.equal(model(f).state, "error");
  assert.equal(f.error.kind, "not-found");
  await f.read(async () => ({ code: 2, stdout: "", stderr: "slotq: boom\n" }), "/h");
  assert.deepEqual(f.error, { kind: "failed", detail: "slotq: boom" });
  await f.read(async () => ok({ schema: "slotq.status/v2" }), "/h");
  assert.match(f.error.detail, /unknown schema/);
  await f.read(async () => ok({ schema: "slotq.status/v10" }), "/h");
  assert.match(f.error.detail, /unknown schema/, "v10 is not v1");
});

test("the model: running first, times since start or since queued, a reason only when it is not the slots", async () => {
  const f = new Feed();
  await f.read(async () => ok(snap()), "/h", T0);
  const v = model(f, T0);
  assert.equal(v.state, "busy");
  assert.equal(headline(v), "2 running · 2 waiting");
  const [build, dflt] = v.pools;
  assert.deepEqual(
    build.rows.map((r) => [r.kind, r.who, r.time, r.mem]),
    [
      ["run", "c9-main-orch", "1:53", "3.1G"],
      ["wait", "ui-hcore-dev", "3:40", ""],
    ],
  );
  assert.equal(build.why, null, "full slots need no words");
  assert.equal(dflt.why, "memory 22% free, needs 30%");
  assert.equal(dflt.rows[0].time, "64:05");
  assert.equal(dflt.rows[0].overdue, true);
  assert.deepEqual(v.foot, { cpu: null, mem: "mem 11.2/16 GB", disk: "disk 11.5 GiB", lowDisk: false });
});

test("states: disk pause, manual pause, idle", async () => {
  const f = new Feed();
  await f.read(async () => ok(snap({ paused: { reason: "disk", detail: "x" }, machine: { ...snap().machine, disk_free_gib: 4.6 } })), "/h", T0);
  assert.equal(model(f, T0).state, "disk");
  assert.equal(model(f, T0).foot.lowDisk, true);
  await f.read(async () => ok(snap({ paused: { reason: "manual", detail: "x" } })), "/h", T0);
  assert.equal(model(f, T0).state, "paused");
  await f.read(async () => ok(snap({ pools: [{ name: "build", slots: 1, running: [], waiting: [] }] })), "/h", T0);
  assert.equal(model(f, T0).state, "idle");
  assert.equal(headline(model(f, T0)), "idle");
});

test("notifications: once per disk pause, once per late job (it opens the tab), once per config text", async () => {
  const f = new Feed();
  const disk = snap({ paused: { reason: "disk", detail: "x" }, config: { problems: ["line 4: write SLOTQ_POOL_build in capitals: SLOTQ_POOL_BUILD"] } });
  disk.machine.disk_free_gib = 4.6;
  await f.read(async () => ok(disk), "/h", T0);
  let r = alerts(model(f, T0), []);
  assert.deepEqual(
    r.posts.map((n) => n.title),
    ["slotq paused: disk", "c9-main-orch/p5 is over its time", "slotq-config has 1 problem"],
  );
  assert.match(r.posts[0].body, /4\.6 GiB free, floor is 5 GiB\. 2 jobs wait\./);
  assert.deepEqual(r.posts[1].action, { name: "pane.focus", args: { terminal: "t2" } });
  assert.equal(alerts(model(f, T0), r.seen).posts.length, 0, "nothing twice");
  // The pause ends, then comes back: it is news again.
  await f.read(async () => ok(snap()), "/h", T0);
  r = alerts(model(f, T0), r.seen);
  assert.deepEqual(r.posts, []);
  await f.read(async () => ok(disk), "/h", T0);
  assert.deepEqual(
    alerts(model(f, T0), r.seen).posts.map((n) => n.title),
    ["slotq paused: disk", "slotq-config has 1 problem"],
  );
});

test("clock and memory read as people write them", () => {
  assert.equal(clock(8000), "0:08");
  assert.equal(clock(3845000), "64:05");
  assert.equal(clock(125 * 60000), "2h05");
  assert.equal(mem(310.4), "310M");
  assert.equal(mem(3174), "3.1G");
  assert.equal(mem(undefined), "");
});

async function panel(s = snap()) {
  fake.exec = async () => ok(s);
  const cx = fakeCx();
  const p = new SlotqPanel();
  p.init({}, cx);
  await cx.settle();
  return { p, cx };
}

test("the panel lists each pool and its jobs, and the machine in one line", async () => {
  const { p } = await panel();
  const el = p.render(fakeCx());
  const text = textOf(el);
  for (const s of ["slotq", "2 running · 2 waiting", "build", "1/1", "c9-main-orch", "npm run tauri build", "ui-hcore-dev", "memory 22% free, needs 30%", "mem 11.2/16 GB", "disk 11.5 GiB"]) {
    assert.ok(text.includes(s), `missing ${s}`);
  }
  assert.equal(log.exec[0][0], "slotq");
  assert.deepEqual(log.exec[0][1], ["status", "--json"]);
});

test("a running job has a filled dot, a waiting one a ring and the word waiting", async () => {
  const { p } = await panel();
  const el = p.render(fakeCx());
  const run = byId(el, "mark-j-1")._a, wait = byId(el, "mark-j-2")._a, late = byId(el, "mark-j-3")._a;
  assert.ok(run.bg && !run.border, "running: filled");
  assert.ok(wait.border && !wait.bg, "waiting: a ring");
  assert.notEqual(late.bg, run.bg, "late: another colour");
  assert.match(textOf(byId(el, "job-j-2")), /waiting \d/);
  assert.doesNotMatch(textOf(byId(el, "job-j-1")), /waiting/);
});

test("a click on a job opens its agent's tab; a job from outside Herdr has nothing to open", async () => {
  const { p } = await panel();
  const el = p.render(fakeCx());
  byId(el, "job-j-1")._h.on_click({}, fakeCx());
  assert.deepEqual(log.run, [["pane.focus", { terminal: "t1g" }]]);
  assert.equal(byId(el, "job-j-2")._h.on_click, undefined);
});

test("cancel asks first, then runs slotq cancel", async () => {
  const { p } = await panel();
  const cx = fakeCx();
  byId(p.render(cx), "job-j-1")._h.on_hover(true, cx);
  byId(p.render(cx), "cancel-j-1")._h.on_click({}, cx);
  let el = p.render(cx);
  assert.match(textOf(byId(el, "job-j-1")), /Cancel c9-main-orch\?/);
  byId(el, "no-j-1")._h.on_click({}, cx);
  assert.equal(byId(p.render(cx), "yes-j-1"), null, "Keep goes back");
  byId(p.render(cx), "job-j-1")._h.on_hover(true, cx);
  byId(p.render(cx), "cancel-j-1")._h.on_click({}, cx);
  byId(p.render(cx), "yes-j-1")._h.on_click({}, cx);
  await cx.settle();
  assert.ok(log.exec.some(([, a]) => a[0] === "cancel" && a[1] === "j-1"));
});

test("the toggle pauses, and resumes when paused", async () => {
  const { p } = await panel();
  const cx = fakeCx();
  byId(p.render(cx), "toggle")._h.on_click({}, cx);
  await cx.settle();
  assert.ok(log.exec.some(([, a]) => a[0] === "pause"));
  const q = await panel(snap({ paused: { reason: "manual", detail: "x" } }));
  byId(q.p.render(cx), "toggle")._h.on_click({}, cx);
  await cx.settle();
  assert.ok(log.exec.some(([, a]) => a[0] === "resume"));
});

test("the panel says when slotq is missing, and posts its notifications once", async () => {
  fake.exec = async () => {
    throw new Error("ENOENT");
  };
  const cx = fakeCx();
  const p = new SlotqPanel();
  p.init({}, cx);
  await cx.settle();
  assert.match(textOf(p.render(cx)), /slotq not found/);
  assert.equal(byId(p.render(cx), "toggle"), null);

  const late = await panel();
  assert.deepEqual(log.notify.map((n) => n.title), ["c9-main-orch/p5 is over its time"]);
  late.p.c.tick(late.cx);
  await late.cx.settle();
  assert.equal(log.notify.length, 1);
});

test("the bar is one line; a click opens the queue as a popup that stays quiet", async () => {
  fake.exec = async () => ok(snap());
  const cx = fakeCx();
  const bar = new SlotqBar();
  bar.init({}, cx);
  await cx.settle();
  const el = bar.render(cx);
  const text = textOf(el);
  assert.ok(text.includes("build 1/1") && text.includes("+1") && text.includes("default 1/2"), text);
  byId(el, "open")._h.on_click({}, cx);
  assert.equal(log.overlays[0].mod, "slotq-bar");
  assert.equal(log.overlays[0].kind, "popup");
  assert.deepEqual(log.overlays[0].props, { popup: true });
  const posted = log.notify.length;

  fake.props = { popup: true, overlay: "o1" };
  fake.shared = {};
  const pcx = fakeCx();
  const pop = new SlotqBar();
  pop.init({}, pcx);
  await pcx.settle();
  assert.equal(log.notify.length, posted, "the popup copy posts nothing");
  const list = pop.render(pcx);
  assert.ok(textOf(list).includes("slotq") && textOf(list).includes("npm run tauri build"));
  byId(list, "job-j-3")._h.on_click({}, pcx);
  assert.deepEqual(log.run.at(-1), ["pane.focus", { terminal: "t2" }]);
  assert.deepEqual(log.closed, ["o1"], "jumping to the agent closes the popup");
});

test("the popup is sized in px from the rows, and a key opens it with only an overlay id", async () => {
  fake.exec = async () => ok(snap());
  const cx = fakeCx();
  const bar = new SlotqBar();
  bar.init({}, cx);
  await cx.settle();
  byId(bar.render(cx), "open")._h.on_click({}, cx);
  // 2 pools + 4 jobs = 6 rows.
  // 2 pools, 4 two-line jobs, and a line for each pool with a reason.
  const v = bar.c.v;
  const whys = v.pools.filter((p) => p.why).length;
  assert.equal(log.overlays[0].height, 122 + 2 * 44 + 4 * 48 + whys * 18);

  fake.props = { overlay: "o2" };
  const kcx = fakeCx();
  const pop = new SlotqBar();
  pop.init({}, kcx);
  await kcx.settle();
  assert.ok(textOf(pop.render(kcx)).includes("esc to close"), "mod.open shows the list, not the bar");
});

test("the popup grows with the queue and stops at 640 px", () => {
  const pool = (n) => ({ name: "p", rows: Array.from({ length: n }, () => ({})), why: null });
  assert.equal(popupHeight({ state: "idle", pools: [pool(0)] }), 226);
  assert.equal(popupHeight({ state: "busy", pools: [pool(1), pool(2)] }), 122 + 88 + 144);
  assert.equal(popupHeight({ state: "busy", pools: [pool(30)] }), 640);
});

test("the panel's focus does not close anything", async () => {
  fake.exec = async () => ok(snap());
  const cx = fakeCx();
  const panel = new SlotqPanel();
  panel.init({}, cx);
  await cx.settle();
  byId(panel.render(cx), "job-j-3")._h.on_click({}, cx);
  assert.deepEqual(log.run.at(-1), ["pane.focus", { terminal: "t2" }]);
  assert.ok(!log.closed?.length);
});
