# Agent Rules Appendix (herdr-harness)

Detailed mechanics referenced from [AGENT-RULES.md](./AGENT-RULES.md) and [AGENT-RULES-ORCH.md](./AGENT-RULES-ORCH.md).

---

## §17 Clean Subprocess Environment for GUI & IDE Launches
Child processes started inside a Claude Code terminal inherit `CLAUDECODE`, `CLAUDE_CODE_CHILD_SESSION`, and `CLAUDE_PID`. Desktop apps, test harnesses, and editors launched with those variables may misidentify themselves as nested Claude sessions. Always clear them:

```bash
env -u CLAUDECODE -u CLAUDE_CODE_CHILD_SESSION -u CLAUDE_PID <command> [args...]
```

## §18 Paid API Circuit Breakers
Any script or worker making metered external API calls must:
1. Enforce a per-run and daily budget/request ceiling from configuration before looping.
2. Halt immediately on HTTP `402` (Payment Required) or `429` (Rate Limit / Quota Exhausted) instead of spinning in tight retries.
3. Deduplicate previously processed or permanently invalid inputs in a durable checkpoint file so interrupted runs never repay for identical inputs.

## §A `herdr-watch` Notification & Delivery Semantics
- **10-minute deduplication**: Identical pending events to the same agent are deduplicated over a 10-minute window.
- **Active user-turn protection**: Checks `messages/last-input.jsonl`; if the user is actively interacting or has an unacknowledged direct turn, automated injections hold rather than interrupting.
- **Dormancy & retirement filtering**: Agents parked via `dorm park` or marked retired in `roles` never receive automated pings.
- **Codex transient capacity recovery**: Automatically issues continue guidance when a Codex worker pauses solely on transient capacity limits.
- **Single `hc-move` notice**: Emits at most one layout relocation notice per window move.
- **Never issues `/clear`**: Watch loops inject reminders and handoff nudges cleanly without resetting session history.
- **Roadmap nudge throttling**: In `roadmap-mode`, sends at most 2 idle nudges (5 minutes apart) for unblocked milestones before escalating once to the parent orchestrator.

## §B `slotq` Resource Pools
`slotq` coordinates heavy commands across shared workstation resources:
- `build`: concurrency `1` (full builds, Rust/C++ compiles, heavy bundlers).
- `default`: concurrency `<= 2` (standard integration suites, container tasks).
- `light`: concurrency `1` (medium background indexing/linting).
- **Disk safety floor**: refuses or defers heavy jobs if free disk drops below 5 GiB.

## §C `ticket ask` Flag Reference
Required and optional flags enforced by `ticket`:
- `--to <recipient>` — target decision owner (typically `user` or lead agent)
- `--question "<summary>"` — single clear question
- `--context "<what happened>"` — concise factual background
- `--why "<why decision needed>"` — impact and trade-off explanation
- `--options "A=action -> consequence; B=action -> consequence"` — at least 2 concrete choices (accepts `->` or `→`)
- `--rec "<A|B>"` — recommended choice
- `--rec-why "<rationale>"` — concise justification for recommendation
- `--default "<choice>"` — optional fallback choice applied on expiry
- `--expires "<duration>"` — optional TTL (e.g., `24h`) after which `--default` applies
- `--urgent` — set only for safety risks or immediate critical blockers

## §D Non-Intrusive GUI Capture Rules
- Prefer headless browser modes (`--headless`), virtual displays, or offscreen render targets for automated UI verification.
- Never synthesize foreground window activation just to take screenshots unless manually debugging focus behavior.
- Store generated visual diffs cleanly under temporary test directories or `$HERDR_HARNESS_HOME/reports/`.

## §E Historical Execution Timing Percentiles
Reference expectations for multi-agent work cycles (implementation + test + automated review + lead sign-off):
- **Median (p50)**: ~3 hours end-to-end
- **75th percentile (p75)**: ~16 hours (including overnight async cycles)
- **90th percentile (p90)**: ~4 days for multi-milestone features with external dependencies
