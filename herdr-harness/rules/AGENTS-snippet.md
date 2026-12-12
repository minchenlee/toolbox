# CLAUDE.md / AGENTS.md Integration Snippet

Copy this snippet into your repository's `AGENTS.md` or `CLAUDE.md` to bind workspace agents to `herdr-harness`:

```markdown
## Multi-Agent Harness Rules (`herdr-harness`)

- Follow universal rules in `${HERDR_HARNESS_HOME:-$HOME/.local/state/herdr-harness}/rules/AGENT-RULES.md`.
- If assigned `role: lead` or `role: orch` in `roles`, also follow `AGENT-RULES-ORCH.md`.
- Never call `AskUserQuestion`; escalate user decisions via `ticket ask`.
- Send peer/lead messages only through `herdr-send --from <me> --to <target> ...` (never `hc send` or `hc keys`).
- Wrap heavy builds and test runs in `slotq run --who <me> --pool build|default|light -- <cmd>`.
- Write handoff notes to `${HERDR_HARNESS_HOME:-$HOME/.local/state/herdr-harness}/handoffs/<me>.md` instead of running `/clear`.
```
