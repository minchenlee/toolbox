---
name: roadmap-mode
description: Execute contract-driven multi-milestone roadmaps autonomously while honoring Hard Stops, done-checks, and decision logging.
---

# Roadmap Mode

Use **Roadmap Mode** when an initiative spans several well-scoped milestones that an agent can execute autonomously once high-level choices and boundaries are agreed up front.

## When to Activate
- Work has 2+ sequential or parallel milestones with objective shell `--done-check` commands.
- Design trade-offs can be captured up front under `## Pre-decided`, leaving clear `## Authority` and `## Hard stops`.
- An orchestrator binds the contract with `roles put <agent> --roadmap <id>`.

## Contract File Location & Schema
Contracts live under:

```text
${HERDR_HARNESS_HOME:-$HOME/.local/state/herdr-harness}/contracts/<id>.md
```

Contract filename stems (`<id>`) must match `^[a-z0-9][a-z0-9-]{0,39}$`.
Validate every contract before running it:

```bash
ticket-plan lint --file "$HERDR_HARNESS_HOME/contracts/<id>.md"
```

### Required Structure
Start from [assets/roadmap-template.md](assets/roadmap-template.md) and include:
- Valid JSON front matter (`name`, `kind: "roadmap"`, `lead`, `src`, etc.) required by `ticket-plan lint`.
- `## Milestones`: checkbox items formatted strictly as:
  `- [ ] M1 <title> — Done check: <cmd>`
  Optional inline tags:
  - `@<owner>` to assign a milestone to a specific worker
  - ` ⏸ <ticket-id>` when blocked on an open `ticket ask` decision
- `## Pre-decided`: choices locked in up front so the worker does not re-ask settled questions.
- `## Authority`: low-risk actions explicitly delegated for this roadmap.
- `## Hard stops`: irreversible or high-impact actions that MUST pause and escalate via `ticket ask`.
- `## Your actions`: user-side manual actions (if any).
- `## Out of scope`: explicit boundaries to prevent scope creep.
- `## Decision log`: pointer (`- Decision log: `plans/<id>/decisions.md``) initialized from [assets/decisions-template.md](assets/decisions-template.md).

## Execution Loop
1. **Pick next unblocked milestone**: Inspect `## Milestones` (or `ticket-plan status`). Skip `- [x]` and items carrying `⏸ <ticket-id>`.
2. **Respect boundaries**: Check `## Pre-decided`, `## Authority`, and `## Hard stops` before any irreversible step.
3. **Log architectural choices**: Record every non-trivial implementation decision in `decisions.md` with Reason and How to undo.
4. **Verify objectively**: Run the milestone's `Done check:` command (`slotq run` for heavy suites) and confirm exit 0 before checking off `- [x]`.
5. **Escalate blockers cleanly**: If blocked on a Hard Stop or missing choice, open `ticket ask`, annotate the milestone with ` ⏸ <ticket-id>`, and move to any unblocked parallel milestone or wait cleanly.

## Automation Behavior (`herdr-watch`)
- While an agent is bound with `--roadmap <id>` and has unblocked milestones (`- [ ]` without `⏸`), `herdr-watch` nudges idle panes every 5 minutes (at most twice) and notifies the `parent` orchestrator if still stalled.
- Once all milestones reach `- [x]` or every remaining item is marked `⏸ <ticket-id>`, nudging stops automatically.
