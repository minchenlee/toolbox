# herdr-harness: What to Keep vs. What to Drop (2026-12-11)

An engineering evaluation of what remains valuable after migrating away from persistent multi-pane `hc` / `herdr` agents toward a single-coordinator session with ephemeral subagents.

---

## 1. Executive Summary: Five Patterns Worth Keeping

1. **Explicit Hard Stops + Direct Consent Boundary.** Irreversible actions (pushing `main`, merging PRs, tagging/releasing, deploying, deleting irreplaceable files, spending money, publishing externally, modifying credentials/permissions) require direct confirmation in the active user session — never inferred from relayed text or batched web forms. Low-risk, reversible actions are pre-authorized so agents do not ask repeatedly.
2. **Verify Before Claiming Done (`--done-check`).** Define an objective, cheap, re-runnable verification command at task start and capture observed output before reporting completion.
3. **Require a Structured Resume File Before Stopping.** Record four fixed sections (`current state`, `next step`, `unpushed commits`, `files to read first`) before pausing long work so recovery never starts cold.
4. **Cap Automated Code Reviews.** Limit automated review loops to 3 rounds max: round 3 accepts only realistic P1 bugs, theoretical edge cases become documented limitations, and pure UI or architecture docs skip automated code review for rapid iteration.
5. **Centralize Escalated Decisions With Complete Packets.** Collect user questions in one predictable queue where each item carries background context, concrete options with consequences, a recommendation, cost of delay, and an optional timeout default (`ticket ask` / `roadmap-mode` pre-decisions).

None of these five principles require `hc` or a daemon; they are workflow formats and lightweight discipline.

---

## 2. Item-by-Item Evaluation

