# Organization Patterns for AI-Heavy Software Work

Use these as design lenses, not fixed org charts. Each pattern solves a different coordination problem and carries a different failure mode.

## Combined model

```text
Human owner / product council
  sets intent, constraints, risk appetite, approval policy
                  │
Accountable lead / integrator
  maintains outcome, boundaries, risk, and integration integrity
                  │
      ┌───────────┼───────────┐
 Mission pod A  Mission pod B  Specialist stations
 bounded outcome, local budget, isolated write surfaces
      └───────────┼───────────┘
          Single integration pass
                  │
 Independent eval / security / QA / release gate
                  │
          Accepted outcome or correction

Shared platform underneath: workspaces, tools, context packets, CI, artifacts,
provenance, model routing, permissions, observability, and cost accounting.
```

Use the **surgical team** for conceptual integrity, the **pod** for bounded autonomy and risk allocation, and the **kitchen brigade** for preparation, station interfaces, timing, and integration flow.

## Surgical team

### Original organizing idea

The chief programmer or "surgeon" owns the system's technical coherence and critical integration. A copilot maintains a second whole-system understanding. Specialists handle testing, tools, language/runtime questions, editing, administration, and artifact custody.

The useful abstraction is **centralized technical accountability with shared artifacts**, not one genius doing all work.

### Apply to AI work

- Keep one accountable human or lead for product intent, system boundaries, critical invariants, and final tradeoffs.
- Maintain a genuine copilot/critic who can challenge and, if needed, take over.
- Treat Git, specs, CI results, decision logs, traces, and artifacts as shared truth.
- Separate builders from evaluators.
- Give specialist agents narrow, evidence-driven assignments.
- Integrate small end-to-end increments rather than accumulating disconnected patches.

### Do not copy

- Do not require the lead to write most code; AI changes where leverage sits.
- Do not let one authority define requirements, implement, test, review, and approve alone.
- Do not centralize every detail in one context window.
- Do not collapse exploration too early; compare alternatives before the lead converges.
- Do not assume the pattern is experimentally proven. Historical evidence is useful but confounded by tooling and development-method changes.

### Main failure modes

Lead bottleneck, weak backup, suppressed dissent, dependent testing, support-role stagnation, and coordination problems reappearing between teams.

Sources:

