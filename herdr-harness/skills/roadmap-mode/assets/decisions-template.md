# Decision Log

Record non-trivial implementation choices made autonomously during roadmap execution.

| Date | Question | Choice | Reason | How to undo |
| :--- | :--- | :--- | :--- | :--- |
| 2026-12-11 | State storage layout | Per-agent markdown + JSONL under `$HERDR_HARNESS_HOME` | Human-inspectable without external DB daemon | Swap storage adapter behind config helper |