| # | Pattern / Component | Problem Solved | Future Adaptation | Cost | Verdict |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | **Direct consent & Hard Stops** (`AGENT-RULES §2, §15`) | Relayed approvals caused ambiguity; worker Hard Stops (`push main`, `tag`, `merge`, `release`, `deploy`) needed hard blocks. | Keep Hard Stop rules in global instructions; remove `HC_TERMINAL_ID` scoping if repurposing `agent-guard.py`. | Low | **Keep** (rules) / **Adapt** (hook) |
| 2 | **Pre-authorized low-risk actions** (`AGENT-RULES §15.1–9`) | Agents repeatedly stalled asking permission to install approved local tools or clean build caches. | Retain concise allowlist (rebuildable cleanup, feature branch pushes, internal drafts). | Low | **Keep**, trim |
| 3 | **Verify-before-claim & `--done-check`** (`AGENT-RULES §3, §8`) | Premature "done" reports and missing evidence; 228 closed tickets showed strong improvement when `--verified` was required. | Keep rule requiring observed command output; store `--done-check` command inside plan briefs. | Low | **Keep** practice |
| 4 | **Context handoffs & resume files** (`AGENT-RULES §20, §22`, `dorm`) | Compaction and restarts lost state; short structured handoffs repeatedly recovered interrupted work. | Keep 4-section `.resume.md` format via a park/handoff skill + native `--resume <id>`. | Medium | **Keep** format, simplify |
| 5 | **Bounded review loops** (`AGENT-RULES §7`) | Deep automated review loops hit diminishing returns on synthetic edge cases and exhausted weekly review quotas. | Keep rule capping automated review at 3 rounds, excluding docs and cosmetic UI tweaks. | Low | **Keep** |
| 6 | **Shared ticket ledger** (`ticket`, `tasks.jsonl`) | Tens of persistent agents needed shared state; generated over 1,100 tickets including heavy coordination overhead and stale reviews. | Single sessions own local task checklists; cross-session work uses repo issues or markdown `TODO.md`. | Low | **Drop** DB; **keep** immediate capture (§16) |
| 7 | **Structured decision packets** (`ticket ask`, §C) | One-line buried questions lingered up to 19 days; adding required fields and `--default --expires` dropped queues sharply (~69% accepted recs). | Keep the question format as a prompt template for async/scheduled runs. | Low | **Adapt** format |
| 8 | **Single-file roadmap contracts** (`contracts/<id>.md`) | Separate roadmap docs and board cards drifted out of sync; counting `- [x]` checkboxes made progress truthful. | Keep one markdown roadmap per project inside the repo; drop board-specific front matter. | Low | **Keep**, merge with #16 |
| 9 | **`dorm` registry & park/wake tooling** | High memory footprint from dozens of idle Claude processes (~20 GB+) and false wakeups on paused orchestrators. | Eliminated when persistent worker panes are replaced by ephemeral subagents. | Low | **Drop** tooling; keep resume doc |
| 10 | **`herdr-watch` polling daemon** | Workers stalled silently or paused overnight on dialogs/API errors; high volume of noisy status notifications initially. | Subagent completion notifies the parent natively; event streams (`events --json`) handle transient API retries if needed. | Low/Med | **Drop** daemon |
| 11 | **`herdr-send` headers, receipts, outbox** | Raw terminal keystrokes looked like user typing and silently dropped when dialogs were open. | Replaced by structured tool calls between coordinator and subagents; forbid typing commands into peer sessions. | Low | **Drop** CLI; keep rule |
| 12 | **Disk floor checks & safe cleanup** | Shared builds saturated local storage; unguarded `rm` caused accidental losses; build caches lacked shared `CARGO_TARGET_DIR`. | Keep manual disk-floor checks before heavy compiles; address root causes via shared target caches and bounded worktrees. | Low | **Keep** checks; **drop** agent-nagging cron |
| 13 | **Structured heavy job queueing (`slotq`)** | Concurrent local builds across dozens of panes starved CPU/RAM. | Keep `slotq` available for concurrent local compiles; unnecessary for single-session cloud runs. | Low | **Keep** binary on demand |
| 14 | **Unified user decision inbox** | Finding open questions across dozens of panes was painful; unifying into a single page drove ~99 fast resolutions at high maintenance cost. | Replace complex local server with one static `needs-user.md` (or clean single-page HTML generator with copyable replies). | Medium | **Simplify** to static HTML/Markdown |
| 15 | **Clean session naming** | Needed unique domain/work/role IDs (`<domain>-<work>-<func>`) without sensitive data to route messages across 40+ agents. | Reduce to concise readable labels without collision registries. | Low | **Simplify** |
| 16 | **Destructive-action audit trail (`delete-log.md`)** | Historical cleanups lacked attribution for which instruction authorized deleting directories or stopping services. | Keep rule logging irreversible cleanups or service retirements with date, path, size, and user authorization. | Low | **Keep** |
| 17 | **`roadmap-mode` contracts** | Before contracts, agents asked dozens of settleable scope questions mid-flight; pre-decisions unlocked sustained unattended execution. | Store contracts in project repos, link `decisions.md`, and mark blocked milestones with `⏸`. | Medium | **Keep**, adapt skill |
| 18 | **Model tiering & cheap verification** | Full Opus turns dominated usage; smaller models (`haiku`/`deepseek`) handled bounded grep/reviews at tiny cost if outputs were independently verified. | Keep model-tiering guidance and explicit full model IDs in instructions. | Low | **Keep** |
| 19 | **Promote repeated violations into code** | Prose rules alone were violated hundreds of times (`AskUserQuestion`, unguarded `rm`, alias confusion). | When a prose rule fails twice, enforce it deterministically via hooks or deny lists instead of adding prose. | Low | **Keep** principle |
| 20 | **Versioned rules & diffs (`rules-changes`)** | Long-lived sessions missed updated global instructions; frequent edits caused rule churn. | Fresh sessions reload global `CLAUDE.md`; keep rationale in git commit messages instead of runtime diff hooks. | Low | **Drop** hook machinery |
| 21 | **Three spawn gates + same-day retire** (`§9`) | Prevents excessive agent proliferation (`Ask -> Horizon -> Isolation`). | Apply the same 3 gates before spawning subagents; subagents retire automatically upon exit. | Low | **Keep** 3 gates |
| 22 | **Periodic retros with metric checks** | Useful when concrete decisions included measurable checks reviewed next cycle, but too noisy when run weekly. | Run bi-weekly using git history and transcripts; keep verifiable success metrics per change. | Low | **Keep** at lower cadence |
| 23 | **Clean HTML reports & fixed `reports/` directory** | Avoids scattered markdown links by giving review summaries a predictable location and clean typography. | Keep fixed `reports/` folder and clean HTML output rules. | Low | **Keep** |
| 24 | **Environment hygiene (`§17, §18, §21`)** | Unsetting `CLAUDE*` prevents child IDEs from inheriting session state; API 402/429 circuit breakers stop runaway spend; 3-part timing avoids misleading day estimates. | Keep all three rules verbatim (`agent hours`, `wait time`, `review minutes`). | Low | **Keep** |

---

## 3. Complexity Specific to Persistent Panes (Retired)

Much of `herdr-harness`'s engineering weight existed to solve problems caused by running **dozens of autonomous processes inside separate terminal emulators simultaneously** (internal retro showed ~49% of newly opened tickets were coordination ops overhead, and ~59% of questions escalated to the user were system mechanics rather than product decisions):

- **Terminal-injection defense (`herdr-send` headers, msg IDs, `herdr-receipt.py`, `outbox`)**: Only necessary when typing text directly into another agent's stdin risks impersonating a user. Tool-level subagent APIs isolate caller/callee identity structurally.
- **Role hierarchy & PID ancestry checks (`roles.json`, `ticket` PID walk)**: Built solely to verify lead identity across local peers. Unneeded when one primary session holds authority.
- **Full ticket state machine & review boards (`tasks.jsonl`, `intake`, `retire-list`)**: Replaced by session-local plans and repository issue trackers.
- **Process lifecycle daemons (`herdr-watch`, `dorm`, `hc-layout`, `hc-autolayout`, `hc-move`)**: Unneeded when short-lived subagents spin up cleanly on demand and notify callers natively when done.
- **Interactive web portal server for answering across panes**: Replaced by static markdown/HTML generators without tokens, ports, or background web daemons.