- [The Mythical Man-Month, Anniversary Edition sample](https://www.informit.com/content/images/9780201835953/samplepages/0201835959.pdf)
- [IBM, Improved Programming Technologies](https://www.bitsavers.org/pdf/ibm/generalInfo/GC20-1850-0_Improved_Programming_Technologies_-_An_Overview_1st_ed_197410.pdf)
- [IBM Systems Journal: Chief programmer team case](https://www.bitsavers.org/pdf/ibm/IBM_Systems_Journal/111/ibmsj1101E.pdf)
- [NBS/NIST review of software design concepts](https://www.govinfo.gov/content/pkg/GOVPUB-C13-637ccec4fa5b619717c8122b96b40354/pdf/GOVPUB-C13-637ccec4fa5b619717c8122b96b40354.pdf)

## Multi-manager hedge-fund pod

### Original organizing idea

Independent PM-led pods pursue bounded strategies while a central allocator controls capital and an independent risk function constrains portfolio-wide exposure. Shared data, technology, execution, financing, operations, legal, and compliance provide scale economies.

The useful abstraction is **local autonomy inside explicit resource and loss budgets**, backed by a shared platform and independent global risk view.

### Apply to AI work

- Organize pods around missions or bounded contexts, not arbitrary tickets or model brands.
- Treat compute, context, permissions, human review, and blast radius as allocated capital.
- Increase autonomy progressively: sandbox, test writes, guarded merge, canary rollout, broader scope.
- Allocate resources by verified outcomes minus defects, maintenance, security, compute, and human correction cost.
- Keep eval/security/SRE independent and able to block merge, deployment, or privilege expansion.
- Share platform capabilities and verified knowledge; isolate unverified scratch assumptions.
- Measure correlated failure. Agents using the same model, prompt family, data, and test oracle are not independent bets.
- Preserve knowledge when stopping a pod: failed hypotheses, decisions, tests, and postmortems remain organizational assets.

### Do not copy

- Do not use one noisy failure as an automatic firing rule; de-risk progressively.
- Do not optimize short-term throughput at the expense of maintainability or tail risk.
- Do not reward lines, commits, or self-reported velocity.
- Do not encourage pods to hide reusable knowledge or compete on a shared codebase without interface coordination.
- Do not assume repository or agent boundaries imply risk independence.
- Do not leave the central platform itself outside review and rollback discipline.

### Main failure modes

Hidden correlated exposure, procyclical stop rules, short-termism, metric gaming, silos, high platform cost, destructive internal competition, and central infrastructure as a common failure point.

Sources:

- [HFRI Multi-Manager/Pod Shop Index methodology](https://www.hfr.com/hfri-multi-manager-pod-shop-index/)
- [Millennium: investment approach](https://www.mlp.com/approach/)
- [Point72: Investment Services](https://point72.com/investment-services/)
- [Citadel: firm-wide portfolio construction and risk](https://www.citadel.com/what-we-do/)
- [BIS Quarterly Review: leverage and common exposures](https://www.bis.org/publ/qtrpdf/r_qt2409.pdf)

## Brigade de cuisine

### Original organizing idea

A kitchen divides production into stations with explicit local ownership. Mise en place prepares ingredients, tools, standards, and timing before service. An expediter receives orders through one intake, synchronizes stations, and releases the integrated plate through one pass.

The useful abstraction is **prepare first, execute in stations, acknowledge state, and integrate through one visible gate**.

### Apply to AI work

- Perform minimum useful AI mise en place: externalize intent, critical boundaries, relevant interfaces, authority, and acceptance evidence; leave local discovery and design to the responsible maker.
- Define stations by output responsibility such as identity, migration, UI, or release verification, not by model vendor.
- Use one tracked intake for requirements and changes.
- Use closed-loop handoffs: make ownership and stop conditions clear, then return durable evidence at submission.
- Let each station own local quality, then use one integration pass for cross-system behavior.
- Delay irreversible work until evidence is strongest and keep changes small and rollbackable.
- Retain a generalist recovery capacity for bottlenecks, environment repair, and cross-boundary gaps.
- Treat CI, dependency hygiene, workspace cleanup, context maintenance, and artifact handling as throughput-critical platform work.
- When load exceeds the coordinator's information capacity, let the agent closest to the evidence temporarily set the pace while preserving the integration contract.

### Do not copy

- Do not create an unchallengeable chef persona or treat agreement as understanding.
- Do not replace context with terse commands; agents lack a human kitchen's shared sensory environment and tacit history.
- Do not fix stations forever; rotate review and redraw boundaries as dependencies change.
- Do not let the same station build and release its own work without independent evidence.
- Do not maximize parallel tickets. Every station adds context divergence and integration surface.
- Do not optimize the whole system only for speed.

### Main failure modes

Central expediter bottleneck, suppressed bad news, station-local optimization, over-specialization, tacit-knowledge loss, degraded gates under peak load, and neglect of low-status infrastructure work.

Sources:

- [Professional Cooking, Chapter 1: brigade organization](https://resources.escoffier.edu/textbooks/gisslen/professional_cooking_01.pdf)
- [Professional Cooking, Chapter 7: mise en place](https://resources.escoffier.edu/textbooks/gisslen/professional_cooking_07.pdf)
- [Leadership Moments in Kitchen Brigades](https://openaccess.city.ac.uk/id/eprint/28942/8/01708406221134225.pdf)
- [FDA food-service HACCP manual](https://www.fda.gov/files/food/published/A-Manual-for-the-Voluntary-Use-of-HACCP-Principles-for-Operators-of-Food-Service-and-Retail-Establishments.pdf)

## Decision guide

| Coordination problem | Borrow first from | Add this safeguard |
|---|---|---|
| Architecture is fragmenting | Surgical team | Independent critic and shared artifacts |
| Many autonomous work streams need budgets | Pod | Global risk/eval and correlation checks |
| High-throughput integration is chaotic | Brigade | Mise en place, station contracts, one pass |
| Lead is overloaded | Brigade + pod | Delegate local pacing and cap WIP |
| Agents agree too easily | Surgical tester + pod risk | Independent evidence, different attack paths |
| Platform work is neglected | Pod platform + kitchen stewarding | Treat it as first-class capacity and ownership |

The combined objective is not maximum agent utilization. It is verified throughput with bounded blast radius, coherent design, recoverable state, and minimal human attention spent on avoidable coordination.
