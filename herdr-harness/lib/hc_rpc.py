"""Shared JSON-RPC and Herdr app layout document helpers for herdr-harness CLIs."""

import copy
import fcntl
import json
import os
import pathlib
import secrets
import socket
import subprocess
import time

from harness_config import harness_home, hc_core_up, hc_socket_path, resolve_bin

LAYOUT_DOC = "herdr-app"
ENV_KEEP = ["HOME", "USER", "LOGNAME", "SHELL", "PATH", "LANG", "TMPDIR"]


def run_cmd(argv, timeout=30, env=None):
    try:
        p = subprocess.run(argv, capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL, env=env)
        return p.returncode, p.stdout, p.stderr
    except (OSError, subprocess.SubprocessError) as e:
        return None, "", str(e)


def hc_env():
    """Minimal environment whitelist for calling `hc` cleanly."""
    keep = ENV_KEEP + ["TERM", "HC_SESSION", "XDG_STATE_HOME", "HC_TERMINAL_SOCKET"]
    return {k: os.environ[k] for k in keep if os.environ.get(k)}


def hc_cmd(argv, timeout=30, hc_bin=None):
    """Run an `hc` command only when the core socket answers."""
    if not hc_core_up():
        return None, "", "hc core not running (not called: hc would start one)"
    exe = hc_bin or resolve_bin("hc")
    return run_cmd([exe, *argv[1:]], timeout=timeout, env=hc_env())


def hc_json(*args, timeout=30, hc_bin=None):
    exe = hc_bin or resolve_bin("hc")
    rc, out, _ = hc_cmd([exe, args[0], "--json", *args[1:]], timeout=timeout, hc_bin=exe)
    try:
        return rc, json.loads(out) if out.strip() else None
    except ValueError:
        return rc, None


def rpc(method, params, timeout=10):
    """Send one newline-delimited JSON-RPC call to the herdr-core Unix socket."""
    if not hc_core_up():
        raise RuntimeError("hc core not running")
    sock_path = hc_socket_path()
    s = socket.socket(socket.AF_UNIX)
    s.settimeout(timeout)
    try:
        s.connect(str(sock_path))
        s.sendall(json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode() + b"\n")
        buf = b""
        while True:
            chunk = s.recv(65536)
            if not chunk:
                raise RuntimeError(f"{method}: connection closed")
            buf += chunk
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                o = json.loads(line)
                if o.get("id") != 1:
                    continue
                if "error" in o:
                    e = RuntimeError(f"{method}: {o['error'].get('message')}")
                    e.kind = (o["error"].get("data") or {}).get("kind")
                    raise e
                return o.get("result") or {}
    finally:
        s.close()


def doc_check(v):
    """Validate and return the spaces list of the herdr-app document."""
    if v is None:
        return []
    if not isinstance(v, dict):
        raise RuntimeError("herdr-app document is not an object")
    sp = v.get("spaces")
    if sp is None:
        return []
    if not isinstance(sp, list) or not all(isinstance(s, dict) for s in sp):
        raise RuntimeError("herdr-app document: spaces is not a list of objects")
    for s in sp:
        if not isinstance(s.get("tabs", []), list):
            raise RuntimeError(f"herdr-app document: space {s.get('id')} tabs is not a list")
    return sp


def shows(spaces, addr):
    """Return True if any pane in `spaces` displays `addr`."""
    def walk(n):
        if not isinstance(n, dict):
            return False
        if n.get("type") == "block":
            return (n.get("content") or {}).get("terminal") == addr
        return any(walk(c) for c in n.get("children") or [])

    return any(walk(tab.get("root")) for s in spaces for tab in s.get("tabs") or [] if isinstance(tab, dict))


def layout_fix(spaces, sp, sp_name, sp_folder, addr, tb_name):
    """Ensure space `sp` name/folder and the tab displaying `addr` match expected labels."""
    fixes = []
    for s in spaces:
        if s.get("id") != sp:
            continue
        if sp_name and s.get("name") != sp_name:
            fixes.append(f"space name {s.get('name')!r} -> {sp_name!r}")
            s["name"] = sp_name
        if sp_folder and s.get("folder") != sp_folder:
            fixes.append(f"space folder {s.get('folder')!r} -> {sp_folder!r}")
            s["folder"] = sp_folder
    for s in spaces:
        for tab in s.get("tabs") or []:
            if isinstance(tab, dict) and shows([{"tabs": [tab]}], addr) and tab.get("name") != tb_name:
                fixes.append(f"tab name {tab.get('name')!r} -> {tb_name!r}")
                tab["name"] = tb_name
    return fixes


def layout_edit(value, addr, sp, sp_name, sp_folder, tb, tb_name):
    """Insert a tab for `addr` into space `sp` (creating the space if absent) and apply layout_fix."""
    v = copy.deepcopy(value) if isinstance(value, dict) else {}
    spaces = copy.deepcopy(doc_check(value))
    if shows(spaces, addr):
        what = "already shown"
    elif any(isinstance(x, dict) and x.get("id") == tb for s in spaces for x in s.get("tabs") or []):
        what = f"tab {tb} exists"
    else:
        node = {
            "id": tb,
            "name": tb_name,
            "root": {
                "id": tb,
                "type": "row",
                "children": [{"id": "p" + secrets.token_hex(16), "type": "block", "content": {"terminal": addr}}],
            },
        }
        for s in spaces:
            if s.get("id") == sp:
                s["tabs"] = list(s.get("tabs") or []) + [node]
                what = f"tab added to space {sp}"
                break
        else:
            spaces.append({"id": sp, "name": sp_name, "folder": sp_folder, "tabs": [node]})
            what = f"space {sp} added with the tab"
    fixes = layout_fix(spaces, sp, sp_name, sp_folder, addr, tb_name)
    if what in ("already shown",) or what.startswith("tab tb"):
        if not fixes:
            return value, what + " (names right)"
    if fixes:
        what += "; fixed: " + "; ".join(fixes)
    v["spaces"] = spaces
    return v, what


class doc_lock:
    """Serialize read-modify-write updates to the herdr-app document across tools."""

    def __init__(self, root=None):
        self.root = pathlib.Path(root) if root is not None else harness_home()

    def __enter__(self):
        path = self.root / "coord" / "hc-msg" / "herdr-app-doc.lock"
        path.parent.mkdir(parents=True, exist_ok=True)
        self.f = open(path, "a")
        fcntl.flock(self.f, fcntl.LOCK_EX)
        return self

    def __exit__(self, *a):
        fcntl.flock(self.f, fcntl.LOCK_UN)
        self.f.close()


def doc_update(edit, dry=False, root=None):
    """Locked doc.get -> edit(value) -> doc.set with conflict retries."""
    with doc_lock(root=root):
        for attempt in range(8):
            cur = rpc("doc.get", {"name": LAYOUT_DOC})
            new, what = edit(cur.get("value"))
            if dry or new is cur.get("value"):
                return cur.get("version"), new, what
            try:
                rpc("doc.set", {"name": LAYOUT_DOC, "version": cur.get("version"), "value": new})
                return cur.get("version"), new, what
            except RuntimeError as e:
                if getattr(e, "kind", None) != "conflict" or attempt == 7:
                    raise
                time.sleep(0.3)
