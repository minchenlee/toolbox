"""Shared configuration, path, binary, and environment helpers for herdr-harness."""

import copy
import datetime
import json
import os
import pathlib
import shutil
import socket
import subprocess
import sys
import tempfile

ORCH_ROLES = frozenset({"orch", "orchestrator", "lead"})

DEFAULT_CONFIG = {
    "lead_orchestrator": "main-orch",
    "default_space": "Main",
    "default_model": "claude-opus-4-6",
    "model_aliases": {
        "opus": "claude-opus-4-6",
        "sonnet": "claude-sonnet-4-6",
        "haiku": "claude-haiku-4-5",
    },
    "main_push_allowed_repos": [],
    "repo_paths": {},
    "extra_roadmap_roots": [],
    "watch_mute_targets": [],
    "connector_ignore_prefixes": [],
    "bin": {
        "hc": "hc",
        "herdr": "herdr",
        "gh": "gh",
        "slotq": "slotq",
    },
}


def harness_home(tool_env=None):
    """Resolve the herdr-harness state directory.

    Precedence:
      1. Optional tool-specific env var (e.g., TICKET_HOME, ROLES_HOME, DORM_HOME, INTAKE_HOME)
      2. HERDR_HARNESS_HOME
      3. $XDG_STATE_HOME/herdr-harness or ~/.local/state/herdr-harness
    """
    if tool_env:
        val = (os.environ.get(tool_env) or "").strip()
        if val:
            return pathlib.Path(os.path.expanduser(val))
    val = (os.environ.get("HERDR_HARNESS_HOME") or "").strip()
    if val:
        return pathlib.Path(os.path.expanduser(val))
    base = (os.environ.get("XDG_STATE_HOME") or "").strip()
    state_dir = pathlib.Path(os.path.expanduser(base)) if base else pathlib.Path.home() / ".local" / "state"
    return state_dir / "herdr-harness"


def load_config(root=None):
    """Load config.json from `root` (or harness_home()), merged over DEFAULT_CONFIG."""
    cfg = copy.deepcopy(DEFAULT_CONFIG)
    base = pathlib.Path(root) if root is not None else harness_home()
    cfg_path = base / "config.json"
    try:
        raw = json.loads(cfg_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return cfg
    if not isinstance(raw, dict):
        return cfg
    for key in ("lead_orchestrator", "default_space", "default_model"):
        if isinstance(raw.get(key), str) and raw[key].strip():
            cfg[key] = raw[key].strip()
    for list_key in ("main_push_allowed_repos", "extra_roadmap_roots", "watch_mute_targets", "connector_ignore_prefixes"):
        if isinstance(raw.get(list_key), list):
            cfg[list_key] = [str(x).strip() for x in raw[list_key] if isinstance(x, str) and x.strip()]
    for dict_key in ("model_aliases", "repo_paths", "bin"):
        if isinstance(raw.get(dict_key), dict):
            merged = dict(cfg[dict_key])
            for k, v in raw[dict_key].items():
                if isinstance(k, str) and isinstance(v, str) and k.strip() and v.strip():
                    merged[k.strip()] = v.strip()
            cfg[dict_key] = merged
    return cfg


def lead_orchestrator(root=None):
    env_val = (os.environ.get("HERDR_HARNESS_LEAD") or "").strip()
    if env_val:
        return env_val
    return load_config(root)["lead_orchestrator"]


def default_space(root=None):
    env_val = (os.environ.get("HERDR_HARNESS_DEFAULT_SPACE") or "").strip()
    if env_val:
        return env_val
    return load_config(root)["default_space"]


def default_model(root=None):
    env_val = (os.environ.get("HERDR_HARNESS_MODEL") or "").strip()
    if env_val:
        return env_val
    return load_config(root)["default_model"]


def model_aliases(root=None):
    return dict(load_config(root)["model_aliases"])


def main_push_allowed_repos(root=None):
    return set(load_config(root)["main_push_allowed_repos"])


def repo_paths(root=None):
    out = {}
    for prefix, raw in load_config(root)["repo_paths"].items():
        out[prefix] = pathlib.Path(os.path.expanduser(raw))
    return out


def extra_roadmap_roots(root=None):
    return [pathlib.Path(os.path.expanduser(p)) for p in load_config(root)["extra_roadmap_roots"]]


def watch_mute_targets(root=None):
    env_val = os.environ.get("HERDR_WATCH_MUTE")
    if env_val is not None:
        return {x.strip() for x in env_val.split(",") if x.strip()}
    return set(load_config(root)["watch_mute_targets"])


def connector_ignore_prefixes(root=None):
    return tuple(load_config(root)["connector_ignore_prefixes"])


def resolve_bin(name, env_var=None, root=None):
    """Resolve an executable name through env var, config.json, PATH, and standard local bin dirs."""
    if env_var:
        val = (os.environ.get(env_var) or "").strip()
        if val:
            return os.path.expanduser(val)
    generic_env = f"HERDR_HARNESS_{name.upper().replace('-', '_')}_BIN"
    val = (os.environ.get(generic_env) or "").strip()
    if val:
        return os.path.expanduser(val)
    cfg_val = load_config(root).get("bin", {}).get(name)
    if cfg_val and cfg_val != name:
        expanded = os.path.expanduser(cfg_val)
        if os.path.sep in expanded:
            return expanded
        found = shutil.which(expanded)
        if found:
            return found
    found = shutil.which(name)
    if found:
        return found
    home = pathlib.Path.home()
    for candidate in (
        home / ".local" / "bin" / name,
        pathlib.Path("/opt/homebrew/bin") / name,
        pathlib.Path("/usr/local/bin") / name,
    ):
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)
    return name


