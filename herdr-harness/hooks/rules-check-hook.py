#!/usr/bin/env python3
"""SessionStart hook (startup|resume|compact) for herdr and hc agents.

1. Runs rules-changes.py (in the same directory) to check and record AGENT-RULES changes.
2. On source "compact", appends {pane, at} to $HERDR_HARNESS_HOME/messages/compact.jsonl,
   so herdr-watch does not report an idle auto-compaction as an unexpected stop.

Emits JSON additionalContext when rules updates exist, or nothing when up to date.
Never blocks: exits 0 on any error.
"""
import datetime
import json
import os
import pathlib
import subprocess
import sys


def _add_lib_path():
    candidates = [
        os.environ.get("HERDR_HARNESS_LIB"),
        str(pathlib.Path(__file__).resolve().parent.parent / "lib"),
        str(
            pathlib.Path(os.environ.get("XDG_DATA_HOME") or pathlib.Path.home() / ".local/share")
            / "herdr-harness/lib"
        ),
    ]
    for c in candidates:
        if c and os.path.isdir(c) and c not in sys.path:
            sys.path.insert(0, c)


_add_lib_path()

from harness_config import harness_home  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))


def run(path):
    try:
        p = subprocess.run([sys.executable, path], input="", capture_output=True, text=True, timeout=8)
        return p.stdout.strip() if p.returncode == 0 else ""
    except Exception:
        return ""


def here():
    tid = os.environ.get("HC_TERMINAL_ID", "").strip()
    return f"hc:{tid}" if tid else os.environ.get("HERDR_PANE_ID")


def log_compact(raw):
    try:
        source = json.loads(raw or "{}").get("source")
    except ValueError:
        return
    if source != "compact":
        return
    root = harness_home()
    (root / "messages").mkdir(parents=True, exist_ok=True)
    at = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
    with open(root / "messages/compact.jsonl", "a", encoding="utf-8") as f:
        f.write(json.dumps({"pane": here(), "at": at}) + "\n")


def main():
    if not here():
        return
    raw = sys.stdin.read()
    try:
        log_compact(raw)
    except Exception:
        pass
    text = run(os.path.join(HERE, "rules-changes.py"))
    if text:
        print(
            json.dumps(
                {"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": text}},
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    try:
        main()
    except Exception:
        pass
    sys.exit(0)
