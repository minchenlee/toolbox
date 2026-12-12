#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: ./install.sh [OPTIONS]

Install herdr-harness CLIs, hooks, rules, skills, and optional launchd agents.

Options:
  --bin-dir DIR         Install CLI symlinks into DIR (default: ~/.local/bin)
  --data-dir DIR        Install immutable scripts/hooks/rules into DIR
                        (default: $XDG_DATA_HOME/herdr-harness or ~/.local/share/herdr-harness)
  --state-dir DIR       Initialize runtime state in DIR
                        (default: $HERDR_HARNESS_HOME or $XDG_STATE_HOME/herdr-harness or ~/.local/state/herdr-harness)
  --claude-dir DIR      Claude Code config dir (default: $CLAUDE_DIR or ~/.claude)
  --no-hooks            Do not merge harness hooks into <claude-dir>/settings.json
  --no-skills           Do not install skills into <claude-dir>/skills/
  --with-launchd        Render and install launchd plist files into --launchd-dir
  --launchd-dir DIR     Target LaunchAgents dir (default: ~/Library/LaunchAgents)
  --launchd-prefix PFX  Launchd label prefix (default: local.herdr-harness)
  --force-rules         Overwrite existing files in <state-dir>/rules/
  --uninstall           Remove installed symlinks, data-dir, hooks, skills, and launchd plists
                        (preserves <state-dir>)
  --dry-run             Print planned operations without modifying disk
  -h, --help            Show this help message
EOF
}

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/herdr-harness"
DEFAULT_STATE="${XDG_STATE_HOME:-${HOME}/.local/state}/herdr-harness"
STATE_DIR="${HERDR_HARNESS_HOME:-${DEFAULT_STATE}}"
CLAUDE_DIR="${CLAUDE_DIR:-${HOME}/.claude}"
NO_HOOKS=0
NO_SKILLS=0
WITH_LAUNCHD=0
LAUNCHD_DIR="${HOME}/Library/LaunchAgents"
LAUNCHD_PREFIX="local.herdr-harness"
FORCE_RULES=0
UNINSTALL=0
DRY_RUN=0

CLI_NAMES=(
  dorm
  hc-autolayout
  hc-layout
  hc-move
  herdr-send
  herdr-watch
  intake
  retire-list
  roles
  ticket
  ticket-plan
)

SKILL_NAMES=(
  ai-team-pm
  herdr
  roadmap-mode
)

