#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

echo "==> Checking formatting (cargo fmt --check)"
(cd "$SCRIPT_DIR" && cargo fmt --check)

if (cd "$SCRIPT_DIR" && cargo clippy --version >/dev/null 2>&1); then
  echo "==> Running clippy"
  (cd "$SCRIPT_DIR" && cargo clippy --all-targets -- -D warnings)
else
  echo "==> Skipping clippy (not installed)"
fi

echo "==> Running Rust tests (cargo test)"
(cd "$SCRIPT_DIR" && cargo test)

if command -v node >/dev/null 2>&1 && command -v npm >/dev/null 2>&1; then
  echo "==> Running Herdr mod tests (npm test)"
  (cd "$SCRIPT_DIR/herdr" && npm test)
else
  echo "verify.sh: node and npm are required to run herdr mod tests" >&2
  exit 1
fi

echo "==> Running isolated install.sh + --uninstall smoke test"
TMP_ROOT="$(mktemp -d)"
trap 'rm -rf "$TMP_ROOT"' EXIT

HOME="$TMP_ROOT/home" \
XDG_STATE_HOME="$TMP_ROOT/state" \
HERDR_APP_CONFIG="$TMP_ROOT/herdr-app" \
CLAUDE_DIR="$TMP_ROOT/claude" \
  "$SCRIPT_DIR/install.sh" \
  --bin-dir "$TMP_ROOT/bin" \
  --state-dir "$TMP_ROOT/state/slotq" \
  --with-herdr-mods \
  --with-skill

test -x "$TMP_ROOT/bin/slotq"
test -f "$TMP_ROOT/state/slotq/slotq-config"
test -f "$TMP_ROOT/herdr-app/mods/slotq/mod.json"
test -f "$TMP_ROOT/herdr-app/mods/slotq-bar/mod.json"
test -f "$TMP_ROOT/claude/skills/slotq/SKILL.md"
SLOTQ_DIR="$TMP_ROOT/state/slotq" "$TMP_ROOT/bin/slotq" status --json >/dev/null

HOME="$TMP_ROOT/home" \
XDG_STATE_HOME="$TMP_ROOT/state" \
HERDR_APP_CONFIG="$TMP_ROOT/herdr-app" \
CLAUDE_DIR="$TMP_ROOT/claude" \
  "$SCRIPT_DIR/install.sh" \
  --bin-dir "$TMP_ROOT/bin" \
  --state-dir "$TMP_ROOT/state/slotq" \
  --uninstall

test ! -e "$TMP_ROOT/bin/slotq"
test ! -e "$TMP_ROOT/herdr-app/mods/slotq"
test ! -e "$TMP_ROOT/claude/skills/slotq"
test -f "$TMP_ROOT/state/slotq/slotq-config"

echo "All slotq checks passed."
