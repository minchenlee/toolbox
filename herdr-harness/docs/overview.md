# `herdr-harness` Visual Overview

> **Project status:** `herdr-harness` was retired on **2026-12-11** as its original author moved to single-coordinator session workflows. This repository preserves the clean, open-source scripts, hooks, skills, rules, and operational lessons for reference or standalone installation alongside `hc` / `herdr`.

![herdr-harness architecture diagram](./architecture.svg)

---

## End-to-End Lifecycle

![End-to-end lifecycle: lead orchestrator dispatches to a worker pane, which acks, runs build and review gates, writes state, and can park in dorm.json](./lifecycle.svg)

## Decision, Hook & Compaction Loops

![Hook loops: agent-guard.py denies or allows tool calls, herdr-receipt.py blocks replayed messages, ctx-handoff.py saves and re-injects a handoff on compaction](./hook-loops.svg)

## Core Ideas That Outlived `herdr`

Even without `hc` or `herdr`, five workflow patterns from this system carry cleanly into any multi-agent or AI coding setup (detailed in [retirement/keep-or-drop.md](./retirement/keep-or-drop.md)):

1. **Deterministic Hard Stops & Direct Consent:** Enforce irreversible boundaries (pushing `main`, publishing, spending money, deleting data, auth changes) with hooks rather than prose alone, and treat direct user session input differently from relayed agent text.
2. **Evidence Before Completion Claims:** Attach cheap, repeatable shell `--done-check` commands upfront and verify outputs directly before closing work.
3. **Mandatory Resume State Before Parking:** Write a structured handoff (`status`, `next step`, `unpushed commits`, `files to read first`) before pausing long-running tasks.
4. **Capped Review Loops:** Limit automated review passes to at most 3 rounds, stopping early on zero P1 findings.
5. **Structured Escalation Over Free-Form Prompts:** Force every user question (`ticket ask`) to bundle context, concrete options with consequences, a recommendation, cost of delay, and optional timeout defaults.