while [[ $# -gt 0 ]]; do
  case "$1" in
    --bin-dir)
      [[ $# -ge 2 ]] || { echo "install.sh: --bin-dir requires a value" >&2; exit 2; }
      BIN_DIR="$2"
      shift 2
      ;;
    --data-dir)
      [[ $# -ge 2 ]] || { echo "install.sh: --data-dir requires a value" >&2; exit 2; }
      DATA_DIR="$2"
      shift 2
      ;;
    --state-dir)
      [[ $# -ge 2 ]] || { echo "install.sh: --state-dir requires a value" >&2; exit 2; }
      STATE_DIR="$2"
      shift 2
      ;;
    --claude-dir)
      [[ $# -ge 2 ]] || { echo "install.sh: --claude-dir requires a value" >&2; exit 2; }
      CLAUDE_DIR="$2"
      shift 2
      ;;
    --no-hooks)
      NO_HOOKS=1
      shift
      ;;
    --no-skills)
      NO_SKILLS=1
      shift
      ;;
    --with-launchd)
      WITH_LAUNCHD=1
      shift
      ;;
    --launchd-dir)
      [[ $# -ge 2 ]] || { echo "install.sh: --launchd-dir requires a value" >&2; exit 2; }
      LAUNCHD_DIR="$2"
      shift 2
      ;;
    --launchd-prefix)
      [[ $# -ge 2 ]] || { echo "install.sh: --launchd-prefix requires a value" >&2; exit 2; }
      LAUNCHD_PREFIX="$2"
      shift 2
      ;;
    --force-rules)
      FORCE_RULES=1
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "install.sh: unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

command -v python3 >/dev/null 2>&1 || {
  echo "install.sh: python3 is required" >&2
  exit 1
}

run_or_echo() {
  if [[ "$DRY_RUN" -eq 1 ]]; then
    printf '[dry-run]'
    printf ' %q' "$@"
    printf '\n'
  else
    "$@"
  fi
}

update_claude_hooks() {
  local mode="$1"
  local settings_file="${CLAUDE_DIR}/settings.json"
  local template_file="${SCRIPT_DIR}/hooks/settings-hooks.template.json"
  local hooks_dir="${DATA_DIR}/hooks"

  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] update hooks (${mode}) in ${settings_file}"
    return 0
  fi

  python3 -B - "$mode" "$settings_file" "$template_file" "$hooks_dir" <<'PY'
import json
import os
import pathlib
import sys
import tempfile

mode, settings_path_s, template_path_s, hooks_dir = sys.argv[1:5]
settings_path = pathlib.Path(settings_path_s)
template_path = pathlib.Path(template_path_s)

HARNESS_HOOK_BINS = {
    "ctx-handoff.py",
    "rules-check-hook.py",
    "herdr-receipt.py",
    "agent-guard.py",
    "rules-changes.py",
}


def is_harness_command(cmd):
    if not isinstance(cmd, str):
        return False
    stripped = cmd.strip().strip('"').strip("'")
    name = pathlib.Path(stripped).name
    return name in HARNESS_HOOK_BINS or stripped.startswith(hooks_dir + "/")


def strip_harness_entries(hooks_map):
    if not isinstance(hooks_map, dict):
        return {}
    cleaned = {}
    for event, blocks in hooks_map.items():
        if not isinstance(blocks, list):
            cleaned[event] = blocks
            continue
        kept_blocks = []
        for block in blocks:
            if not isinstance(block, dict):
                kept_blocks.append(block)
                continue
            inner = block.get("hooks")
            if not isinstance(inner, list):
                kept_blocks.append(block)
                continue
            kept_inner = [h for h in inner if not is_harness_command(h.get("command") if isinstance(h, dict) else None)]
            if kept_inner:
                new_block = dict(block)
                new_block["hooks"] = kept_inner
                kept_blocks.append(new_block)
        if kept_blocks:
            cleaned[event] = kept_blocks
    return cleaned


if settings_path.exists():
    raw = settings_path.read_text(encoding="utf-8").strip()
    data = json.loads(raw) if raw else {}
    if not isinstance(data, dict):
        raise SystemExit(f"install.sh: expected JSON object in {settings_path}")
else:
    if mode == "remove":
        sys.exit(0)
    data = {}

existing_hooks = strip_harness_entries(data.get("hooks"))

if mode == "merge":
    rendered_tpl = template_path.read_text(encoding="utf-8").replace("{{HOOKS_DIR}}", hooks_dir)
    tpl_data = json.loads(rendered_tpl)
    for event, blocks in tpl_data.get("hooks", {}).items():
        cur = existing_hooks.get(event)
        if not isinstance(cur, list):
            cur = []
        cur.extend(blocks)
        existing_hooks[event] = cur

if existing_hooks:
    data["hooks"] = existing_hooks
elif "hooks" in data:
    del data["hooks"]

settings_path.parent.mkdir(parents=True, exist_ok=True)
fd, tmp_path = tempfile.mkstemp(prefix=".settings-", suffix=".json", dir=str(settings_path.parent))
try:
    with os.fdopen(fd, "w", encoding="utf-8") as fh:
        json.dump(data, fh, indent=2)
        fh.write("\n")
    os.replace(tmp_path, settings_path)
except Exception:
    if os.path.exists(tmp_path):
        os.unlink(tmp_path)
    raise
PY
}

render_plist() {
  local tmpl="$1"
  local out="$2"
  local log_dir="$3"

  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] render plist ${tmpl} -> ${out}"
    return 0
  fi

  python3 -B - "$tmpl" "$out" "$STATE_DIR" "$BIN_DIR" "$log_dir" "$LAUNCHD_PREFIX" <<'PY'
import pathlib
import sys
from xml.sax.saxutils import escape

tmpl_path, out_path, state_dir, bin_dir, log_dir, prefix = sys.argv[1:7]
path_val = f"{bin_dir}:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
text = pathlib.Path(tmpl_path).read_text(encoding="utf-8")
rendered = (
    text.replace("{{STATE_DIR}}", escape(state_dir))
    .replace("{{BIN_DIR}}", escape(bin_dir))
    .replace("{{LOG_DIR}}", escape(log_dir))
    .replace("{{LABEL_PREFIX}}", escape(prefix))
    .replace("{{PATH}}", escape(path_val))
    .replace("{{EXTRA_ENV}}", "")
)
out = pathlib.Path(out_path)
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(rendered, encoding="utf-8")
PY
}

if [[ "$UNINSTALL" -eq 1 ]]; then
  for cli in "${CLI_NAMES[@]}"; do
    target="${BIN_DIR}/${cli}"
    if [[ -L "$target" || -e "$target" ]]; then
      if [[ -L "$target" ]]; then
        link_dest="$(readlink "$target" || true)"
        if [[ "$link_dest" == "${DATA_DIR}/bin/${cli}" || "$DRY_RUN" -eq 1 ]]; then
          run_or_echo rm -f "$target"
        fi
      fi
    fi
  done

  if [[ -d "$DATA_DIR" || "$DRY_RUN" -eq 1 ]]; then
    run_or_echo rm -rf "$DATA_DIR"
  fi

  if [[ "$NO_HOOKS" -eq 0 ]]; then
    update_claude_hooks "remove"
  fi

  if [[ "$NO_SKILLS" -eq 0 ]]; then
    for sk in "${SKILL_NAMES[@]}"; do
      if [[ -d "${CLAUDE_DIR}/skills/${sk}" || "$DRY_RUN" -eq 1 ]]; then
        run_or_echo rm -rf "${CLAUDE_DIR}/skills/${sk}"
      fi
    done
  fi

  for plist_name in "${LAUNCHD_PREFIX}.herdr-watch.plist" "${LAUNCHD_PREFIX}.hc-autolayout.plist"; do
    if [[ -f "${LAUNCHD_DIR}/${plist_name}" || "$DRY_RUN" -eq 1 ]]; then
      run_or_echo rm -f "${LAUNCHD_DIR}/${plist_name}"
    fi
  done

  echo "Uninstalled herdr-harness from ${BIN_DIR} and ${DATA_DIR} (preserved ${STATE_DIR})."
  exit 0
fi

run_or_echo mkdir -p \
  "$BIN_DIR" \
  "$DATA_DIR/bin" \
  "$DATA_DIR/lib" \
  "$DATA_DIR/hooks" \
  "$DATA_DIR/rules" \
  "$STATE_DIR" \
  "$STATE_DIR/tasks" \
  "$STATE_DIR/messages" \
  "$STATE_DIR/handoffs" \
  "$STATE_DIR/coord/agent-guard" \
  "$STATE_DIR/outbox" \
  "$STATE_DIR/inbox" \
  "$STATE_DIR/contracts" \
  "$STATE_DIR/reports" \
  "$STATE_DIR/rules-seen" \
  "$STATE_DIR/intake" \
  "$STATE_DIR/rules" \
  "$STATE_DIR/logs"

for cli in "${CLI_NAMES[@]}"; do
  src="${SCRIPT_DIR}/bin/${cli}"
  [[ -f "$src" ]] || { echo "install.sh: missing CLI ${src}" >&2; exit 1; }
  run_or_echo install -m 755 "$src" "${DATA_DIR}/bin/${cli}"
  run_or_echo ln -sfn "${DATA_DIR}/bin/${cli}" "${BIN_DIR}/${cli}"
done

for pyf in "${SCRIPT_DIR}/lib/"*.py; do
  [[ -f "$pyf" ]] || continue
  run_or_echo install -m 644 "$pyf" "${DATA_DIR}/lib/$(basename "$pyf")"
done

for hookf in "${SCRIPT_DIR}/hooks/"*.py "${SCRIPT_DIR}/hooks/"*.json; do
  [[ -f "$hookf" ]] || continue
  if [[ "$hookf" == *.py ]]; then
    run_or_echo install -m 755 "$hookf" "${DATA_DIR}/hooks/$(basename "$hookf")"
  else
    run_or_echo install -m 644 "$hookf" "${DATA_DIR}/hooks/$(basename "$hookf")"
  fi
done

run_or_echo install -m 644 "${SCRIPT_DIR}/config.example.json" "${DATA_DIR}/config.example.json"

for rulef in "${SCRIPT_DIR}/rules/"*.md; do
  [[ -f "$rulef" ]] || continue
  base="$(basename "$rulef")"
  run_or_echo install -m 644 "$rulef" "${DATA_DIR}/rules/${base}"
  if [[ "$FORCE_RULES" -eq 1 || ! -f "${STATE_DIR}/rules/${base}" ]]; then
    run_or_echo install -m 644 "$rulef" "${STATE_DIR}/rules/${base}"
  fi
done

if [[ ! -f "${STATE_DIR}/config.json" ]]; then
  run_or_echo install -m 644 "${SCRIPT_DIR}/config.example.json" "${STATE_DIR}/config.json"
fi

if [[ ! -f "${STATE_DIR}/roles.json" ]]; then
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] initialize ${STATE_DIR}/roles.json"
  else
    printf '{}\n' > "${STATE_DIR}/roles.json"
  fi
fi

if [[ "$NO_HOOKS" -eq 0 ]]; then
  update_claude_hooks "merge"
fi

if [[ "$NO_SKILLS" -eq 0 ]]; then
  run_or_echo mkdir -p "${CLAUDE_DIR}/skills"
  for sk in "${SKILL_NAMES[@]}"; do
    run_or_echo rm -rf "${CLAUDE_DIR}/skills/${sk}"
    run_or_echo cp -R "${SCRIPT_DIR}/skills/${sk}" "${CLAUDE_DIR}/skills/${sk}"
  done
fi

if [[ "$WITH_LAUNCHD" -eq 1 ]]; then
  run_or_echo mkdir -p "$LAUNCHD_DIR"
  render_plist "${SCRIPT_DIR}/launchd/herdr-watch.plist.tmpl" "${LAUNCHD_DIR}/${LAUNCHD_PREFIX}.herdr-watch.plist" "${STATE_DIR}/logs"
  render_plist "${SCRIPT_DIR}/launchd/hc-autolayout.plist.tmpl" "${LAUNCHD_DIR}/${LAUNCHD_PREFIX}.hc-autolayout.plist" "${STATE_DIR}/logs"
fi

echo "Installed herdr-harness:"
echo "  Binaries : ${BIN_DIR} (linked to ${DATA_DIR}/bin)"
echo "  State    : ${STATE_DIR}"
if [[ "$NO_HOOKS" -eq 0 ]]; then
  echo "  Hooks    : ${CLAUDE_DIR}/settings.json"
fi
if [[ "$NO_SKILLS" -eq 0 ]]; then
  echo "  Skills   : ${CLAUDE_DIR}/skills"
fi
if [[ "$WITH_LAUNCHD" -eq 1 ]]; then
  echo "  Launchd  : ${LAUNCHD_DIR}/${LAUNCHD_PREFIX}.*.plist"
fi
