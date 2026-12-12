#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: ./install.sh [OPTIONS]

Build and install slotq (and optionally its agent skill and Herdr app mods).

Options:
  --bin-dir DIR       Install binary into DIR (default: ~/.local/bin)
  --state-dir DIR     Initialize slotq-config in DIR (default: $XDG_STATE_HOME/slotq or ~/.local/state/slotq)
  --with-herdr-mods   Install Herdr app mods (slotq, slotq-bar) into ~/.config/herdr-app/mods/
  --with-skill        Install the slotq skill into ~/.claude/skills/slotq/
  --uninstall         Remove installed binary (and optional mods/skill), preserving state dir
  -h, --help          Show this help message
EOF
}

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
STATE_DIR="${XDG_STATE_HOME:-${HOME}/.local/state}/slotq"
HERDR_MODS_DIR="${HERDR_APP_CONFIG:-${HOME}/.config/herdr-app}/mods"
CLAUDE_SKILLS_DIR="${CLAUDE_DIR:-${HOME}/.claude}/skills"
WITH_HERDR_MODS=0
WITH_SKILL=0
UNINSTALL=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --bin-dir)
      [[ $# -ge 2 ]] || { echo "install.sh: --bin-dir requires a value" >&2; exit 2; }
      BIN_DIR="$2"
      shift 2
      ;;
    --state-dir)
      [[ $# -ge 2 ]] || { echo "install.sh: --state-dir requires a value" >&2; exit 2; }
      STATE_DIR="$2"
      shift 2
      ;;
    --with-herdr-mods)
      WITH_HERDR_MODS=1
      shift
      ;;
    --with-skill)
      WITH_SKILL=1
      shift
      ;;
    --uninstall)
      UNINSTALL=1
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

if [[ "$UNINSTALL" -eq 1 ]]; then
  rm -f "$BIN_DIR/slotq"
  rm -rf "$HERDR_MODS_DIR/slotq" "$HERDR_MODS_DIR/slotq-bar"
  rm -rf "$CLAUDE_SKILLS_DIR/slotq"
  echo "Uninstalled slotq from $BIN_DIR (preserved state in $STATE_DIR)."
  exit 0
fi

command -v cargo >/dev/null 2>&1 || {
  echo "install.sh: cargo is required to build slotq" >&2
  exit 1
}

mkdir -p "$BIN_DIR" "$STATE_DIR"

(cd "$SCRIPT_DIR" && cargo build --release)
install -m 755 "$SCRIPT_DIR/target/release/slotq" "$BIN_DIR/slotq"

CONFIG_FILE="$STATE_DIR/slotq-config"
if [[ ! -f "$CONFIG_FILE" ]]; then
  cat > "$CONFIG_FILE" <<'CONF'
# Machine-wide slotq limits (edit to match your CPU/RAM/disk capacity)
SLOTQ_POOL_BUILD=1
SLOTQ_POOL_DEFAULT=2
SLOTQ_POOL_LIGHT=1
CONF
  echo "Created default config: $CONFIG_FILE"
else
  echo "Kept existing config: $CONFIG_FILE"
fi

if [[ "$WITH_HERDR_MODS" -eq 1 ]]; then
  mkdir -p "$HERDR_MODS_DIR"
  rm -rf "$HERDR_MODS_DIR/slotq" "$HERDR_MODS_DIR/slotq-bar"
  cp -R "$SCRIPT_DIR/herdr/mods/slotq" "$HERDR_MODS_DIR/slotq"
  cp -R "$SCRIPT_DIR/herdr/mods/slotq-bar" "$HERDR_MODS_DIR/slotq-bar"
  echo "Installed Herdr mods into $HERDR_MODS_DIR"
fi

if [[ "$WITH_SKILL" -eq 1 ]]; then
  mkdir -p "$CLAUDE_SKILLS_DIR"
  rm -rf "$CLAUDE_SKILLS_DIR/slotq"
  cp -R "$SCRIPT_DIR/skills/slotq" "$CLAUDE_SKILLS_DIR/slotq"
  echo "Installed slotq skill into $CLAUDE_SKILLS_DIR/slotq"
fi

SLOTQ_DIR="$STATE_DIR" "$BIN_DIR/slotq" config
echo "Installed slotq -> $BIN_DIR/slotq"
DEFAULT_STATE_DIR="${XDG_STATE_HOME:-${HOME}/.local/state}/slotq"
if [[ "$STATE_DIR" != "$DEFAULT_STATE_DIR" && "${SLOTQ_DIR:-}" != "$STATE_DIR" ]]; then
  echo "Note: set SLOTQ_DIR=$STATE_DIR in your shell profile so slotq finds this config."
fi
if [[ ":${PATH}:" != *":${BIN_DIR}:"* ]]; then
  echo "Note: $BIN_DIR is not on your PATH."
fi
