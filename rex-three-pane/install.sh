#!/usr/bin/env zsh
# Install three-pane: add the Lua action to Rex's init.lua and put the wrapper on PATH.
# Usage: ./install.sh [BIN_DIR]   (default ~/.local/bin)
emulate -L zsh; set -e
here=${0:A:h}
bin=${1:-$HOME/.local/bin}
init=${REX_CONFIG:-$HOME/.config/rex/init.lua}
mkdir -p "$bin" "${init:h}"; touch "$init"
cp "$init" "$init.bak-$(date +%Y%m%d%H%M%S)"
# replace an earlier copy between the markers, then append the current one
tmp=$(mktemp)
awk '/^-- >>> three-pane >>>/{skip=1} !skip{print} /^-- <<< three-pane <<</{skip=0}' "$init" > "$tmp"
{ cat "$tmp"; print -- "-- >>> three-pane >>>"; cat "$here/three_pane.lua"; print -- "-- <<< three-pane <<<"; } > "$init"
rm -f "$tmp"
install -m 755 "$here/three-pane" "$bin/three-pane"
rex=${commands[rex]:-${REX_BIN_DIR:+$REX_BIN_DIR/rex}}
if [[ -n $rex && -x $rex ]]; then "$rex" config reload >/dev/null && print "Reloaded Rex config."; fi
print "Installed. In a Rex pane run: three-pane [DIR] [SIDE]"
[[ :$PATH: == *:$bin:* ]] || print "Note: $bin is not on your PATH."
command -v yazi >/dev/null || print "Note: yazi is not installed (brew install yazi), or pass files=<cmd> to the action."
