# herdr-harness

File-backed multi-agent coordination harness built around `hc` (`herdr-core`) and `herdr` for Claude Code sessions.

> **Status Note (Retired 2026-12-11):** This harness was retired on **2026-12-11** as its original workflow transitioned to single-coordinator sessions with ephemeral subagents. Live multi-pane execution requires external `hc` / `herdr` binaries on `PATH`, while the full offline installer, configuration layer, hooks, skills, and unit test suite remain self-contained and verified here. See [What to Keep vs. What to Drop](docs/retirement/keep-or-drop.md) for patterns that transfer cleanly to any coding-agent setup.

![herdr-harness architecture](docs/architecture.svg)

---

## Documentation

- **Visual Overview & Flows**: [docs/overview.md](docs/overview.md) (SVG lifecycle and hook-loop diagrams + transferrable patterns)
- **Full Technical Reference**: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- **Standalone HTML Explainer**: [docs/architecture.html](docs/architecture.html)
- **Retirement Retrospective**: [docs/retirement/README.md](docs/retirement/README.md), [docs/retirement/keep-or-drop.md](docs/retirement/keep-or-drop.md), [docs/retirement/retired-services.md](docs/retirement/retired-services.md)

## What Is Included

| Directory | Contents |
| :--- | :--- |
| `bin/` | 11 coordination CLIs: `herdr-send`, `herdr-watch`, `dorm`, `roles`, `ticket`, `ticket-plan`, `hc-layout`, `hc-autolayout`, `hc-move`, `intake`, `retire-list` |
| `hooks/` | 5 Claude Code hooks (`agent-guard.py`, `herdr-receipt.py`, `rules-check-hook.py`, `rules-changes.py`, `ctx-handoff.py`) + `settings-hooks.template.json` and `ctx-handoff.config.example.json` |
| `lib/` | `harness_config.py` and `hc_rpc.py` (configurable paths, aliases, socket RPC) |
| `rules/` | `AGENT-RULES.md` (`version: 43`), `AGENT-RULES-ORCH.md`, `AGENT-RULES-APPENDIX.md`, `AGENT-RULES-CHANGELOG.md`, `INBOX-PROTOCOL.md`, `AGENTS-snippet.md`, `brief-template.md` |
| `skills/` | `herdr`, `roadmap-mode`, and `ai-team-pm` |
| `launchd/` | `herdr-watch.plist.tmpl` and `hc-autolayout.plist.tmpl` |
| `tests/` | Offline unittest suite covering hooks, CLIs, idempotent installation, and release hygiene |

Pair heavy local builds with [`../slotq`](../slotq/) to serialize CPU/RAM-heavy jobs and enforce disk-space guards.

---

## Requirements

- macOS or Linux, `bash`, and `python3` 3.9 or newer (standard library only).
- [Claude Code](https://docs.anthropic.com/en/docs/claude-code) for the hooks and skills.
- `hc` (`herdr-core`) and the `herdr` CLI/app on `PATH` for live multi-pane runs. Both come from [herdr.dev](https://herdr.dev):
  ```sh
  curl -fsSL https://releases.herdr.dev/core/install.sh | sh   # hc (herdr-core), see herdr.dev/core
  curl -fsSL https://releases.herdr.dev/app/install.sh | sh    # Herdr app, see herdr.dev/download
  ```
  Without them the installer, `ticket`, `roles`, the hooks and `./verify.sh` still work; `herdr-send`, `dorm`, `hc-layout` and the watchers need them.
- Optional: [`../slotq`](../slotq/), `gh`, `codex`.

## Quick Start

From the root of a clone of this repo (see the [toolbox README](../README.md#get-a-tool)), preview target paths before touching disk:

```bash
cd herdr-harness
./install.sh --dry-run
```

Install scripts into `~/.local/share/herdr-harness`, symlink CLIs into `~/.local/bin`, initialize state in `$HERDR_HARNESS_HOME` (default `~/.local/state/herdr-harness`), merge hooks into `~/.claude/settings.json`, and install the 3 skills:

```bash
./install.sh
```

> **The hooks are global.** `install.sh` merges five hooks into `~/.claude/settings.json`, so they run in every Claude Code session on the machine, not only in `hc` panes. Your own hooks stay. Use `--no-hooks` to skip this, or `--claude-dir DIR` to target another config dir. `--uninstall` removes only the harness entries.

Tell your agents about the harness: copy the snippet in [`rules/AGENTS-snippet.md`](rules/AGENTS-snippet.md) into the `CLAUDE.md` or `AGENTS.md` of each repo they work in. The installer does not do this for you.

Customize defaults (`lead_orchestrator`, `default_space`, `default_model`, `main_push_allowed_repos`, binary overrides) in `$HERDR_HARNESS_HOME/config.json` (see `config.example.json`), or override the state path via `HERDR_HARNESS_HOME`.

Run offline checks (syntax compilation with warnings as errors, JSON/SVG/plist validation, sanitization tests, hooks/CLI/installer tests):

```bash
./verify.sh
```

One CLI test checks that ticket evidence lives under your home folder, so run `./verify.sh` from a clone inside `$HOME`.

Remove installed symlinks, scripts, hooks, skills, and launchd plists while preserving your state directory:

```bash
./install.sh --uninstall
```

---

## Installer Options

- `--bin-dir DIR` — symlink targets (default `~/.local/bin`)
- `--data-dir DIR` — immutable scripts/hooks/rules (default `$XDG_DATA_HOME/herdr-harness` or `~/.local/share/herdr-harness`)
- `--state-dir DIR` — runtime state (`config.json`, `tasks/`, `roles.json`, `handoffs/`, default `$HERDR_HARNESS_HOME` or `~/.local/state/herdr-harness`)
- `--claude-dir DIR` — Claude Code configuration directory (default `~/.claude`)
- `--no-hooks` / `--no-skills` — skip merging hooks or copying skills
- `--with-launchd` — render launchd `.plist` files into `--launchd-dir` using `--launchd-prefix`
- `--force-rules` — overwrite existing markdown files inside `<state-dir>/rules/`

---

MIT licensed.
