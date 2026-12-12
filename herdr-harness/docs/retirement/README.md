# Retirement Retrospective (2026-12-11)

The `herdr` / `hc` long-lived multi-agent orchestration workflow was retired on **2026-12-11**, transitioning to a lighter architecture built around a modern terminal multiplexer plus short-lived subagents and cloud sessions.

## Documents in This Folder
- [`keep-or-drop.md`](./keep-or-drop.md): Itemized retrospective evaluating which patterns, rules, and tools should carry forward versus which complexity existed only to manage dozens of persistent panes.
- [`retired-services.md`](./retired-services.md): Postmortem of the five local background services (web decision portal, learning dashboard, static ops dashboard, scheduled disk monitor, mobile pane companion) stopped alongside the transition.

## High-Level Replacements
- **Hooks (`agent-guard`, `herdr-receipt`, `rules-check`, `ctx-handoff`)**: Guardrails and Hard Stops transfer into global `CLAUDE.md` instructions or lightweight hook scripts without `HC_TERMINAL_ID` scoping.
- **Persistent Workers (`hc run`, `roles`, `herdr-send`, `herdr-watch`)**: Replaced by ephemeral subagents invoked directly by the main coordinator session (eliminating terminal-injection spoofing risks and idle daemon polling).
- **`dorm` Park/Wake**: Replaced by writing structured 4-section `.resume.md` files paired with native `claude --resume <session-id>`.
