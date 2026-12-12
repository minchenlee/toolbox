---
{
  "name": "Example Roadmap Contract",
  "kind": "roadmap",
  "lead": "main-orch",
  "src": [
    "path:plans/example/decisions.md"
  ]
}
---

# Roadmap: Example Feature Initiative

## Milestones
- [ ] M1 Scaffold core configuration and parser — Done check: `python3 -B -m unittest tests/test_core.py`
- [ ] M2 Wire CLI integration and offline checks @worker-dev — Done check: `./verify.sh`
- [ ] M3 External credential rotation ⏸ example-ask-01 — Done check: `python3 -B -m unittest tests/test_auth.py`

## Pre-decided
- Keep all harness state under `$HERDR_HARNESS_HOME` with zero hardcoded home paths.
- Use existing Python standard library primitives where possible to minimize runtime dependencies.

## Authority
- Refactor internal helper modules and add automated unit tests.
- Push feature branches and update internal design docs in the repository.

## Hard stops
- Publishing packages, pushing directly to `main`, or pushing git tags.
- Changing billing configuration, credentials, or external access permissions.
- Expanding contract scope beyond the milestones listed above.

## Your actions
- Review and approve the final PR once `M1` and `M2` report verified completion.

## Out of scope
- Backwards-incompatible changes to legacy deployments outside this repository.

## Decision log
- Decision log: `plans/example/decisions.md`
