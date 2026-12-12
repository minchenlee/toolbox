# Inbox Protocol (herdr-harness)

Markdown inbox files provide durable asynchronous context alongside real-time `herdr-send` notifications.

---

## Location & Ownership
- Each registered agent owns `$HERDR_HARNESS_HOME/inbox/<agent-name>.md`.
- Only the **sender or lead** appends new task blocks; the **owning agent** marks items resolved or archives completed blocks.

## Message Format
Each inbox entry should contain a stable ID, timestamp, sender, and concise actionable body:

```markdown
## [2026-11-18 14:20] from core-api-orch — Implement webhook signature check
- Ticket: `app-feature-04`
- Repo / PR: `org/repo#147`
- Done check: `pytest tests/test_webhook.py`
- Context: HMAC-SHA256 verification missing on `/hooks/events`. See `reports/app-feature-04-spec.md`.
```

## Coordination with `herdr-send` & `herdr-receipt`
1. Write full multi-line payloads (logs, links, specs) into `$HERDR_HARNESS_HOME/inbox/<target>.md` first when content exceeds a short ping.
2. Notify the recipient via `herdr-send`:
   ```bash
   herdr-send --from core-api-orch --to app-feature-dev \
     "New task app-feature-04 in your inbox (org/repo#147). Check inbox/app-feature-dev.md."
   ```
3. `herdr-send` tags each prompt with `[msg <id> ...]`; `hooks/herdr-receipt.py` records receipt in `$HERDR_HARNESS_HOME/messages/receipts.jsonl` and prevents duplicate processing.
4. Keep active inboxes concise: move resolved items to `$HERDR_HARNESS_HOME/inbox/<agent-name>.archive.md` weekly.
