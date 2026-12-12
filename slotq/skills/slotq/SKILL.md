---
name: slotq
description: Queue heavy commands (full builds, full test suites, e2e, packaging, npm ci, cargo build, xcodebuild) on a machine shared with other agents. Use before running any command that takes over ~1 minute or a lot of memory, or when the project's AGENTS.md says the machine is shared.
---

Run heavy commands through `slotq`. It waits for a free slot and enough disk, memory and CPU, then runs the
command unchanged and returns its exit status.

1. Your shell can wait several minutes:

       slotq run --who "$AGENT_NAME" -- cargo test --workspace

2. Your shell times out quickly: submit, then wait in steps.

       id=$(slotq submit --who "$AGENT_NAME" -- npm run build)
       slotq wait "$id" --timeout 60   # 0: finished (prints the command's exit status and last lines); 3: not yet

   Call `wait` again after 3. Stop a submitted job with `slotq cancel "$id"`.

3. Pick the pool by what the command does. If the project's AGENTS.md names pools, follow it. Otherwise:

   - `--pool build`: compiling and packaging only (`cargo build`, `xcodebuild`, `npm run build`).
   - default pool (no `--pool`): tests and checks (`cargo test`, `npm test`, `npm run check`, e2e, `npm ci`).
   - `--pool light`: under ~3 minutes (lint, one test file), so it does not wait behind builds.

   Do not send tests to `build` "to be safe": `build` usually has one slot, and everyone waits.

       slotq run --pool light -- npx eslint src/

4. See who runs, who waits and why:

       slotq status

5. Disk is low: slotq stops new jobs. Free space, or tell the user. Do not go around the queue.

Rules:

- Do not poll in a tight loop. `wait --timeout 60` already waits.
- Do not run a heavy command without slotq to skip the line.
- Exit 75 means you gave up waiting. It does not mean the command failed.
- Do not pass `--timeout` unless you really want to give up; the command does not run then. Use `submit` and
  `wait` when your shell times out.
- `--who` is how people find you in `slotq status` and the history. Use your agent name; a sub-agent uses
  `<parent>/<task>`, such as `web-orch/tests`, not a bare `p5`.
- Inside a slotq job, nested `slotq run` calls run at once (no deadlock).
