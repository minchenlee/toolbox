#!/usr/bin/env python3
"""rules-changes (run by rules-check-hook.py at SessionStart): show AGENT-RULES changes
this agent has not seen yet, then record the version.

Usage: rules-changes.py [--agent <name>]

Reads `version: N` from AGENT-RULES.md and changelog lines (`- vN (date): text`) from
AGENT-RULES-CHANGELOG.md (plus any left in AGENT-RULES.md), checking `$HERDR_HARNESS_HOME/rules/`
first and falling back to `$HERDR_HARNESS_HOME/`. Prints entries newer than the version recorded
in `$HERDR_HARNESS_HOME/rules-seen/<agent>.txt`, then updates it. Prints nothing when up to date.
When no seen file exists yet for an agent, prints a 1-line summary prompting them to read
AGENT-RULES.md. Exits 1 when the agent name cannot be resolved.
"""
import json
import os
import pathlib
import re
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

from harness_config import harness_home, hc_core_up, resolve_bin  # noqa: E402

MAX_CHARS = 1500
NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$")


def die(msg):
    print(f"rules-changes: {msg}", file=sys.stderr)
    sys.exit(1)


def _find_rule_file(root, filename):
    in_rules = root / "rules" / filename
    if in_rules.exists():
        return in_rules
    return root / filename


def herdr_name(root):
    tid = os.environ.get("HC_TERMINAL_ID", "").strip()
    if tid:
        if not hc_core_up():
            return None
        try:
            p = subprocess.run(
                [resolve_bin("hc", None, root), "get", tid, "--json"],
                capture_output=True,
                text=True,
                timeout=5,
                stdin=subprocess.DEVNULL,
            )
            return (json.loads(p.stdout).get("name") or None) if p.returncode == 0 else None
        except (OSError, ValueError, AttributeError, subprocess.SubprocessError):
            return None
    pane = os.environ.get("HERDR_PANE_ID")
    if not pane:
        return None
    try:
        p = subprocess.run([resolve_bin("herdr", None, root), "agent", "list"], capture_output=True, text=True, timeout=5)
        for a in json.loads(p.stdout)["result"]["agents"]:
            if a.get("pane_id") == pane and a.get("name"):
                return a["name"]
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        pass
    return None


def parse(text, rules_path):
    m = re.search(r"^version:\s*(\d+)\s*$", text, re.M)
    if not m:
        die(f"no 'version: N' line in {rules_path}")
    entries = [(int(v), line) for line, v in re.findall(r"^(- v(\d+) .*)$", text, re.M)]
    return int(m.group(1)), entries


def main():
    args = sys.argv[1:]
    if "-h" in args or "--help" in args:
        print(__doc__)
        return
    root = harness_home()
    rules_path = _find_rule_file(root, "AGENT-RULES.md")
    changelog_path = _find_rule_file(root, "AGENT-RULES-CHANGELOG.md")
    seen_dir = root / "rules-seen"

    agent = args[args.index("--agent") + 1] if "--agent" in args and args.index("--agent") + 1 < len(args) else None
    agent = agent or herdr_name(root)
    if not agent:
        die("cannot tell which agent this is: pass --agent <name>")
    if not NAME_RE.match(agent):
        die(f"bad agent name '{agent}'")
    try:
        text = rules_path.read_text(encoding="utf-8")
    except OSError as e:
        die(f"cannot read {rules_path}: {e}")
    changelog_ok = True
    try:
        text += "\n" + changelog_path.read_text(encoding="utf-8")
    except FileNotFoundError:
        pass
    except OSError:
        changelog_ok = False
    version, entries = parse(text, rules_path)
    seen_file = seen_dir / f"{agent}.txt"
    try:
        seen = int(seen_file.read_text(encoding="utf-8").strip())
    except FileNotFoundError:
        seen = None
    except (OSError, ValueError):
        seen = 1
    if seen is None:
        print(f"AGENT-RULES is currently at v{version}; read {rules_path} before starting work.")
    elif version > seen:
        new = sorted(((v, line) for v, line in entries if v > seen), key=lambda x: -x[0])
        out, size, cut = [], 0, 0
        for i, (_, line) in enumerate(new):
            if size + len(line) + 1 > MAX_CHARS:
                cut = len(new) - i
                break
            out.append(line)
            size += len(line) + 1
        if out or not changelog_ok:
            print(f"AGENT-RULES updated (you last saw v{seen}; current is v{version}):")
            print("\n".join(out) if out else f"(Cannot read {changelog_path}; read the full rules directly)")
            if cut:
                print(f"({cut} older entries omitted; see {changelog_path})")
            print(f"Full rules: {rules_path}")
    if version != seen and changelog_ok:
        seen_dir.mkdir(parents=True, exist_ok=True)
        seen_file.write_text(f"{version}\n", encoding="utf-8")


if __name__ == "__main__":
    main()
