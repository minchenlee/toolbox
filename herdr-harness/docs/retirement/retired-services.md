# Retired Background Services Postmortem (2026-12-11)

Summary of the five local background services (`launchd` daemons) stopped on **2026-12-11** when moving from local multi-pane orchestration to single-coordinator sessions.

---

## 1. Key Findings

1. **Services retired**: (S1) unified web decision portal, (S2) read-only learning dashboard, (S3) static operational status page, (S4) scheduled disk-space monitor/notifier, and (S5) mobile pane companion proxy.
2. **Root cause of retirement**: Their primary consumers and data producers (`hc` panes, orchestrator agents, `roles.json`, and `herdr-send`) were shut down.
3. **Highest-value concept vs. highest-cost surface**: The unified decision portal resolved ~99 queued user decisions by removing the need to hunt across terminal windows, yet carried the heaviest maintenance burden (over 9,000 lines of test code, local web server security surface, build stalls under heavy compile load, and Tailscale pairing complexity).
4. **Core operational lessons**:
   - Give the user **one** consolidated triage entry point for pending questions.
   - Derive progress automatically from files (`- [x]` counts) rather than manual status edits.
   - Keep dashboards read-only or static HTML generators whenever possible; avoid unnecessary local stateful servers.
   - Cap automated code review loops at 3 rounds and inspect UI changes directly.

---

## 2. Retired Service Summary

| Service | Purpose | Active Span | Why Stopped | Portability Without `hc` |
| :--- | :--- | :--- | :--- | :--- |
| **Web Decision Portal** | Local web UI (+ mobile PWA over tailnet) showing all workstreams, pending questions, and direct message box | Nov 2026 – Dec 2026 | Data fed from `tasks.jsonl`, `hc ls`, `roles.json`, and `herdr-send`; useless once `hc` stopped | Replace with static HTML generator reading a single `needs-user.md` file |
| **Learning Dashboard** | Read-only local web viewer rendering study markdown archives, review maps, and flashcards (`127.0.0.1`) | Nov 2026 – Dec 2026 | Main viewer did not depend on `herdr`, though v3 agent-chat integration stalled on `herdr-send` removal | Viewer works standalone without persistent agent panes |
| **Static Ops Dashboard** | Cron script regenerating a single local read-only HTML file every 30m (status, disk, file hygiene) | Nov 2026 – Dec 2026 | Disk card relied on time-series output produced by the scheduled `disk-guard` job | Pattern ("generator -> static HTML") requires zero ports, tokens, or daemon state |
| **Disk-Guard Alert Job** | Periodic check testing free space threshold (`5 GiB`) and paging owning orchestrators with >300 MB build caches | Oct 2026 – Dec 2026 | Targeted notification was built around persistent orchestrators and `herdr-send` | Run manual pre-build floor checks and `slotq` disk guards instead |
| **Mobile Pane Proxy** | Tailnet-only (`Funnel` refused) HTTP companion for viewing pane output, approving, and replying from mobile | Nov 2026 – Dec 2026 | Displayed live `hc` terminal agents; retired along with `hc` | Replaced by native remote/cloud session clients |

---

## 3. Shared Engineering Lessons

1. **Daemon maintenance costs exceed initial feature cost.** Adding localhost HTTP servers multiplies surface area across auth tokens, CORS/XSS, symlink escapes, slow rebuild stalls (median 16s rebuild blocking requests under Rust compile load), and tailnet exposure rules.
2. **Generate static HTML before building servers.** Static file regeneration proved far cheaper, safer, and completely immune to port/auth/daemon bugs; keep actions as copyable CLI commands rather than unauthenticated web buttons.
3. **Never confuse background process spawns under `launchd`.** Backgrounded subshells inside scheduled jobs get reaped cleanly by OS process-group cleanup unless detached properly; track explicit completion logs.
4. **Enforce review loop caps early.** Rapid UI and dashboard development slowed severely under unbounded multi-round automated code review; hard-capping reviews at 3 rounds (and skipping docs/pure-UI tweaks) kept velocity high without sacrificing P1 reliability.
5. **Put every tool in version control.** Prototype scripts left outside git drifted across backup folders; standardizing `toolbox/` packaging ensures reproducible installs and offline verification.
