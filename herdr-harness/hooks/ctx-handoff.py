#!/usr/bin/env python3
"""ctx-handoff: Claude Code hook (Stop, PostToolUse, PreCompact, SessionStart) tracking context size of herdr agents.

Context = usage of the last main-chain assistant message in the transcript:
          input_tokens + cache_read_input_tokens + cache_creation_input_tokens.

Active only for terminals mapped to a non-retired agent in $HERDR_HARNESS_HOME/roles.json.
In an hc terminal (HC_TERMINAL_ID set), resolves via `hc get $HC_TERMINAL_ID` and ignores HERDR_PANE_ID.
Otherwise resolves via HERDR_PANE_ID (matching roles.json or `herdr agent list`).

Default behavior: logs each turn to $CTX_HANDOFF_LOG_DIR/ctx.jsonl.
When config (`$CTX_HANDOFF_CONFIG`, else `$HERDR_HARNESS_HOME/ctx-handoff.json`, else `$CTX_HANDOFF_STATE_DIR/config.json`)
has `"enabled": true`:
  Stop / PostToolUse: blocks with handoff instructions once context >= threshold (per-agent or worker/orch),
                      or once >= note_threshold with a 3-line compaction note prompt.
                      When Stop observes a fresh handoff written after crossing, flags
                      $HERDR_HARNESS_HOME/messages/ctx-restart/<agent>.json for herdr-watch.
  PreCompact:         if no fresh handoff exists, synthesizes a mechanical handoff from the transcript
                      (putting the agent's 3-line note at the top if present).
  SessionStart:       on source clear|compact with a fresh handoff, injects it as additionalContext.

Env overrides:
  CTX_HANDOFF_LOG_DIR     default $HERDR_HARNESS_HOME/logs/ctx-handoff
  CTX_HANDOFF_STATE_DIR   default $HERDR_HARNESS_HOME/coord/ctx-handoff
  CTX_HANDOFF_CONFIG      default $HERDR_HARNESS_HOME/ctx-handoff.json
  CTX_HANDOFF_NO_HERDR=1  skip `hc get` / `herdr agent list` calls (roles.json pane match only)
  CTX_HANDOFF_NOW         override ISO timestamp for testing

Never blocks a session on error: any exception exits 0 with no output.
"""
import datetime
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

from harness_config import ORCH_ROLES, harness_home, hc_core_up, resolve_bin  # noqa: E402

ROOT = harness_home()
LOG_DIR = pathlib.Path(os.environ.get("CTX_HANDOFF_LOG_DIR") or ROOT / "logs/ctx-handoff")
STATE_DIR = pathlib.Path(os.environ.get("CTX_HANDOFF_STATE_DIR") or ROOT / "coord/ctx-handoff")
TAIL_BYTES = 4 * 1024 * 1024


def now():
    t = os.environ.get("CTX_HANDOFF_NOW")
    return datetime.datetime.fromisoformat(t) if t else datetime.datetime.now().astimezone()


def load_json(path, default):
    try:
        return json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return default


def config():
    explicit = os.environ.get("CTX_HANDOFF_CONFIG")
    if explicit:
        c = load_json(explicit, {})
        return c if isinstance(c, dict) else {}
    primary = ROOT / "ctx-handoff.json"
    if primary.exists():
        c = load_json(primary, {})
        return c if isinstance(c, dict) else {}
    c = load_json(STATE_DIR / "config.json", {})
    return c if isinstance(c, dict) else {}


def here():
    """This terminal's key for flags and logs: 'hc:<address>' in hc, else the herdr pane id, else None."""
    tid = os.environ.get("HC_TERMINAL_ID", "").strip()
    return f"hc:{tid}" if tid else os.environ.get("HERDR_PANE_ID")


def hc_agent(tid, roles):
    """Return (name, roles entry) for this hc terminal, or None. Never falls back to herdr."""
    if os.environ.get("CTX_HANDOFF_NO_HERDR") or not hc_core_up():
        return None
    try:
        p = subprocess.run(
            [resolve_bin("hc", None, ROOT), "get", tid, "--json"],
            capture_output=True,
            text=True,
            timeout=3,
            stdin=subprocess.DEVNULL,
        )
        name = json.loads(p.stdout).get("name") if p.returncode == 0 else None
    except (OSError, ValueError, AttributeError, subprocess.SubprocessError):
        return None
    r = roles.get(name) if name else None
    return (name, r) if isinstance(r, dict) and not r.get("retired") else None


