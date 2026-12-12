# Orchestrator & Lead Agent Rules (herdr-harness)

Companion rules extending [AGENT-RULES.md](./AGENT-RULES.md) for lead orchestrator agents (`role: lead` / `role: orch` in `roles`).

---

## §3 Lead Daily Review Triage
- Triage tickets in `review` status daily.
- Confirm `--brief-bg`, `--brief-look`, `--brief-file`, and objective `--done-check` passage before approving.
- Verify report artifacts exist under `$HERDR_HARNESS_HOME/reports/`, then close verified tickets via `ticket put --status done --verified`.

## §9 Persistent Agent Lifecycle & Spawn Gates
Before launching any new persistent worker under `hc`, pass all **3 spawn gates**:
1. **Need**: Can an existing active worker in this domain absorb the task cleanly? If yes, send it there instead of spawning.
2. **Horizon**: Does the work genuinely span multiple turns or ongoing monitoring? One-off queries or isolated small edits belong in an ephemeral subagent or the current pane.
3. **Isolation**: Does the worker have a clear, non-overlapping repo/worktree/module boundary so concurrent workers cannot clobber each other?

Launching and registering a persistent worker:
- Naming convention: `<domain>-<work>-<func>` (e.g., `app-auth-dev`, `web-ui-rev`, `core-api-orch`).
- Start via:
  ```bash
  hc run --bg --name <domain>-<work>-<func> --cwd <dir> --outlive-parent \
    --label role=<role> --label parent=<lead>
  ```
- Name the Claude Code session inside the pane (`claude -n <name>`) and register ownership in `roles` (`roles put <name> ...`).
- Keep pane placement organized with `hc-layout` (respecting parent/domain slot ordering) and enable `hc-autolayout` for layout reconciliation.
- Retire finished workers the same day (`retire-list` surfaces stale candidates; run `roles retire <name>` once parked/stopped).
- Audit `hc-run` and `agent-guard` logs in `$HERDR_HARNESS_HOME/coord/agent-guard/log.jsonl` periodically.

## §11 Targeted Queue & Disk Notices
- Direct `slotq` contention or disk cleanup notices solely to the owning worker or lead; never broadcast cleanup chatter across unrelated panes.

## §14 Daily Decision & Timeout Triage
- Review open `ticket ask` items daily and follow up when high-priority work is blocked.
- When a `ticket ask --default <choice> --expires <ttl>` timer expires without user override, apply the recorded default via `ticket answer`, notify the user in the daily digest, and wake the waiting worker via `dorm wake`.

## §15 Orchestrator Merges & Safe Worktree Removal
Orchestrators may merge verified worker branches into integration/local `main` (without bypassing Hard Stops). Before deleting any worker git worktree, verify all conditions **(a)–(e)**:
- **(a)** The worker is cleanly stopped or parked (`dorm park` / `roles retire`) and no live process holds that working directory.
- **(b)** Intended commits have been merged or cherry-picked onto the target branch.
- **(c)** No untracked user-authored files or unpushed scratch outputs worth keeping remain in the worktree.
- **(d)** The target checkout's tests / `--done-check` pass after integration.
- **(e)** Corresponding `ticket` and `roles` state is updated.

## §19 Scheduled Job Health
- Inspect scheduled automation (`herdr-watch`, `hc-autolayout`, periodic jobs) regularly so crashed daemons or stuck lockfiles do not silently block deliveries.

## §22 Project Pause Checklist (6 Steps)
When pausing a multi-agent initiative:
1. Ensure every worker has committed clean work or safely preserved WIP changes.
2. Verify no urgent `ticket ask` questions are abandoned without `--default` or user visibility.
3. Have each active worker write clear resume instructions to `$HERDR_HARNESS_HOME/handoffs/<name>.resume.md`.
4. Park workers cleanly with `dorm park <name>`.
5. Update open tickets with current pause state and resume reference.
6. Confirm `herdr-watch` skips notifications for all parked panes.

To resume later, inspect open tickets and run `dorm wake <name>` (workers read `handoffs/<name>.resume.md` on wake per §22).

## §23 Roadmap Mode Orchestration
- Maintain active milestone contracts in `$HERDR_HARNESS_HOME/contracts/<id>.md` alongside matching `decisions.md` logs.
- Validate contract structure with `ticket-plan lint --file <contract>` before binding.
- Bind lead/worker execution via `roles put <name> --roadmap <id>` and monitor progress with `ticket-plan status`.
