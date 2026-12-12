# State, Verification, Evidence, and Recovery

Load this reference when tracking several delegated units, selecting verification strength, defining handoff evidence, or recovering interrupted work.

## Separate subagent state from task state

A subagent may be running, idle, finished, stopped, or unavailable. None of those runtime states proves that its deliverable succeeded.

Use these task states:

- **DRAFT**: outcome or boundary is still being framed.
- **READY**: safe to execute; contract and authority are sufficient.
- **RUNNING**: an owner is executing the task.
- **BLOCKED**: progress requires a decision, dependency, or authority change.
- **SUBMITTED**: the maker has handed off an artifact and evidence.
- **VERIFYING**: an authorized lead or verifier is inspecting the submission.
- **ACCEPTED**: the contract is satisfied and the deliverable is approved.
- **REJECTED**: the submission does not satisfy the contract; correction or re-scope is required.
- **FAILED**: the task could not produce a viable submission under its current boundary.
- **CANCELLED**: the owner intentionally ended the task before acceptance.
- **STALE**: the state or evidence can no longer be trusted without recovery.

Use the exact names when a formal state record is useful. A normal successful path is:

```text
DRAFT → READY → RUNNING → SUBMITTED → VERIFYING → ACCEPTED
                                      └──────────→ REJECTED
```

A finished subagent normally moves the task to SUBMITTED, not ACCEPTED.

## Lightweight task ledger

For multi-unit, long-running, or interrupted work, keep one concise durable record:

```text
task ID | owner/lease | owned/write surfaces | state | artifact/evidence
verifier/verdict | correction or stop reason | next decision
```

Update it at meaningful state transitions, correction handoffs, ownership changes, and final closure. Avoid ceremonial updates for trivial work.

If an agent is interrupted or becomes unavailable, do not leave its task implicitly RUNNING. Preserve the last trustworthy artifact and evidence, then record SUBMITTED when a valid submission exists or classify the task as BLOCKED, CANCELLED, FAILED, or STALE with the safe next action.

## Ownership leases and recovery fan-out

A task has one active owner lease, and each verification gate has one verifier lease. Runtime silence or a wait timeout does not release a lease. Do not dispatch a replacement until the prior task has left RUNNING through a justified interruption, failure, cancellation, or stale-state decision.

Before re-routing, salvage the last trustworthy artifact, partial evidence, and decisions so the replacement does not repeat avoidable discovery. Default to one recovery re-route. Additional fan-out requires a new decision-relevant reason, an updated stop boundary, and explicit justification for why another owner is more valuable than waiting or escalating. If required verifier independence remains unavailable, keep the acceptance gate closed rather than silently downgrading it.

## Verification independence

Choose the lightest level that matches risk:

- **Level 0 — maker self-check**: suitable for trivial, reversible work with strong deterministic evidence.
- **Level 1 — fresh review pass**: review the final artifact with fresh instructions or a separated pass.
- **Level 2 — independent verifier**: provide the verifier with the contract and artifact, not the maker's conclusions.
- **Level 3 — adversarial clean verification**: use a clean environment and independently designed tests or probes.

Increase independence as reversibility decreases, blast radius grows, uncertainty rises, or security and data boundaries are involved. A maker must not be the sole acceptor of risky work.

Verification level describes independence of judgment. It does not by itself require duplicated execution. Choose a separate execution mode:

- **Artifact review**: inspect the exact submission, contract, and existing evidence without replaying execution. Use this by default when provenance is trustworthy and fresh judgment is the missing control.
- **Bounded evidence replay**: rerun only the probes that can change acceptance. Reuse an existing artifact, cache, dataset, environment, or other prepared resource when its identity matches the submission and reuse is safe.
- **Clean-room verification**: use an independently prepared environment, inputs, or probes when reproducibility is part of the contract, provenance is untrusted, contamination is plausible, or the risk justifies the extra cost.

Independence belongs to the verdict, not automatically to every build, query, simulation, render, or test. Existing evidence is reusable when it identifies the exact submission, relevant inputs and configuration, execution method, actual result, and material environment assumptions. If provenance is incomplete, replay the smallest decision-relevant evidence or move to clean-room verification; do not accept an ambiguous artifact by convenience.

Treat reusable resources as owned surfaces. One actor may write a mutable cache, build area, dataset, model state, document, or environment at a time. Do not run competing writers merely to save latency. Wait for the current owner to finish, then reuse serially if safe, or create a separate resource only when isolation changes confidence enough to justify its cost. Declare cleanup ownership for disposable resources.

The verifier brief should name the execution mode, reusable evidence and provenance, allowed writes or probes, shared-resource owner, cost or time boundary when material, and the condition that justifies widening verification.

## Evidence bundle

Ask only for evidence that affects acceptance or recovery:

```text
task ID and proposed task state
final artifact, diff, or commit identifiers
acceptance commands/probes and actual results
behavioral or interface decisions made
assumptions and unverified claims
known risks, failures, and blockers
write surfaces changed
recommended next decision
elapsed time, token or compute cost, rework, and escaped defects when useful for LEARN
```

Do not require ceremonial reporting. Evidence should be durable, reproducible where practical, and proportional to risk.

## Interruption gate

Interruption is a recovery action, not a reaction to elapsed time. Before interrupting or closing a running agent, establish at least one decision-relevant condition:

- the user explicitly requests stopping;
- a hard deadline or cost cap declared before dispatch is breached;
- a safety, authority, shared-interface, or write-boundary violation is occurring;
- the task premise or acceptance contract is invalid;
- the runtime is verified stalled or unavailable after a reasonable grace interval.

Silence, a missed estimate, or repeated `wait_agent` timeouts alone are insufficient. At a soft checkpoint, inspect state only if a decision depends on it; if the owner is still active and no hard stop is proven, preserve ownership and wait. Known active reasoning or tool work disproves stall. When interruption is justified, record the triggering evidence and preserve trustworthy artifacts before recovery or reassignment.

## Recovery

Preserve current evidence before restarting or reassigning work. Determine:

1. the last trustworthy task state;
2. which artifacts and writes exist;
3. which acceptance evidence remains valid;
4. whether ownership or shared interfaces changed;
5. whether the safest action is resume, verify, correct, re-route, fail, cancel, or escalate.

Correct the smallest faulty unit. Do not discard valid neighboring work because one delegated unit failed. Mark a task STALE when its state or evidence cannot be trusted; do not guess completion from process activity or a final message.

## Learn from coordination cost

For work with four or more child rollouts or any recovery chain, record only the decision-relevant counts: spawn attempts, recovery re-routes, timeout-only interventions, and why each additional owner created independent value. Compare same-class outcomes and cost over time; do not add telemetry ceremony to small tasks.
