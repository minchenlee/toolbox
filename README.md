# toolbox

Small tools I use every day, shared as-is. Each folder is self-contained with its own README and installer.

| Tool | What it does |
|---|---|
| [herdr-harness](herdr-harness/) | File-backed multi-agent coordination harness for `hc` / `herdr` & Claude Code (retired 2026-12-11; live runs require `hc`/`herdr`) |
| [rex-three-pane](rex-three-pane/) | Symmetric three-column layout for the Rex terminal: file manager · current pane · shell |
| [slotq](slotq/) | Local concurrency gate and disk-space guard for heavyweight builds and tests |

## Get a tool

Clone the repo once, then go into the tool's folder and follow its README:

```sh
git clone https://github.com/minchenlee/toolbox.git
cd toolbox/slotq          # or herdr-harness, rex-three-pane
./install.sh
```

Installers put commands in `~/.local/bin`. Add it to your `PATH` if it is not there yet.

MIT licensed. Issues and PRs welcome.
