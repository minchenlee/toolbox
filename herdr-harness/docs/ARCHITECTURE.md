# `herdr-harness` Architecture (AGENT-RULES v43, Retired 2026-12-11)

> **Status note:** This architecture reflects the system at retirement on **2026-12-11**, preserved in clean open-source form under `toolbox/herdr-harness/`. Live execution requires external `hc` (`herdr-core`) and `herdr` binaries; offline verification runs via `./verify.sh`.

For visual flows, see [overview.md](./overview.md), [architecture.svg](./architecture.svg), or open the standalone interactive summary [architecture.html](./architecture.html).

---

## 1. System Overview

```text
User ──(Herdr UI / terminal pane / decision queue)──▶ Lead Orchestrator (lead-orch)
                                                         │ hc run (worker), roles put, hc-layout
                                                         ▼
                                                      Worker ──herdr-send──▶ Lead (parent in roles.json)
                                                         │ ticket put (state/evidence), slotq run
                                                         ▼
                                      $HERDR_HARNESS_HOME (tasks, messages, handoffs, roles.json...)
                                                         ▲
     launchd: herdr-watch (stall/dialog/API recovery + roadmap nudges), hc-autolayout (layout sync)
     hooks:   agent-guard (hard stops), herdr-receipt (acks), rules-check (rule diffs), ctx-handoff (resume)
```

- **Two terminal backends**: Older `herdr` panes (`HERDR_PANE_ID`) and `hc` / `herdr-core` panes (`HC_TERMINAL_ID`). Both are supported by the CLIs; `HC_TERMINAL_ID` takes precedence because `hc` processes launched from a `herdr` pane can inherit stale `HERDR_*` variables.
- **File-backed state**: Every coordination artifact lives under `$HERDR_HARNESS_HOME` (default `$XDG_STATE_HOME/herdr-harness` or `~/.local/state/herdr-harness`, configured via `$HERDR_HARNESS_HOME/config.json`) using append-only JSONL logs and plain Markdown files.
- **External dependencies**: `hc` (`herdr-core`), `herdr` CLI/app, Claude Code (`claude`), and optional `codex`, `gh`, and sibling `../slotq`.

---

## 2. Packaged Components

### `bin/` (11 CLIs)

| Command | Purpose |
| :--- | :--- |
| `herdr-send` | Deliver messages to `hc` or `herdr` agents with header `[msg <id> · from … · kind …]` and record `messages/sent.jsonl`. Falls back to `outbox/<target>.md` + desktop notice when offline or blocked in a modal dialog. `--strict` distinguishes delivered (`0`), queued (`3`), outbox (`2`), and usage errors (`1`). |
| `herdr-watch` | Background daemon (`launchd`). Notifies parent orchestrators when a worker stalls or opens a blocking dialog, retries transient Codex/API pauses within limits, nudges idle `roadmap` agents every 5 minutes (at most twice), and records read receipts while skipping parked `dorm` agents. |
| `dorm` | Park and wake long-lived agents. `park` validates a fresh `handoffs/<name>.resume.md`, saves `argv` + session ID to `dorm.json`, and terminates the pane. `wake` resumes with `claude --resume <session>`. `candidates` lists idle agents waiting only on user decisions. |
| `hc-layout` | Assign `hc` terminals into Herdr spaces and tabs (`herdr.space`, `herdr.tab`) with locked layout updates. |
| `hc-autolayout` | Periodic layout pass attaching newly spawned workers (with `role` or `parent` labels) to their domain spaces. |
| `hc-move` | Migrate idle `herdr` Claude panes over to `hc` terminals while preserving session history. |
| `roles` | Read/write the agent registry `roles.json` (`role`, `parent`, `roadmap`, `brief`) with checksummed append logs in `roles.jsonl`. |
| `ticket` | Append-only task & decision ledger (`tasks/tasks.jsonl`) generating `board.next.json` and `needs-user.md`. Supports `put`, `ask`, `answer`, `answered`, `donecheck`, `ls`, `decisions`, `daily`, and `health`. Enforces `--done-check`, structured review briefs, and lead-only `--verified` completion. |
| `ticket-plan` | Lint and inspect `contracts/<id>.md` roadmap files, updating milestone checkboxes and owners. |
| `intake` | Record how user messages routed through a decision portal were handled (`intake/intake.jsonl`). |
| `retire-list` | Read-only finder reporting worker panes whose tickets have all closed so leads can retire them promptly. |

### `hooks/` (5 Python Hooks + Config Templates)