def herdr_agent():
    """Return (name, roles entry) for this terminal (hc first, then herdr pane), or None."""
    roles = load_json(ROOT / "roles.json", {})
    if not isinstance(roles, dict):
        return None
    tid = os.environ.get("HC_TERMINAL_ID", "").strip()
    if tid:
        return hc_agent(tid, roles)
    pane = os.environ.get("HERDR_PANE_ID")
    if not pane:
        return None
    for name, r in roles.items():
        if isinstance(r, dict) and r.get("pane") == pane and not r.get("retired"):
            return name, r
    if os.environ.get("CTX_HANDOFF_NO_HERDR"):
        return None
    try:
        p = subprocess.run([resolve_bin("herdr", None, ROOT), "agent", "list"], capture_output=True, text=True, timeout=3)
        for a in json.loads(p.stdout)["result"]["agents"]:
            if a.get("pane_id") == pane and a.get("name") in roles and not roles[a["name"]].get("retired"):
                return a["name"], roles[a["name"]]
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        pass
    return None


def last_usage(transcript):
    """Usage dict of the last main-chain assistant message that has real usage, or None."""
    try:
        with open(transcript, "rb") as f:
            f.seek(0, os.SEEK_END)
            size = f.tell()
            f.seek(max(0, size - TAIL_BYTES))
            lines = f.read().splitlines()
    except (OSError, TypeError):
        return None
    for raw in reversed(lines):
        if b'"assistant"' not in raw or b'"usage"' not in raw:
            continue
        try:
            d = json.loads(raw)
        except ValueError:
            continue
        if d.get("type") != "assistant" or d.get("isSidechain"):
            continue
        m = d.get("message") or {}
        u = m.get("usage")
        if not isinstance(u, dict) or m.get("model") == "<synthetic>":
            continue
        parts = [int(u.get(k) or 0) for k in ("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens")]
        if not any(parts):
            continue
        return {
            "input": parts[0],
            "cache_read": parts[1],
            "cache_creation": parts[2],
            "context": sum(parts),
            "model": m.get("model"),
        }
    return None


def log_row(row):
    LOG_DIR.mkdir(parents=True, exist_ok=True)
    with open(LOG_DIR / "ctx.jsonl", "a", encoding="utf-8") as f:
        f.write(json.dumps(row, ensure_ascii=False) + "\n")


def epoch_now():
    return now().timestamp()


def iso(t):
    return datetime.datetime.fromtimestamp(t).astimezone().isoformat(timespec="seconds")


