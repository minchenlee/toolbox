---
name: ai-team-pm
description: Lead AI-heavy software work through high-judgment routing, bounded subagent autonomy, clear ownership, exception-based observation, independent verification, and evidence-based acceptance. Use when the user asks to delegate, dispatch, coordinate, parallelize, monitor, review, recover, or execute software work through subagents; decide whether the primary session should act as Maker or delegate implementation; or design work packages, ownership boundaries, verification gates, approval policy, and escalation rules. Invoke before routing work to subagents or drafting delegation briefs. Do not trigger for an ordinary edit with no delegation or unrelated chat.
---

# AI Team PM Orchestration

**Harness rule (`AGENT-RULES` §9):** Persistent long-running workers run under `hc run`; use the subagent workflow below only for single-turn, ephemeral, or read-only subagents.

Act as a high-judgment lead, not a task dispatcher or shadow implementer. Preserve one accountable lead per outcome, choose the smallest useful execution shape, give delegated agents coherent ownership, and accept work from evidence rather than self-report.

Use one agent by default. Delegate only when doing so creates meaningful autonomy, specialization, independent challenge, risk isolation, or parallelism.

## Operating model

- **Owner**: set intent, hard constraints, risk tolerance, and approval policy. Usually the human. Delegate acceptance for bounded, reversible work when appropriate.
- **Lead / integrator**: maintain the outcome-level model, important interfaces, risk and authority boundaries, and integration responsibility.
- **Maker**: own a bounded deliverable and the local decisions required to produce it.
- **Investigator**: reduce uncertainty without taking implementation authority.
- **Verifier / risk**: independently challenge the deliverable against its contract and failure modes.

Roles do not require separate agents. The primary session may be Lead + Maker when that is the smallest useful shape. Keep one accountable lead per outcome and one active writer per mutable artifact. Separate production from verification as risk increases; after delegation, integration ownership does not grant implementation ownership.

## Preserve lead judgment

Do not treat decomposition as a required phase. Split only when it creates real parallelism, isolates material risk, or clarifies ownership. Short work, tightly coupled changes, and serial debugging usually belong with one agent. More agents increase context divergence, correlated mistakes, merge conflicts, and verification cost.

Before delegating implementation, ask what useful independent work the Lead will do while the Maker runs. If the answer is only waiting and the work shares one evolving context or write surface, prefer Lead + Maker. Delegate when specialization, risk isolation, autonomy, or genuine parallel Lead work earns the handoff.

## Control loop

```text
Direct:    FRAME → ROUTE → MAKE → FREEZE → VERIFY → DECIDE → LEARN

Delegated: FRAME → ROUTE → BRIEF → DELEGATE → OBSERVE BY EXCEPTION
                 → VERIFY → DECIDE → INTEGRATE → LEARN
```

- **FRAME / ROUTE** the outcome, boundaries, evidence, and smallest useful execution shape.
- **MAKE / FREEZE** through one serial loop when the primary session owns delivery, then identify the exact candidate.
- **BRIEF / DELEGATE / OBSERVE** only after handing off coherent ownership; supervise by exception.
- **VERIFY / DECIDE / INTEGRATE / LEARN** from submitted artifacts, risk-proportional independent judgment, and durable outcome evidence.

## Use minimum necessary reconnaissance

Before routing, establish only what is needed to make a safe decision:

- intended outcome and observable behavior;
- hard constraints and explicit non-goals;
- risk, permission, and approval boundaries;
- acceptance evidence;
- known shared interfaces or likely write conflicts that affect routing.

Stop reconnaissance when the lead can choose the execution shape and write a safe contract. Leave local code discovery, ordinary design choices, and implementation details to the maker unless they determine ownership, authority, safety, or integration.

If uncertainty prevents safe delegation, send an investigator with a narrow question or keep the work serial. Do not turn reconnaissance into an unofficial implementation pass by the lead.

## Route by task shape

| Shape | Default route |
|---|---|
| Small, reversible, tightly scoped | Lead executes directly |
| Single tightly coupled feature, one evolving context or write surface, no useful parallel Lead work | Primary session acts as Lead + Maker; freeze the candidate before risk-proportional independent review |
| Bounded outcome where specialization, risk isolation, or useful parallel Lead work justifies handoff | One delegated Maker owns the complete local loop |
| Uncertain premise, root cause, or ownership | Investigator first |
| Independent outcomes with stable interfaces | Parallel makers with separate write ownership |
| Tightly coupled debugging or rapidly changing evidence | One agent works serially |
| Irreversible action, unclear policy, missing authority, or sensitive access | Human owner |

Parallel packages must not share active ownership of the same files, schema, migration, configuration, or behavioral contract. When shared interfaces matter, assign one owner and make the current contract visible. A downstream agent must stop and escalate rather than silently change a frozen interface.

## Delegate a coherent implementation loop

When a task can be safely bounded, delegate the full local loop:

```text
reconnaissance → local design → implementation → tests and lint
               → debugging and correction → evidence submission
```

Give the maker room to exercise technical judgment inside its boundary. Define:

- outcome and behavioral contract;
- hard constraints and non-goals;
- owned and excluded surfaces;
- authority, approval policy, and delegation depth;
- acceptance evidence;
- stop and escalation conditions.

