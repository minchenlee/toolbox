# three-pane for Rex

A symmetric three-column layout for the [Rex](https://www.superlogical.com/rex) terminal:

```
┌── files ──┬────── current pane ──────┬─── cmd ───┐
│  yazi     │  your agent / editor     │  shell    │
│  22%      │  56%                     │  22%      │
└───────────┴──────────────────────────┴───────────┘
```

Run it from the pane you want in the middle (for example the one running Claude Code).
The left pane browses files, the right pane is for commands.

## Install

Needs Rex and [yazi](https://yazi-rs.github.io) (`brew install yazi`). fzf is optional (yazi's `z` uses it).

```sh
git clone https://github.com/minchenlee/toolbox
cd toolbox/rex-three-pane && ./install.sh          # wrapper goes to ~/.local/bin
```

The installer backs up `~/.config/rex/init.lua`, adds the `three_pane` action between
`-- >>> three-pane >>>` markers (re-running replaces it), and reloads Rex.

## Use

```sh
three-pane                 # current folder
three-pane ~/code/app      # another folder
three-pane . 0.25          # side columns 25% each
```

Or call the action directly: `rex do three_pane dir=/path side=0.22 files=lf`.
`files=` picks another file manager (lf, nnn, broot, ...).

## Why a wrapper script?

Rex evens out a row after it draws new panes, so widths set inside the action are lost.
`three-pane` runs the action, waits a moment, then moves the borders back
(`THREE_PANE_DELAY`, default 0.6 s).

---

## 中文說明

在 Rex 終端機做出左右對稱的三欄：左邊 yazi 看檔案，中間是你執行指令的 pane（例如 Claude Code），右邊是下指令的 shell。

安裝：先 `brew install yazi`，再執行 `./install.sh`。安裝器會先備份 `init.lua`，再加入 `three_pane` 動作；重跑會覆蓋舊版。
使用：在要放中間的 pane 執行 `three-pane [資料夾] [側欄比例]`。
