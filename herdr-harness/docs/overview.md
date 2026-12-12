# `herdr-harness` Visual Overview

> **Project status:** `herdr-harness` was retired on **2026-12-11** as its original author moved to single-coordinator session workflows. This repository preserves the clean, open-source scripts, hooks, skills, rules, and operational lessons for reference or standalone installation alongside `hc` / `herdr`.

![herdr-harness architecture diagram](./architecture.svg)

---

## End-to-End Lifecycle

```mermaid
flowchart LR
    U["User / Decision Queue"] -->|"tasks & ticket ask"| L["Lead Orchestrator"]
    L -->|"1. hc run + roles put"| W["Worker Pane"]
    L -->|"2. herdr-send (msg ID)"| W
    W -->|"3. herdr-receipt ack"| S[("$HERDR_HARNESS_HOME\nState & Logs")]
    W -->|"4. slotq run & codex exec"| V["Build & Review Gates"]
    V -->|"5. --done-check + brief"| S
    S -->|"6. herdr-watch poll"| L
    W -.->|"park: resume.md"| D["dorm.json"]
    D -.->|"wake: claude --resume"| W
```

## Decision, Hook & Compaction Loops

```mermaid
flowchart TD
    T["Tool Call / Prompt in Pane"] --> G{"agent-guard.py\n(PreToolUse)"}
    G -->|"AskUserQuestion / bad codex / alias / worker hard stop"| X["Deny & Log to coord/agent-guard/log.jsonl"]
    G -->|"Allowed"| E["Execute Command or Prompt"]

    M["[msg id] Input"] --> R{"herdr-receipt.py\n(UserPromptSubmit)"}
    R -->|"Duplicate ID"| XD["Block Replay"]
    R -->|"First Delivery"| OK["Write messages/receipts.jsonl"]

    C["Context Near Limit (PreCompact)"] --> H["ctx-handoff.py"]
    H -->|"Save 6-section handoff"| F["handoffs/<agent>.md"]
    F -->|"Inject on SessionStart compact"| W2["Fresh Context Window (<24h)"]
```

## Core Ideas That Outlived `herdr`

Even without `hc` or `herdr`, five workflow patterns from this system carry cleanly into any multi-agent or AI coding setup (detailed in [retirement/keep-or-drop.md](./retirement/keep-or-drop.md)):

1. **Deterministic Hard Stops & Direct Consent:** Enforce irreversible boundaries (pushing `main`, publishing, spending money, deleting data, auth changes) with hooks rather than prose alone, and treat direct user session input differently from relayed agent text.
2. **Evidence Before Completion Claims:** Attach cheap, repeatable shell `--done-check` commands upfront and verify outputs directly before closing work.
3. **Mandatory Resume State Before Parking:** Write a structured handoff (`status`, `next step`, `unpushed commits`, `files to read first`) before pausing long-running tasks.
4. **Capped Review Loops:** Limit automated review passes to at most 3 rounds, stopping early on zero P1 findings.
5. **Structured Escalation Over Free-Form Prompts:** Force every user question (`ticket ask`) to bundle context, concrete options with consequences, a recommendation, cost of delay, and optional timeout defaults.