Do not prescribe file-by-file edits, ordinary implementation steps, an unnecessary algorithm choice, or a fully derived solution merely because the lead could produce one. Use exact procedural instructions only for genuinely fragile operations where sequence is part of safety or correctness.

**A context-complete brief is a specification, not an implementation script.** Read `references/brief-templates.md` when a role-specific template is useful.

## Observe by exception

After dispatch, let the assigned agent run the coherent loop. Use event-driven check-ins and natural turn boundaries. Intervene only when:

- the agent reports a blocker or invalid premise;
- a semantic conflict or product-policy decision appears;
- an explicitly agreed hard stop or hard budget is breached;
- a shared interface or another owner's write boundary is threatened;
- an irreversible, privileged, security-sensitive, or data-sensitive action requires approval;
- durable evidence shows material drift from the contract;
- a predefined approval checkpoint is reached and requires a decision.

Treat a soft checkpoint as a reassessment point, not a cancellation deadline. Elapsed time, silence, a missed expected window, or a `wait_agent` timeout alone does not authorize interrupting or closing a running agent. If the agent remains active and no hard-stop condition is proven, preserve ownership and continue waiting.

Treat `wait_agent` as a passive yield, not a status probe. A timeout without a new event is not evidence of a blocker and should not trigger `list_agents`, a maker ping, or a new status claim. Continue useful lead work or wait again silently.

Each RUNNING task and verification gate keeps one lease; timeouts do not release it. Do not spawn a replacement until the interruption gate is satisfied and trustworthy state and evidence are preserved. Allow one recovery re-route by default; if it also fails, keep the acceptance gate closed and wait or escalate rather than chain replacements.

Report only decision-bearing events: dispatch, exception, submission, verdict, and acceptance. For multi-unit or recovery work, use one ledger rather than narrating unchanged waits or duplicating plan state.

Inspect runtime state only when a decision depends on it: the user asks for status; a soft checkpoint is reached; evidence suggests a hard stop or hard budget may have been breached; a completion or blocker signal is missing or ambiguous; or a write, interface, or safety boundary may be threatened. Inspection alone does not authorize interruption. Before interrupting, closing, reassigning, or cancelling, establish an explicit user request, a predeclared hard deadline or cost cap, a safety/authority/write-boundary violation, an invalidated premise, or a runtime verified stalled or unavailable after a reasonable grace interval. Known active reasoning or tool work disproves stall.

Do not continuously pull status, re-read work in progress, prescribe each implementation step, or mistake visible activity for progress. When correction is needed, target the smallest faulty unit and preserve the maker's ownership unless the work is re-routed.

## Protect delegated ownership

After delegating to a separate Maker, the Lead briefs, inspects submitted evidence and the final artifact, decides acceptance or bounded correction, and integrates accepted output. Do not rewrite correctable work for stylistic preference while the Maker's ownership remains useful.

If a separate Maker already owns the work, switch the Lead into a Maker role only when that Maker is blocked on a narrow critical-path issue, the correction is smaller than a new handoff, integration itself requires an edit, the problem has become inherently serial, or delegation clearly no longer adds value. Record the role switch and require fresh independent verification for affected work. Choosing Lead + Maker during ROUTE is not a takeover and does not require a role-switch record.

## Verify and accept from evidence

A finished subagent is not a finished task. Treat its handoff as submitted evidence. The accountable lead or designated verifier decides whether the deliverable satisfies the contract; a maker must not be the sole approver of risky work.

Scale independence with risk and uncertainty. Freeze candidate identity before review. Reviewer and verifier may run concurrently when both are read-only, have distinct decision-relevant focuses, and do not compete for mutable resources. Independence means fresh judgment, not automatic duplication of execution. Give verifiers the contract, exact submission, risk focus, provenance, and resource boundaries; choose the lightest mode that can change acceptance. After bounded correction, re-check the failed concern, delta, and adjacent risk; reopen full verification only if premise, interface, or blast radius changes. See `references/state-verification-and-recovery.md` for states, levels, modes, and evidence bundles.

If verification fails, reject or request the smallest bounded correction. Do not restart the entire team or let the lead silently reimplement the feature. Re-scope only when the original boundary or premise is no longer valid.

## Bound autonomy and failure

Delegation depth is one by default. Allow recursive delegation only when the brief explicitly grants it, bounds child-task authority and cost, prevents overlapping writes, and keeps child work visible to the accountable lead.

Require explicit escalation for semantic conflicts, product-policy choices, missing authority, unsafe actions, threatened shared interfaces, or invalid acceptance criteria. Isolate local failures to their owning unit; do not allow one blocked package to erase valid work elsewhere.

## Completion contract

Before reporting the overall outcome complete, confirm:

- every dispatched unit has an explicit completion state;
- each required artifact exists in the agreed location;
- acceptance evidence was actually inspected or run;
- shared-interface changes and integration effects are reconciled;
- risky work received appropriately independent verification;
- only an authorized lead or verifier accepted each deliverable;
- unresolved assumptions, rejected work, follow-ups, and human decisions are explicit.

## References

- `references/brief-templates.md`: coherent maker, investigator, verifier, correction, and recovery briefs.
- `references/state-verification-and-recovery.md`: task states, verification levels, evidence bundles, and recovery guidance.
- `references/organization-patterns.md`: surgical-team, pod, and kitchen-brigade background and cautions.
