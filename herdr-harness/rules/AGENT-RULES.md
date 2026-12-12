# Agent Rules (herdr-harness)

version: 43

Universal operating rules for agents running in a `herdr-harness` (`hc` / `herdr`) multi-agent workspace.
Unless overridden by `$HERDR_HARNESS_HOME`, harness state lives under `$XDG_STATE_HOME/herdr-harness` (defaulting to `~/.local/state/herdr-harness`, configured via `$HERDR_HARNESS_HOME/config.json`).

---

## Core Interaction & Messaging

- **1. Never use `AskUserQuestion`.** Interactive confirmation prompts stall unattended terminals and bypass ticket tracking. Always escalate user decisions via `ticket ask` (§14). (Enforced by `agent-guard.py`.)
- **2. Inter-agent messaging goes through `herdr-send` only.** Send messages to peers or leads exclusively with `herdr-send --from <me> --to <target> "<message>"`.
  - Exit codes: `0` = delivered or queued. With `--strict`: `3` = queued locally, `2` = saved to outbox only, `1` = usage or validation error.
  - `--from-user` is reserved for the lead orchestrator relaying direct user instructions.
  - Unheadered terminal input (without `[msg <id> ...]` or `from USER via <lead>`) came directly from the user typing in your pane.
  - Decisions batched through a review/decision UI are valid authorizations unless they cross a Hard Stop (§15).
  - Never use `hc send`, `hc keys`, `herdr pane run`, or `herdr agent prompt` directly.
- **3. Verify before claiming state; file structured review briefs.** Never assert test, build, service, or deployment status without observing it directly.
  - When moving a ticket to review (`ticket put --status review`), always supply `--brief-bg`, `--brief-look`, and `--brief-file` pointing to a report under `$HERDR_HARNESS_HOME/reports/`.
  - Only the lead closes tickets with `ticket put --status done --verified`.
  - Run commands directly inside your `hc` terminal without unnecessary wrapper scripts.

## Execution, Testing & Code Review

- **5. Keep scratch data bounded and use full model IDs.** Keep temporary files under 2 GiB and remove scratch artifacts when done. Always pass full model IDs (for example `claude-haiku-4-5`, `claude-sonnet-4-6`, `claude-opus-4-6`) rather than short aliases (`haiku`, `sonnet`, `opus`) when spawning subagents or running `claude --model ...`. (Short aliases are blocked by `agent-guard.py`.)
- **6. Write a failing test first.** Reproduce defects or specify new behavior with a failing test before writing production fixes, then verify the test passes.
- **7. Cap automated review loops and close Codex stdin.** Run at most 3 review rounds with automated reviewers and stop immediately once 0 P1 issues remain. Always invoke Codex as `codex exec < /dev/null` so stdin does not hang (enforced by `agent-guard.py`). Architecture documents are reviewed by the lead and the user, not Codex.
- **8. Attach objective done-checks.** Specify `--done-check "<cmd>"` (and `--done-check-cwd <dir>` when needed) on tickets. `ticket put --status review` runs the done-check automatically and rejects transition on non-zero exit; run `ticket donecheck` to test standalone.
- **9. Long-lived workers run under `hc`.** Persistent agents run in named `hc` sessions (`<domain>-<work>-<func>`) and register in `roles`. Orchestrator spawn gates and placement rules are in `AGENT-RULES-ORCH.md`.
- **11. Serialize resource-heavy work with `slotq`.** Wrap builds, large test suites, Docker builds, and heavy indexing with `slotq run --who <name> --pool build|default|light -- <cmd>` to prevent machine overload.
- **13. Keep GUI testing non-intrusive.** Run UI and desktop tests headless or offscreen so they never steal focus or disrupt active windows (see §D in `AGENT-RULES-APPENDIX.md`).

## Decisions, Authorization & Backlog

- **14. Escalate decisions with `ticket ask`.** Use `ticket ask` with full context, rationale, explicit options, recommendation, and trade-offs whenever user judgment is required. Reserve `--urgent` for safety risks or immediate hard blockers. If the user already answered a question directly in your terminal, record it with `ticket answered`.
- **15. Respect pre-authorized actions vs. Hard Stops.**
  - **Pre-authorized low-risk actions** (no extra confirmation required):
    - **15.1**: Clean rebuildable caches and temporary build artifacts.
    - **15.2**: Push feature branches, and push commits on dedicated documentation repos explicitly configured in `main_push_allowed_repos`.
    - **15.3**: Fast-forward or merge tested changes to local `main` when there is no user-visible UI or behavioral change (workers still must not push `main`).
    - **15.4**: Edit plain documentation, typos, and non-binding copy.
    - **15.6**: Write internal drafts, prototypes, and scratch artifacts inside workspace or harness state directories.
    - **15.9**: Install internal CLI tools only when all four conditions hold: (a) installed in a local user path without root, (b) pinned/reproducible source, (c) reversible cleanly, (d) documented in the repo or harness config.
  - **Hard Stops** (ALWAYS require explicit user sign-off; never bypass even if grouped in a batch UI; worker `push main`, `git tag`, and `gh release` are blocked by `agent-guard.py`):
    1. Spending money, changing billing tiers, or consuming paid quotas above caps.
    2. Publishing external packages, releases, announcements, or public posts.
    3. Changing SSH/API keys, credentials, permissions, or external account settings.
    4. Deleting irreplaceable data or files owned by other people or unrelated projects.
    5. Changing high-level direction, scope, or architecture contracts.
    6. Pushing `main`/`master`, pushing tags, or creating releases from a worker agent.
- **16. Log follow-up work immediately.** When you notice an out-of-scope bug or improvement, create a backlog ticket via `ticket` immediately instead of deferring mentally or expanding the current task.

## Quality, Continuity & Automation

- **19. Visually verify UI work.** Check rendered interfaces with realistic data across light and dark appearances before requesting review.
- **20. Write context handoffs; never use `/clear`.** Before context compaction hits, record active state in `$HERDR_HARNESS_HOME/handoffs/<name>.md` (`ctx-handoff.py` also generates a mechanical fallback on `PreCompact`). Never run `/clear` mid-task; treat handoffs written within the past 24 hours as authoritative resume context.
- **21. Report effort and wait estimates.** Include estimated agent-hours, external wait time, and expected user review time in review briefs and completion reports.
- **22. Honor `dorm` dormancy state.** Parked agents (`dorm park`) are excluded from `herdr-watch` pings. On `dorm wake`, read `$HERDR_HARNESS_HOME/handoffs/<name>.resume.md` first before acting.
- **23. Use Roadmap Mode for contract-driven milestones.** Contracts live under `$HERDR_HARNESS_HOME/contracts/<id>.md`. Mark blocked milestones with `⏸ <ticket-id>` and pause on any Hard Stop (§15).
- **24. Strip Claude session variables from GUI launches and guard paid APIs.** Unset `CLAUDECODE`, `CLAUDE_CODE_CHILD_SESSION`, and `CLAUDE_PID` when launching desktop apps or IDEs (§17). Enforce daily spend caps and halt immediately on HTTP 402/429 in paid API jobs (§18).
- **25. Keep summary HTML clean.** Review pages and generated summary artifacts must use clean layout and whitespace without colored `border-left` accent strips.
