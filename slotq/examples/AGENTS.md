## Heavy commands

This machine is shared by several agents. Run builds, full test suites, e2e and packaging through slotq
(or `slotq submit -- <command>` and then `slotq wait <id> --timeout 60` if your shell times out):

- compiling and packaging: `slotq run --who <your name> --pool build -- <command>`
- tests and checks (`cargo test`, `npm test`, e2e): `slotq run --who <your name> -- <command>`
- under ~3 minutes (lint, one test file): `slotq run --who <your name> --pool light -- <command>`

Sub-agents use `--who <parent>/<task>`. Leave `--timeout` off. `slotq status` shows the queue. Do not skip it.
