# Review Brief & Handoff Template

Use this structure when writing reports under `$HERDR_HARNESS_HOME/reports/<ticket-id>.md` (referenced by `ticket put --status review --brief-file ...`) or handoffs under `$HERDR_HARNESS_HOME/handoffs/<agent>.md`.

---

```markdown
# <Ticket ID or Agent Name>: <Concise Title>

- **Author**: <agent-name>
- **Updated**: <YYYY-MM-DD HH:MM>
- **Status / Next Action**: <ready for review | paused | handoff>

## Background (`--brief-bg`)
- Why this change exists and what constraint or bug triggered it.

## What Changed & Where to Look (`--brief-look`)
- Summary of code, config, or docs modified.
- Key files / symbols / PR links:
  - `path/to/file.py` — brief description

## Verification & Done-Check
- Done check command: `<cmd>`
- Observed result: `<exact command output / exit code>`
- Automated review rounds: `<0..3 rounds, P1 count = 0>`

## Effort & Wait Estimate (Rule 21)
- Agent effort: `~<X>h`
- External waits: `<none | CI / dependency wait>`
- Expected user review time: `~<Y>m`

## Open Risks / Decisions / Resume Next Step
- Any remaining edge cases, or exact next command for the resuming agent.
```