| Hook | Event | Behavior (active only under `HC_TERMINAL_ID` / `HERDR_PANE_ID`) |
| :--- | :--- | :--- |
| `agent-guard.py` | `PreToolUse` | Blocks `AskUserQuestion`, unclosed `codex exec` stdin, short `--model` aliases, and worker Hard Stops (`push main`, `git tag`, `gh release`, `gh pr merge`, `publish`, `deploy`). Logs `rm -r`, raw `hc send`/`hc keys`, and non-lead `hc run` to `coord/agent-guard/log.jsonl`. |
| `herdr-receipt.py` | `UserPromptSubmit` | Extracts `[msg <id>` headers into `messages/receipts.jsonl`, blocks duplicate delivery of the same message ID, validates `from USER via` relay headers, and logs direct user turns to `messages/last-input.jsonl`. |
| `rules-check-hook.py` | `SessionStart` | Records compaction events in `messages/compact.jsonl` (so `herdr-watch` avoids false stall alerts) and runs `rules-changes.py`. |
| `rules-changes.py` | Helper | Compares `version: N` in `rules/AGENT-RULES.md` against `rules-seen/<agent>.txt` and prints unseen `- vN ...` entries from `AGENT-RULES-CHANGELOG.md`. |
| `ctx-handoff.py` | `Stop`, `PostToolUse`, `PreCompact`, `SessionStart` | Tracks context size (`ctx.jsonl`), generates a mechanical 6-section handoff under `handoffs/<name>.md` before compaction (preserving fresh agent-written handoffs within 60 minutes), and injects handoffs (<24h) on `compact`/`clear`. |

Templates: `hooks/settings-hooks.template.json` and `hooks/ctx-handoff.config.example.json`.

### `skills/` (3 Skills)

| Skill | Purpose |
| :--- | :--- |
| `herdr` | Safe CLI control patterns for `hc` and `herdr` panes, tabs, workspaces, and remote machines. |
| `roadmap-mode` | Contract-driven milestone execution (`contracts/<id>.md`, `decisions.md`, `ticket-plan lint`, `⏸ <ticket-id>` blocks). |
| `ai-team-pm` | Lead/coordinator routing rules for single-turn read-only subagents (`AGENT-RULES §9` keeps long-lived workers on `hc`). |

### `rules/`, `launchd/`, `lib/`, and Companion Packages

- `rules/`: `AGENT-RULES.md` (`version: 43`), `AGENT-RULES-ORCH.md`, `AGENT-RULES-APPENDIX.md`, `AGENT-RULES-CHANGELOG.md`, `INBOX-PROTOCOL.md`, `AGENTS-snippet.md`, `brief-template.md`.
- `launchd/`: `herdr-watch.plist.tmpl`, `hc-autolayout.plist.tmpl` (rendered by `install.sh`).
- `lib/`: `harness_config.py` (config resolution for paths, binaries, timezone, socket path) and `hc_rpc.py` (Unix socket RPC helpers).
- Companion package `../slotq`: standalone Rust resource-pool scheduler (`build`, `default`, `light`, disk floor guard).

---

## 3. Core Workflows

### 3.1 Spawn -> Dispatch -> Receipt -> Review -> Retire

1. Lead checks 3 spawn gates (`AGENT-RULES-ORCH §9`) and checks `hc ls --json` + `dorm ls` for name collisions.
2. Start persistent worker:
   ```bash
   hc run --bg --name app-api-dev --cwd /path/to/repo --outlive-parent \
     --label role=dev --label parent=main-orch -- claude -n app-api-dev --model claude-sonnet-4-6
   ```
3. Register & place: `roles put app-api-dev --role dev --parent main-orch`, then `hc-layout app-api-dev`.
4. Dispatch work via `herdr-send --from main-orch --to app-api-dev "<brief>"` (attaches `[msg <id> ...]`).
5. On prompt submit, `herdr-receipt.py` logs receipt to `messages/receipts.jsonl`.
6. Worker marks progress (`ticket put <id> --status in_progress`), runs heavy builds under `slotq run --who app-api-dev --pool build -- <cmd>`, and reviews code with `codex exec < /dev/null` (max 3 rounds, stop at 0 P1s).
7. Worker submits for review (`ticket put <id> --status review --brief-bg ... --brief-look ... --brief-file ...`), automatically running `--done-check`. Lead re-verifies and closes with `--status done --verified`.
8. Retire cleanly (`retire-list`, write handoff, `hc kill`, `roles retire app-api-dev`) or park (`dorm park`).

