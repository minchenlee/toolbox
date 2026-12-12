# slotq

Heavy commands take turns on a machine shared by coding agents.

Several agents on one laptop all start `cargo build`, `npm test` or `xcodebuild` at once. The machine swaps, the
disk fills, and every build gets slower. slotq puts those commands in one line per machine:

    slotq run -- cargo test --workspace

The command waits for a free slot, then runs unchanged. Its output and exit status pass through.

- **Any agent, any orchestrator.** The interface is a CLI and exit codes. Claude Code, Codex, Cursor, Amp,
  herdr or a shell script can use it. A skill and an AGENTS.md snippet are included.
- **No daemon.** State is a few files. Slots are `flock` locks, so a job that crashes or is killed frees its
  slot at once.
- **Disk first.** When free disk drops below a floor, no new job starts.
- **Gentle ramp-up.** The first job of a pool starts when a slot is free. A second or later job also needs free
  memory, a load below the core count, and some time since the last job started.
- **Never kills.** Running jobs go on. Too long a job is only marked `overdue` in `status`.

## Install

Needs a Rust toolchain, 1.77 or newer (install with [rustup](https://rustup.rs)). From the root of a clone of this
repo (see the [toolbox README](../README.md#get-a-tool)):

```sh
cd slotq
./install.sh                  # builds release binary -> ~/.local/bin and creates default slotq-config
./install.sh --with-skill     # also installs the slotq skill into ~/.claude/skills/
./install.sh --with-herdr-mods # also installs the slotq and slotq-bar Herdr mods
```

If you pass `--state-dir DIR`, also set `SLOTQ_DIR=DIR` in your shell profile, or slotq will look in the default
folder and not find that config.

Or build directly with Cargo:

    cargo install --path .

One binary, macOS and Linux. If you install manually without `./install.sh`, set the limits once for the whole machine (see [Settings](#settings)):

    mkdir -p ~/.local/state/slotq
    cat > ~/.local/state/slotq/slotq-config <<'CONF'
    SLOTQ_POOL_BUILD=1
    SLOTQ_POOL_DEFAULT=2
    SLOTQ_POOL_LIGHT=1
    CONF
    slotq config    # each limit, its value, and where it came from

## Commands

| Command | What it does |
|---|---|
| `slotq run [--pool P] [--who NAME] [--timeout SEC] [--on-timeout fail\|run] [--max MIN] -- cmd...` | Wait for a slot, run the command, return its exit status |
| `slotq submit [--pool P] [--who NAME] [--max MIN] -- cmd...` | Queue the command in the background and print its id at once |
| `slotq wait <id> [--timeout SEC]` | Wait for a submitted job; print its exit status and last 20 lines of output |
| `slotq cancel <id>` | Take a job out of the line, or send SIGTERM to the running command |
| `slotq status [--json] [--watch]` | Who runs, who waits and why |
| `slotq pause` / `slotq resume` | Stop or restart new jobs; running jobs go on |

`submit` and `wait` are for agents whose shell tool times out after 30–120 seconds. Submit once, then call
`wait --timeout 60` until it returns 0.

### Exit codes

| Code | `run` | `wait` |
|---|---|---|
| 0 | the command's own status passes through | the job finished (its status is printed) |
| 1 | — | the job's worker died, or no such job |
| 2 | usage error | usage error |
| 3 | — | not finished yet |
| 75 | gave up waiting (`--timeout`) | — |
| 126 / 127 | the command could not start / was not found | — |
| 128+n | the command was killed by signal n | — |

## When a job starts

A job starts when all of these hold:

1. slotq is not paused (`slotq pause`).
2. Free disk at `SLOTQ_DISK_PATH` is at least `SLOTQ_MIN_DISK_GB`.
3. The job is first in line among the jobs that fit in the free slots of its pool (first come, first served).
4. For the second or later running job of the pool only:
   - free memory is at least `SLOTQ_MIN_FREE_PCT` %,
   - the 1-minute load is below `SLOTQ_LOAD_FRAC` × cores,
   - the pool's newest job started at least `SLOTQ_SETTLE_SEC` ago.

Rule 4 never blocks the first job, so a pool can always make progress.

## Settings

### Machine-wide limits: `slotq-config`

Every caller of one queue must use the same limits. If one agent's shell says 3 slots and another's says 1, the
pool runs with whichever caller came last. So the limits live in one file, `$SLOTQ_DIR/slotq-config`
(by default `~/.local/state/slotq/slotq-config`), next to the queue itself:

    # slotq-config: KEY=VALUE lines; blank lines, comments and `export` are allowed
    SLOTQ_POOL_BUILD=1
    SLOTQ_POOL_DEFAULT=2
    SLOTQ_MIN_DISK_GB=10

A key in the file wins over the same environment variable. A key the file does not set comes from the
environment, then the default; that is how tests and CI set limits per run without a file. Lines slotq cannot
use (a typo, a per-call key, a value that is not a number) are skipped, and shown by `slotq config`,
`slotq status`, and on stderr by `run` and `submit`. `slotq config` prints every limit with its source
(`file`, `env` or `default`) and exits 1 if the file has problems.

| Key | Default | Meaning |
|---|---|---|
| `SLOTQ_POOL_<NAME>` | `default`: 3, others: 1 | slots in pool `<name>` (pool names use a-z, 0-9 and `_`) |
| `SLOTQ_MIN_DISK_GB` | 5 | free disk below this stops new jobs |
| `SLOTQ_DISK_PATH` | `$HOME` | where free disk is measured (`~/` is expanded) |
| `SLOTQ_MIN_FREE_PCT` | 30 | free memory needed for a 2nd+ job |
| `SLOTQ_LOAD_FRAC` | 0.9 | load limit for a 2nd+ job, as a fraction of cores |
| `SLOTQ_SETTLE_SEC` | 60 | time after a start before the pool's next job starts |

### Per call: environment variables

| Variable | Default | Meaning |
|---|---|---|
| `SLOTQ_WHO` | current folder name | name shown in `status` (`--who` wins) |
| `SLOTQ_POOL` | `default` | pool when `--pool` is not given |
| `SLOTQ_ON_TIMEOUT` | `fail` | `run` runs the command without a slot after `--timeout` |
| `SLOTQ_DIR` | `$XDG_STATE_HOME/slotq` or `~/.local/state/slotq` | state directory |
| `SLOTQ_NO_SKIP_CI` | unset | when `CI` is set, slotq runs commands at once unless this is set |

Inside a job slotq sets `SLOTQ_HELD` and `SLOTQ_JOB`. A nested `slotq run` sees `SLOTQ_HELD` and runs at
once, so a build script that calls slotq again does not deadlock. The same holds for a job submitted from
inside a job of the same pool.

`slotq cancel` on a submitted job signals its whole process group, so a shell's children stop too. One limit:
if the `slotq run` process itself is killed with SIGKILL, its slot is freed at once, but the command it started
keeps running outside the queue.

## Choosing pools

Pools are just names; slotq does not know what a build is. What worked on our machine (about 30 agents and
sub-agents, 600+ jobs in two days):

| Pool | Slots | Put here |
|---|---|---|
| `build` | 1 | compiling and packaging that eats memory: `cargo build`, `xcodebuild`, `tauri build`, `npm run build` |
| `default` | 2 | tests and checks: `cargo test`, `npm test`, `npm run check`, `node --test`, e2e, `npm ci` |
| `light` | 1 | under ~3 minutes: incremental check, one test file, lint |

Lessons from that run:

- **Do not send tests to `build`.** When the rule said "not sure? use build", 76% of jobs went to the 1-slot
  `build` pool, and some waited 15 minutes while `default` sat empty. Say plainly which commands go where.
- **Name the caller.** `--who` is what `status` and `history.jsonl` show. Use a name you can trace back, and
  give sub-agents a path under their parent's name, such as `--who web-orch/tests`. Short names like `p5` or
  `mc` cannot be traced after the fact.
- **Leave `--timeout` off** unless giving up is what you want. A job that gives up waiting exits 75 and its
  command never runs; a 1-second timeout gives up whenever the pool is busy. If your shell times out, use
  `submit` and `wait` instead.

## For dashboards: `status --json`

`slotq status --json` is the stable interface for programs (dashboards and status bars read it). Schema `slotq.status/v1`: fields
may be added; renaming or removing one means v2.

```json
{
  "schema": "slotq.status/v1",
  "time": "2026-10-30T09:40:00Z",
  "paused": null,
  "machine": { "cores": 8, "load1": 6.2, "mem_free_pct": 34, "mem_total_gib": 16.0, "mem_used_gib": 11.2,
               "cpu_ticks": { "busy": 17934246, "total": 67691702 }, "disk_free_gib": 16.0, "disk_path": "/home/user" },
  "limits": { "min_disk_gb": 5, "min_free_pct": 30, "load_frac": 0.9, "settle_sec": 60 },
  "config": { "path": "/home/user/.local/state/slotq/slotq-config", "exists": true, "problems": [] },
  "pools": [
    {
      "name": "default", "slots": 3,
      "running": [
        { "id": "j-7f3a01c2", "slot": 0, "who": "api-dev", "cmd": "cargo build --release", "cwd": "/home/user/api",
          "pid": 81234, "terminal": "t1g", "queued": "2026-10-30T09:31:00Z", "started": "2026-10-30T09:31:02Z",
          "overdue": false, "usage": { "procs": 6, "mem_mib": 2310.4, "cpu_sec": 412.7 } }
      ],
      "waiting": [
        { "id": "j-7f3a01c3", "pos": 1, "who": "ui-dev", "cmd": "npm test", "cwd": "/home/user/app", "pid": 81240, "terminal": null,
          "since": "2026-10-30T09:38:10Z", "blocked_by": "settle", "why": "the newest job in this pool started under 60s ago; waiting to see its load (SLOTQ_SETTLE_SEC)" }
      ]
    }
  ]
}
```

`paused` is `null`, or `{ "reason": "manual" | "disk", "detail": "..." }`. `blocked_by` is one of `paused`,
`disk`, `slots`, `memory`, `load`, `settle`, or `null` when the job is about to start.

**CPU and memory.** slotq is not a daemon, so one reading cannot say how busy the CPU is. It gives counters and
you take the difference between two readings:

- Machine CPU % = Δ`cpu_ticks.busy` / Δ`cpu_ticks.total` × 100 (all cores together; skip the pair if a counter
  went back).
- Job CPU % = Δ`usage.cpu_sec` / seconds between the readings × 100 (one busy core is 100).

`status --watch --json` does this for you: from its second line on, `machine.cpu_pct` and `usage.cpu_pct` are
there. `usage` sums the job's whole process tree (slotq, the command and its children); it is `null` when the
process is gone. `mem_mib` is the memory Activity Monitor shows on macOS (it counts compressed memory) and RSS on
Linux. `mem_used_gib` is app + wired + compressed memory on macOS, `MemTotal - MemAvailable` on Linux.

`terminal` is the caller's herdr-core terminal (`HC_TERMINAL_ID`), or `null` outside Herdr, so a UI can open the
agent's tab (`pane.focus {terminal}` in a Herdr app mod).

Every job adds one JSON line to `$SLOTQ_DIR/history.jsonl` when it ends or gives up waiting (wait time, run time, exit status, `terminal`, and `outcome`: `ran`, `timeout`, `timeout_ran`, `cancelled`, or `direct` for a nested or CI job that skipped the queue), for tuning slots and
limits.

## In the Herdr app

`herdr/mods/` holds two [Herdr app](https://herdr.dev) mods. They only show `slotq status --json` and run the
slotq CLI for actions; the queue works the same without them. Install one or both:

```sh
cp -R herdr/mods/slotq herdr/mods/slotq-bar ~/.config/herdr-app/mods/
```

- `slotq`: a panel on the right. Each pool, its running and waiting jobs, memory and CPU per job, and the
  machine's CPU, memory and disk at the bottom.
- `slotq-bar`: one line at the bottom (`build 1/1 +2 · default 2/2 · cpu 62%`); a click opens the same list as a
  popup; a click on a job there closes it.

The mods do not place themselves (`"place": "none"`): Herdr docks a new mod by wrapping the layout's root, and
that drops the root's `"titlebar": "none"`. Put them in a layout of your own, with ids a key can toggle. In the
layout's top row, next to the main column:

```json
{ "id": "slotq", "type": "block", "content": { "mod": "slotq" }, "size": { "px": 320 }, "min": 260, "max": 480 }
```

At the bottom of the main column (hidden until you toggle it):

```json
{ "id": "slotq-bar", "type": "block", "content": { "mod": "slotq-bar" }, "size": { "px": 26 }, "hidden": true }
```

Keys in `~/.config/herdr-app/keys.json` (use your layout's name; Herdr's own layouts are read-only, so clone one
first with `herdr-app do layout.clone '{"name":"main","as":"my-layout"}'`):

```json
"global": { "cmd-shift-s": "mod.open:slotq-bar" },
"layout:my-layout": { "cmd-alt-s": "layout.toggle:slotq", "cmd-alt-b": "layout.toggle:slotq-bar" }
```

`cmd-shift-s` opens the queue as a popup in any layout, no layout change needed; press it again or Esc to close.

A click on a job opens the agent's tab (jobs started inside Herdr record `HC_TERMINAL_ID`). Hover a job for ×
to cancel it; it asks first. The pause button runs `slotq pause` / `slotq resume`. Notifications: the queue
paused for disk, a job past its `--max`, and problems in `slotq-config`, each once.

The mods run programs: `slotq status --json` every 3 s, and `slotq pause|resume|cancel` when you click. They
look for slotq on PATH, then in `~/.local/bin`, `~/.cargo/bin`, `/opt/homebrew/bin` and `/usr/local/bin`.
Remove them by deleting the two folders.

Tests: `cd herdr && npm test`. `core.js`, `view.js` and `control.js` are copies of `herdr/shared/`; edit
those and run `npm run sync`.

## For agents

- `skills/slotq/SKILL.md`: a skill any skill-aware agent can load.
- `examples/AGENTS.md`: a snippet for a project's AGENTS.md or CLAUDE.md.

## Not in slotq

No daemon, no MCP server, no agent hooks, no killing of long jobs, no cgroups, no priorities, no cloud runners,
no notifications, no disk cleanup, no GUI. Each of these either ties slotq to one agent or one OS, or belongs in
another tool.

## License

MIT