def write_json(path, obj):
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(obj, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    os.replace(tmp, path)


def mtime(path):
    try:
        return path.stat().st_mtime
    except OSError:
        return None


FIELDS = ("Goal", "Completed + Evidence", "Remaining", "Next Steps", "Tickets", "Files Modified")


def block_reason(name, ctx, th, handoff):
    rel = f"handoffs/{name}.md"
    return (
        f"[ctx-handoff] Context reached {ctx:,} tokens (threshold {th:,}). Write a handoff now, then stop:\n"
        f"1. Write {handoff} ({rel}) with these 6 sections: " + ", ".join(f"## {f}" for f in FIELDS) + ". "
        "Include concrete evidence for completed work (sha/path/test output) and full paths for modified files.\n"
        f'2. Run `ticket put <ticket-id> --note "context handoff: {rel}"`.\n'
        "3. Stop so the supervisor can /clear and resume cleanly from your handoff file."
    )


NOTE_FIELDS = ("Next Steps", "Files Modified", "Unpushed Commits")


def note_path(name):
    return ROOT / "handoffs" / f"{name}.note.md"


def note_reason(name, ctx, event):
    then = " Stop once written." if event == "Stop" else " Continue working once written."
    return (
        f"[ctx-handoff] Context reached {ctx:,} tokens (approaching auto-compaction). First write 3 lines to "
        f"{note_path(name)}: " + " / ".join(f"{f}: ..." for f in NOTE_FIELDS) + ". "
        "Check unpushed commits with `git log @{u}..` (write 'none' if clean). The next compacted session "
        "reads these 3 lines first." + then
    )


def note_check(payload, name, u, cfg, event):
    """Ask once per compaction cycle for the 3-line note. Return True when blocked."""
    th = cfg.get("note_threshold")
    if not u or not isinstance(th, int) or u["context"] < th or payload.get("stop_hook_active"):
        return False
    np_ = STATE_DIR / "notes" / f"{safe_sid(payload)}.json"
    if np_.exists() or session_path(payload).exists():
        return False
    write_json(np_, {"agent": name, "asked_at": epoch_now(), "context": u["context"]})
    print(json.dumps({"decision": "block", "reason": note_reason(name, u["context"], event)}, ensure_ascii=False))
    return True


def safe_sid(payload):
    return re.sub(r"[^A-Za-z0-9_.-]", "_", payload.get("session_id") or "unknown")


def session_path(payload):
    return STATE_DIR / "sessions" / f"{safe_sid(payload)}.json"


def post_tool_due(payload):
    """PostToolUse gate: agent terminal, enabled config, no crossing yet, throttle elapsed."""
    if not here():
        return False
    cfg = config()
    if not cfg.get("enabled") or session_path(payload).exists():
        return False
    p = STATE_DIR / "post" / f"{safe_sid(payload)}.json"
    t = epoch_now()
    last = load_json(p, {}).get("checked_at")
    if isinstance(last, (int, float)) and t - last < float(cfg.get("post_tool_every_seconds") or 60):
        return False
    write_json(p, {"checked_at": t})
    return True


def threshold(cfg, name, kind):
    """Per-agent override from `agent_thresholds` wins over the kind threshold."""
    per = cfg.get("agent_thresholds") or {}
    return per[name] if name in per else (cfg.get("thresholds") or {}).get(kind)


def cross(payload, name, kind, u, th, via):
    write_json(
        session_path(payload),
        {
            "agent": name,
            "kind": kind,
            "context": u["context"],
            "threshold": th,
            "crossed_at": epoch_now(),
            "flagged": False,
            "via": via,
        },
    )
    print(
        json.dumps(
            {"decision": "block", "reason": block_reason(name, u["context"], th, ROOT / "handoffs" / f"{name}.md")},
            ensure_ascii=False,
        )
    )


def on_post_tool(payload, name, kind, u, cfg):
    th = threshold(cfg, name, kind)
    if not (isinstance(th, int) and u and u["context"] >= th) and note_check(payload, name, u, cfg, "PostToolUse"):
        return
    if u and isinstance(th, int) and u["context"] >= th and not session_path(payload).exists():
        cross(payload, name, kind, u, th, "PostToolUse")


def on_stop(payload, name, r, kind, u, cfg):
    sid = payload.get("session_id") or "unknown"
    sp = session_path(payload)
    st = load_json(sp, None)
    handoff = ROOT / "handoffs" / f"{name}.md"
    if isinstance(st, dict):
        written = (mtime(handoff) or 0) > st.get("crossed_at", 0)
        if (
            st.get("via") == "PostToolUse"
            and not written
            and not st.get("stop_asked")
            and not payload.get("stop_hook_active")
        ):
            st["stop_asked"] = True
            write_json(sp, st)
            ctx = u["context"] if u else st.get("context")
            print(
                json.dumps(
                    {"decision": "block", "reason": block_reason(name, ctx, st.get("threshold"), handoff)},
                    ensure_ascii=False,
                )
            )
            return
        if not st.get("flagged") and written:
            t = epoch_now()
            write_json(
                ROOT / "messages/ctx-restart" / f"{name}.json",
                {
                    "agent": name,
                    "role": r.get("role"),
                    "kind": kind,
                    "pane": here(),
                    "session_id": sid,
                    "handoff": str(handoff),
                    "context": st.get("context"),
                    "crossed_at": iso(st.get("crossed_at", t)),
                    "flagged_at": iso(t),
                    "state": "pending",
                },
            )
            st["flagged"] = True
            write_json(sp, st)
        return
    th = threshold(cfg, name, kind)
    if not u or not isinstance(th, int) or u["context"] < th or payload.get("stop_hook_active"):
        note_check(payload, name, u, cfg, "Stop")
        return
    cross(payload, name, kind, u, th, "Stop")


def text_of(content):
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(b.get("text", "") for b in content if isinstance(b, dict) and b.get("type") == "text")
    return ""


def transcript_rows(path, head=False):
    try:
        with open(path, "rb") as f:
            if head:
                data = f.read(512 * 1024)
            else:
                f.seek(0, os.SEEK_END)
                f.seek(max(0, f.tell() - TAIL_BYTES))
                data = f.read()
    except (OSError, TypeError):
        return []
    rows = []
    for raw in data.splitlines():
        try:
            d = json.loads(raw)
        except ValueError:
            continue
        if isinstance(d, dict) and not d.get("isSidechain"):
            rows.append(d)
    return rows


def user_prompts(rows):
    out = []
    for d in rows:
        if d.get("type") == "user" and not d.get("isMeta"):
            c = (d.get("message") or {}).get("content")
            t = (
                text_of(c)
                if not (isinstance(c, list) and any(isinstance(b, dict) and b.get("type") == "tool_result" for b in c))
                else ""
            )
            if t.strip() and not t.lstrip().startswith("<"):
                out.append(t.strip())
    return out


def clip(t, n):
    t = t.strip()
    return t if len(t) <= n else t[:n] + "..."


def mechanical_handoff(name, payload):
    path = payload.get("transcript_path")
    rows = transcript_rows(path)
    first = user_prompts(transcript_rows(path, head=True))
    prompts = user_prompts(rows)
    said, files, tickets = [], [], []
    for d in rows:
        if d.get("type") != "assistant":
            continue
        for b in (d.get("message") or {}).get("content") or []:
            if not isinstance(b, dict):
                continue
            if b.get("type") == "text" and b.get("text", "").strip():
                said.append(b["text"].strip())
            elif b.get("type") == "tool_use":
                inp = b.get("input") or {}
                fp = inp.get("file_path") or inp.get("notebook_path")
                if b.get("name") in ("Edit", "Write", "NotebookEdit", "MultiEdit") and fp:
                    files.append(fp)
                cmd = inp.get("command") or ""
                tickets += re.findall(r"\bticket\s+(?:put|ask|answered|show)\s+([a-z0-9][a-z0-9-]+)", cmd)
                tickets += re.findall(r"--ticket\s+([a-z0-9][a-z0-9-]+)", cmd)
    uniq = lambda xs: list(dict.fromkeys(xs))
    note = []
    asked = load_json(STATE_DIR / "notes" / f"{safe_sid(payload)}.json", {}).get("asked_at")
    m = mtime(note_path(name))
    if asked and m and m >= asked - 5:
        note = [
            "## Agent-Written 3-Line Note (authoritative; read first)",
            note_path(name).read_text(encoding="utf-8", errors="replace").strip()[:3000],
            "",
        ]
    notice = (
        "> The 3-line note above was written by the agent; remaining sections were mechanically extracted "
        "from the transcript and may be incomplete. Verify before acting."
        if note
        else "> Generated mechanically from the transcript (agent did not write a manual handoff). "
        "Verify details before acting."
    )
    lines = (
        [
            f"# Handoff: {name} (auto-generated, PreCompact {payload.get('trigger') or ''}, {now().isoformat(timespec='seconds')})",
            "",
            notice,
            "",
        ]
        + note
        + [
            "## Goal",
            clip(first[0], 2000) if first else "(first user message not found)",
            "",
            "## Completed + Evidence",
        ]
        + [f"- {clip(x, 600)}" for x in said[-3:]]
        + [
            "",
            "## Remaining",
            "(Auto-generated; check Next Steps and recent turns below.)",
            "",
            "## Next Steps",
            "Last user message:",
            clip(prompts[-1], 1500) if prompts else "(none)",
            "",
            "Last assistant message:",
            clip(said[-1], 1500) if said else "(none)",
            "",
            "## Tickets",
        ]
        + ([f"- {x}" for x in uniq(tickets)] or ["(none found)"])
        + ["", "## Files Modified"]
        + ([f"- {x}" for x in uniq(files)[-20:]] or ["(none found)"])
        + [""]
    )
    h = ROOT / "handoffs" / f"{name}.md"
    h.parent.mkdir(parents=True, exist_ok=True)
    h.write_text("\n".join(lines), encoding="utf-8")


def on_precompact(payload, name, cfg):
    h = ROOT / "handoffs" / f"{name}.md"
    m = mtime(h)
    if m is None or epoch_now() - m >= 60 * float(cfg.get("handoff_fresh_minutes") or 60):
        mechanical_handoff(name, payload)
    try:
        (STATE_DIR / "notes" / f"{safe_sid(payload)}.json").unlink()
    except OSError:
        pass


def on_session_start(payload, name, cfg):
    if payload.get("source") not in ("clear", "compact"):
        return
    h = ROOT / "handoffs" / f"{name}.md"
    m = mtime(h)
    if m is None:
        return
    age = epoch_now() - m
    if age > 3600 * float(cfg.get("inject_max_age_hours") or 24):
        return
    body = h.read_text(encoding="utf-8", errors="replace")[:20000]
    text = (
        f"[ctx-handoff] Previous session handoff handoffs/{name}.md ({h}, written {int(age // 60)}m ago). "
        f"Read this first and resume from Next Steps; verify any uncertain facts.\n\n{body}"
    )
    print(
        json.dumps(
            {"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": text}},
            ensure_ascii=False,
        )
    )


def main():
    payload = json.loads(sys.stdin.read() or "{}")
    event = payload.get("hook_event_name")
    if event == "PostToolUse" and not post_tool_due(payload):
        return
    who = herdr_agent()
    if not who:
        return
    name, r = who
    role = r.get("role")
    kind = "orch" if role in ORCH_ROLES else "worker"
    u = last_usage(payload.get("transcript_path"))
    if u:
        log_row(
            {
                "ts": now().isoformat(timespec="seconds"),
                "event": event,
                "agent": name,
                "role": role,
                "kind": kind,
                "session_id": payload.get("session_id"),
                **u,
            }
        )
    cfg = config()
    if not cfg.get("enabled"):
        return
    if event == "Stop":
        on_stop(payload, name, r, kind, u, cfg)
    elif event == "PostToolUse":
        on_post_tool(payload, name, kind, u, cfg)
    elif event == "PreCompact":
        on_precompact(payload, name, cfg)
    elif event == "SessionStart":
        on_session_start(payload, name, cfg)


if __name__ == "__main__":
    try:
        main()
    except Exception:
        pass
    sys.exit(0)