### 3.2 `ticket` & Structured Decisions (`ticket ask`)

- All state mutations append to `tasks/tasks.jsonl` and regenerate `board.next.json` and `needs-user.md`.
- `ticket ask` enforces structured decision packets (`--context`, `--why`, `--options "A=... -> ...; B=..."`, `--rec`, `--rec-why`, plus optional `--default` / `--expires`).
- Hard Stops (push `main`, releases, spending money, credentials, destructive deletes, direction changes) always require direct confirmation in the user's session.

### 3.3 `dorm` Park & Wake

1. Agent writes four resume sections (`status`, `next step`, `unpushed commits`, `files to read first`) to `handoffs/<name>.resume.md`.
2. `dorm park <name> --why "<reason>"` verifies a recent non-empty resume file, records `dorm.json`, and stops the pane. Parked agents are ignored by `herdr-watch`.
3. `dorm wake <name>` restarts with `claude --resume <session-id>`, prompting the agent to inspect `resume.md` first.

### 3.4 Context Handoffs (`ctx-handoff.py`)

- Avoid manual `/clear` mid-task; rely on automatic compaction or context limits.
- On `PreCompact`, `ctx-handoff.py` ensures a valid `handoffs/<name>.md` exists (preferring agent-authored files <60 minutes old).
- On `SessionStart` (`compact` / `clear`), fresh handoffs (<24h) are injected automatically into the resumed context.

---

## 4. State Directory Layout (`$HERDR_HARNESS_HOME`)

Configured via `$HERDR_HARNESS_HOME/config.json` (where `$HERDR_HARNESS_HOME` defaults to `$XDG_STATE_HOME/herdr-harness` or `~/.local/state/herdr-harness`):

| Path | Contents |
| :--- | :--- |
| `roles.json`, `roles.jsonl` | Agent ownership, parent relationships, roadmap bindings, and audit log |
| `dorm.json` | Parked worker records (`argv`, `session`, reason) |
| `tasks/` | `tasks.jsonl`, `board.next.json`, `needs-user.md` |
| `contracts/` | `roadmap-mode` milestone contracts (`<id>.md`) |
| `handoffs/` | Compaction handoffs (`<name>.md`) and dorm resumes (`<name>.resume.md`) |
| `messages/` | `sent.jsonl`, `receipts.jsonl`, `from-user.jsonl`, `compact.jsonl`, `last-input.jsonl`, `watch.jsonl` |
| `outbox/`, `inbox/` | Offline delivery fallback (`<target>.md`) and async markdown inboxes |
| `coord/` | Guard audit logs (`coord/agent-guard/log.jsonl`), layout locks |
| `reports/` | Verified review reports linked from `--brief-file` |
| `rules-seen/`, `intake/` | Per-agent seen rule version counters and decision-intake logs |

---

## 5. Installation & Verification

```bash
cd toolbox/herdr-harness
./install.sh --dry-run                                     # inspect target paths
./install.sh                                               # install CLIs, hooks, rules, skills, and init config.json
$EDITOR ~/.local/state/herdr-harness/config.json           # optional customization
./verify.sh                                                # syntax checks, JSON/plist validation, unit tests
```

See [README.md](../README.md) for installer flags (`--bin-dir`, `--data-dir`, `--state-dir`, `--claude-dir`, `--with-launchd`, `--uninstall`).

---

## 6. Mapping to Modern Session Multiplexers (e.g., Rex / tmux)

`herdr-harness` was retired when single-coordinator workflows replaced permanent worker panes. Here is how core primitives map to general terminal multiplexers such as Rex or tmux:

| `herdr` / `hc` Primitive | Multiplexer Equivalent (e.g., Rex) | Remarks |
| :--- | :--- | :--- |
| `hc run --bg --name N --cwd DIR` | `rex run -c DIR --label N --focus=false --json -- claude …` | Subagents often replace long-lived workers |
| `hc-layout` | `rex split` / `rex move` | Handled natively by workspace/tab layout |
| `hc ls --json` / `hc read` / `hc get` | `rex ls --json` / `rex capture` / `rex block call process` | Built-in pane inspection |
| `herdr-watch` events | `rex events --json` | Built-in subagent completion callbacks eliminate polling |
| `herdr-send` headers & receipts | Ephemeral Subagent / Agent tool calls | Multiplexer `send` simulates raw typing — preserve anti-impersonation rules |
| `dorm` + `resume.md` | Handoff skill + `claude --resume <id>` | Resume file format remains directly transferable |
