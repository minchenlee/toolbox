# Brief Templates

Use only the sections that reduce ambiguity or bound authority. A brief is a specification, not an implementation script.

## Coherent maker package

```markdown
# Outcome
<Observable end state and why it matters.>

## Behavioral contract
<Required behavior, preserved behavior, and compatibility expectations.>

## Authority and boundaries
- Own: <bounded product/code surface and local technical decisions>
- Do not change: <excluded surfaces, policy, public contracts>
- Shared interfaces: <current contract and accountable owner, if relevant>
- Delegation: <default depth 1; any explicitly granted child authority>

## Hard constraints and non-goals
- <Safety, product, environment, or delivery constraint>
- <Explicit exclusion>

## Soft checkpoints and hard stops
- Soft checkpoint: <optional review point; reaching it triggers reassessment, not cancellation>
- Hard stop: <explicit deadline, cost cap, or safety condition; omit when none>
- Resource budget: <include only when material and label it soft or hard>
- Observation: wait for events; do not require routine status reports.

## Acceptance evidence
- <Tests, lint/build, reproducible probe, artifact, or citation>
- <Risk-proportional verification required after submission>
- <For multi-surface work, map every required behavior or surface to objective evidence.>

## Stop and escalate when
- The premise is invalid or required authority is missing.
- A semantic or product-policy decision is required.
- A shared interface or another owner's write boundary must change.
- An irreversible or sensitive action is necessary.
- An explicitly agreed hard stop is breached.
- A missed expected window alone is not a stop condition.

## Handoff
Submit the final artifact/diff, evidence, decisions, assumptions, uncertainties,
and blockers. Propose SUBMITTED; do not self-accept risky work.
```

The maker owns local reconnaissance, design, implementation, tests, debugging, and correction. Add prescribed steps only when their order is part of safety or correctness.

## Investigator

```markdown
# Question
<One decision-relevant question or hypothesis.>

## Boundary
Read-only unless a disposable probe is explicitly allowed. Do not implement the eventual fix.

## Useful starting context
<Only the likely files, logs, sources, or constraints; do not script the search.>

## Evidence standard
Separate observed facts from inference. Cite files, commands, artifacts, or sources.

## Stop condition
Stop when the evidence answers the routing question. If required evidence is unavailable or untrustworthy, submit the strongest bounded finding and mark the task BLOCKED or STALE rather than widening the investigation.

## Handoff
Finding; confidence; strongest evidence; implications for routing; recommendation:
execute directly / delegate one package / decompose / re-scope / escalate.
```

## Independent verifier

```markdown
# Verification contract
Evaluate <artifact/diff> against <task contract>.

## Independence
Use the contract and artifact as primary inputs. Do not inherit the maker's conclusions or test design when stronger independence is required.

## Evidence packet
Provide the exact artifact, commit, or diff; the behavioral contract; the risk focus; and existing evidence. Avoid replaying full task history unless it changes the verification decision.

## Verification mode and resource boundary
- Mode: artifact review / bounded evidence replay / clean-room verification.
- Reusable evidence or artifacts: <exact identity, provenance, and location>.
- Allowed execution and writes: <none, named probes, or clean environment>.
- Shared resources: <current owner and when reuse is safe>; serialize mutable access.
- Escalate before creating a new expensive environment or widening the evidence plan unless the brief already budgets it.

## Reviewer lease and recovery
One verifier owns this gate while the task is RUNNING. Soft checkpoints and wait timeouts do not release the lease. Declare any hard deadline or cost cap before dispatch. Re-route only after the interruption gate is satisfied and evidence is preserved; allow one recovery re-route by default rather than creating a replacement chain.

## Risk focus
<Correctness, compatibility, security, migration, rollback, performance, or other failure modes.>

## Verdict
ACCEPT / REJECT / CONCERNS, with reproducible evidence and the smallest useful correction boundary.
Do not modify production work unless explicitly authorized as a separate maker role.

For a bounded correction, re-check the failed concern, changed delta, and adjacent risk. Reopen the full review only if the premise, interface, or blast radius changed.
```

## Bounded correction

```markdown
# Correction
The submitted work failed this evidence: <specific failure>.

Preserve the original outcome and ownership. Correct only <bounded concern>, rerun <affected evidence>, and report any reason the original premise or interface must change.

Do not broaden the task or rewrite unrelated working code.
```

## Recovery

```markdown
# Recover <task>

Preserve evidence first. Determine the task state independently from the subagent/process state. Inspect the last durable artifact, known writes, evidence, and blocker.

Classify the safest next action: resume, request bounded correction, re-route,
verify a submitted artifact, mark stale/failed, or escalate. State what would be
lost or invalidated by restarting.
```