def _darwin_temp_dir():
    if sys.platform != "darwin":
        return None
    try:
        p = subprocess.run(["/usr/bin/getconf", "DARWIN_USER_TEMP_DIR"], capture_output=True, text=True, timeout=2)
        if p.returncode == 0:
            val = p.stdout.strip()
            if val and val != "/":
                return val
    except (OSError, subprocess.SubprocessError):
        pass
    return None


def is_temp_root(path):
    """Return True if `path` resides inside a recognized OS temp root (for test isolation)."""
    try:
        real = pathlib.Path(os.path.realpath(str(path)))
    except OSError:
        return False
    roots = [tempfile.gettempdir(), "/tmp", "/private/tmp"]
    dt = _darwin_temp_dir()
    if dt:
        roots.append(dt)
    for r in roots:
        if not r or r == "/":
            continue
        try:
            rr = pathlib.Path(os.path.realpath(r))
            if str(rr) != "/" and (real == rr or real.is_relative_to(rr)):
                return True
        except (OSError, ValueError):
            continue
    return False


def local_tz():
    """Return the local timezone."""
    return datetime.datetime.now().astimezone().tzinfo


def hc_socket_path():
    """Return the Unix domain socket path for the active herdr-core session."""
    explicit = (os.environ.get("HC_TERMINAL_SOCKET") or "").strip()
    if explicit:
        return pathlib.Path(os.path.expanduser(explicit))
    sess = (os.environ.get("HC_SESSION") or "").strip() or "default"
    base = (os.environ.get("XDG_STATE_HOME") or "").strip()
    state_dir = pathlib.Path(os.path.expanduser(base)) if base else pathlib.Path.home() / ".local" / "state"
    return state_dir / "herdr-core" / sess / f"{sess}.sock"


def hc_core_up(skip_env=None, timeout=1.0):
    """Return True if the herdr-core Unix socket answers (unless skip_env / HERDR_HARNESS_SKIP_SOCKET_CHECK=1)."""
    if (os.environ.get("HERDR_HARNESS_SKIP_SOCKET_CHECK") or "").strip() == "1":
        return True
    if skip_env and (os.environ.get(skip_env) or "").strip() == "1":
        return True
    sock_path = hc_socket_path()
    s = socket.socket(socket.AF_UNIX)
    s.settimeout(timeout)
    try:
        s.connect(str(sock_path))
        return True
    except OSError:
        return False
    finally:
        s.close()
