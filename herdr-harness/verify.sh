#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
LIVE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --live)
      LIVE=1
      shift
      ;;
    -h|--help)
      echo "Usage: ./verify.sh [--live]"
      exit 0
      ;;
    *)
      echo "verify.sh: unknown option: $1" >&2
      exit 2
      ;;
  esac
done

export PYTHONDONTWRITEBYTECODE=1

echo "==> Checking Python syntax and warnings across lib/, bin/, hooks/, tests/"
TMP_PYC="$(mktemp -d)"
trap 'rm -rf "$TMP_PYC"' EXIT
python3 -B -W error - "$SCRIPT_DIR" "$TMP_PYC" <<'PY'
import os
import pathlib
import py_compile
import sys

root = pathlib.Path(sys.argv[1])
tmp_dir = pathlib.Path(sys.argv[2])
targets = []
for sub in ("lib", "bin", "hooks", "tests"):
    d = root / sub
    if not d.is_dir():
        continue
    for p in sorted(d.iterdir()):
        if not p.is_file():
            continue
        if sub == "bin" or p.suffix == ".py":
            targets.append(p)

for idx, src in enumerate(targets):
    py_compile.compile(str(src), cfile=str(tmp_dir / f"m{idx}.pyc"), doraise=True)

print(f"Compiled {len(targets)} Python files cleanly.")
PY

echo "==> Validating JSON templates and configs"
python3 -B - "$SCRIPT_DIR" <<'PY'
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
json_files = [
    root / "config.example.json",
    root / "hooks" / "ctx-handoff.config.example.json",
    root / "hooks" / "settings-hooks.template.json",
    root / "skills" / "ai-team-pm" / "evals" / "evals.json",
]
for jf in json_files:
    json.loads(jf.read_text(encoding="utf-8"))
print(f"Validated {len(json_files)} JSON files.")
PY

echo "==> Validating XML / SVG / launchd templates"
python3 -B - "$SCRIPT_DIR" <<'PY'
import pathlib
import sys
import xml.etree.ElementTree as ET

root = pathlib.Path(sys.argv[1])
for svg in sorted((root / "docs").glob("*.svg")):
    ET.parse(svg)
for tmpl in sorted((root / "launchd").glob("*.plist.tmpl")):
    rendered = (
        tmpl.read_text(encoding="utf-8")
        .replace("{{STATE_DIR}}", "/tmp/state")
        .replace("{{BIN_DIR}}", "/tmp/bin")
        .replace("{{LOG_DIR}}", "/tmp/logs")
        .replace("{{LABEL_PREFIX}}", "local.herdr-harness")
        .replace("{{PATH}}", "/usr/bin:/bin")
        .replace("{{EXTRA_ENV}}", "")
    )
    ET.fromstring(rendered)
print("Validated SVG and launchd templates.")
PY

echo "==> Running unit test suite"
(cd "$SCRIPT_DIR" && python3 -B -m unittest discover -s tests -v)

if [[ "$LIVE" -eq 1 ]]; then
  echo "==> Running live environment checks"
  command -v hc >/dev/null 2>&1 || { echo "verify.sh: --live requires hc on PATH" >&2; exit 1; }
  python3 -B "$SCRIPT_DIR/bin/herdr-send" --self-test
fi

echo "All herdr-harness checks passed."
