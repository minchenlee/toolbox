#!/usr/bin/env python3
"""agent-guard: PreToolUse hook for hc/herdr agents.

askUserQuestion: deny (AGENT-RULES rule 1). Bash with rm: log only (rule 15.1), never blocks.
Bash starting a terminal (`hc run` or `herdr agent start`) from a non-orchestrator terminal:
log only with kind "hc-run". An orchestrator is an agent whose role in roles.json is in
ORCH_ROLES and is not retired.
Sessions with no HC_TERMINAL_ID and no HERDR_PANE_ID (user sessions) are left alone.
Command inspector (with lightweight tokenizer):
  deny  `codex exec` with no stdin source (`<`, heredoc, or pipe): rule 7.
  deny  `claude ... --model <alias>`: rule 5 (full model IDs required, configured in config.json).
  deny  hard stops from a known non-orchestrator worker: `git push` to main/master or tags,
        `gh pr merge`, `gh release create`, `npm|cargo publish`, production deploys.
        Repos listed in `main_push_allowed_repos` in config.json may push main (rule 15.2).
  log   `rm -r` with targets and temp-directory classification (kind "rm-r").
  log   `hc send` / `hc keys` / `herdr pane run` / `herdr agent prompt` (kind "hc-type").
  log   outbound MCP connector tools matching settings.json (kind "connector").
Any error (unparseable command, I/O error) exits 0 with no output so the tool call is not blocked.
"""
import json
import os
import pathlib
import re
import sys
import tempfile
import time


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

from harness_config import (  # noqa: E402
    ORCH_ROLES,
    connector_ignore_prefixes,
    harness_home,
    hc_core_up,
    main_push_allowed_repos,
    model_aliases,
    resolve_bin,
)

RM = re.compile(r"(^|[;&|(\s])(sudo\s+)?rm\s")
_VAL = r"""(?:"[^"\n]*"|'[^'\n]*'|[^\s;&|()"'`])*"""
_WRAP = (r"(?:command(?:\s+-p)?|(?:[^\s;&|()\"'`]*/)?(?:sudo|env|nohup|exec|time|nice|caffeinate)(?:\s+(?:-u\s+\S+|-\S+))*"
         r"|then|do|else)")
_PRE = r"(?:(?:[A-Za-z_]\w*=" + _VAL + r"|" + _WRAP + r")\s+)*"
_VIA = (r"(?:(?:(?:\S*/)?slotq\s+run\b[^;&|\n]*?\s--\s+"
        r"""|(?:\S*/)?(?:ba|z|da|k)?sh\s+(?:-\w+\s+)*-\w*c\w*\s+["'])\s*""" + _PRE + r")?")

_PART = r"""(?:"[^"\n]*"|'[^'\n]*'|\\.|[^\s"'\\;&|()`])"""
_DIR = r"(?:" + _PART + r"""*(?:/|"[^"\n]*/"|'[^'\n]*/'))?"""


def _prog(name):
    """`name` with an optional path: hc, ~/x/hc, "/a b/hc", "$HOME"/x/hc, etc."""
    return (_DIR + r'(?:' + name + r'|"(?:[^"\n]*/)?' + name + r'"' + r"|'(?:[^'\n]*/)?" + name + r"')")


START = re.compile(r"(?:^|[;&|({`\n]|\$\()\s*" + _PRE + _VIA
                   + r"(?:" + _prog("hc") + r"\s+run|" + _prog("herdr") + r"\s+agent\s+start)"
                   + r"""(?=$|[\s;&|)"'`])""")
LOOKUP_SECONDS = 2.5


def caller():
    """Return (name, role, is_orch) for this terminal, matching ctx-handoff lookup rules."""
    import subprocess
    deadline = time.monotonic() + LOOKUP_SECONDS

    def left(most):
        t = min(most, deadline - time.monotonic())
        if t < 0.1:
            raise TimeoutError("lookup deadline")
        return t

    root = harness_home()
    roles = json.loads((root / "roles.json").read_text(encoding="utf-8"))
    if not isinstance(roles, dict):
        raise ValueError("roles.json is not an object")
    raw = os.environ.get("HC_TERMINAL_ID")
    tid = (raw or "").strip()
    if raw is not None and not tid:
        return None, None, False
    if tid:
        if not hc_core_up(timeout=left(1.0)):
            raise OSError("hc core down")
        p = subprocess.run([resolve_bin("hc", None, root), "get", tid, "--json"], capture_output=True, text=True,
                           timeout=left(LOOKUP_SECONDS), stdin=subprocess.DEVNULL)
        name = json.loads(p.stdout).get("name") if p.returncode == 0 else None
    else:
        pane = (os.environ.get("HERDR_PANE_ID") or "").strip()
        name = next((n for n, r in roles.items() if pane and isinstance(r, dict)
                     and r.get("pane") == pane and not r.get("retired")), None)
    if not isinstance(name, str) or not name.strip():
        return None, None, False
    r = roles.get(name)
    if not isinstance(r, dict):
        return name, None, False
    role = r.get("role") if isinstance(r.get("role"), str) else None
    return name, role, bool(not r.get("retired") and role in ORCH_ROLES)


# ---------- simple commands ----------
_OPS = "();<>|&\n"
_WRAPPERS = {"sudo", "env", "nohup", "exec", "time", "nice", "caffeinate", "command", "then", "do", "else", "{", "!",
             "if", "while", "until", "npx", "bunx"}
_SHELLS = {"sh", "bash", "zsh", "dash", "ksh"}
_ASSIGN = re.compile(r"^[A-Za-z_]\w*=")
_HERE = re.compile(r"""(?<!<)<<(?!<)(-?)[ \t]*(?:'([^'\n]+)'|"([^"\n]+)"|\\?([^\s'"<>|;&()\\]+))""")
_HERE_OPEN = re.compile(r"(?<!<)<<(?!<)")
_FUNC = re.compile(r"(?:^|[\s;&|])(?:function\s+[\w-]+|[\w-]+\s*\(\s*\))\s*(?:\(\s*\))?\s*[{(]")
CODEX_VALUE_OPTS = {"-C", "--cd", "-m", "--model", "-c", "--config", "-s", "--sandbox", "-p", "--profile", "-a",
                    "--ask-for-approval", "-i", "--image", "--add-dir", "--enable", "--disable", "--oss-provider"}
ALIASES = model_aliases()
MAIN_OK_REPOS = main_push_allowed_repos()
PROTECTED = {"main", "master"}
WORDS = ("codex", "--model", "rm", "hc", "herdr", "push", "gh", "publish", "deploy", "vercel")
CODEX_SUBS = {"exec", "e", "login", "logout", "mcp", "mcp-server", "app-server", "completion", "sandbox", "debug",
              "apply", "a", "resume", "fork", "cloud", "features", "review", "proto", "help"}
GIT_BUDGET = 0.6
GIT_TOTAL = 1.5
_git_state = {"spent": 0.0, "failed": False}         # failed: a lookup did not answer, so no hard stop is denied
OPEN, CLOSE = ["("], [")"]                           # markers in the list simple_commands() returns
SH_OPEN, SH_CLOSE = ["sh -c"], ["end sh -c"]         # the same for the text of `sh -c "..."` and `eval`


def _base(word):
    return word.rsplit("/", 1)[-1]


def _drop_heredoc_bodies(cmd):
    """The command without the lines of its heredoc bodies (they are text, not commands). The opener line stays."""
    out, waiting = [], []                             # waiting: [(delimiter, strip tabs)]
    for line in cmd.split("\n"):
        if waiting:
            end, tabs = waiting[0]
            if (line.lstrip("\t") if tabs else line) == end:
                waiting.pop(0)
            continue
        out.append(line)
        found = list(_HERE.finditer(line))
        if len(found) != len(_HERE_OPEN.findall(line)):
            raise ValueError("heredoc opener not modelled")       # <<'' and the like: nothing is denied
        for m in found:
            waiting.append((m.group(2) or m.group(3) or m.group(4), bool(m.group(1))))
    return "\n".join(out)


def _tokens(cmd):
    """[(text, is an operator, glued to the token before)]. Quoted or escaped operator characters are word text.
    Raises ValueError on an open quote."""
    out, i, n = [], 0, len(cmd)
    word, has, start = [], False, 0

    def flush():
        nonlocal word, has
        if has:
            out.append(("".join(word), False, start > 0 and cmd[start - 1] not in " \t\r"))
        word, has = [], False
    while i < n:
        c = cmd[i]
        if c in " \t\r":
            flush()
            i += 1
        elif c == "#" and not has and (i == 0 or cmd[i - 1] in " \t\r\n;&|("):
            while i < n and cmd[i] != "\n":           # a comment runs to the end of the line
                i += 1
        elif c in _OPS:
            flush()
            j = i
            while j < n and cmd[j] in _OPS:
                j += 1
            out.append((cmd[i:j], True, i > 0 and cmd[i - 1] not in " \t\r"))
            i = j
        else:
            if not has:
                has, start = True, i
            if c == "\\":
                if i + 1 < n:
                    word.append(cmd[i + 1])
                i += 2
            elif c == "'":
                j = cmd.find("'", i + 1)
                if j < 0:
                    raise ValueError("open quote")
                word.append(cmd[i + 1:j])
                i = j + 1
            elif c == '"':
                j = i + 1
                while j < n and cmd[j] != '"':
                    if cmd[j] == "\\" and j + 1 < n and cmd[j + 1] in '"\\$`':
                        j += 1
                    word.append(cmd[j])
                    j += 1
                if j >= n:
                    raise ValueError("open quote")
                i = j + 1
            else:
                word.append(c)
                i += 1
    flush()
    return out


def simple_commands(cmd, depth=0):
    """[(argv, has a stdin source)] for each simple command, in order, with OPEN / CLOSE where a ( ) group starts and
    ends. Raises ValueError on text that is not a readable shell command (an open quote, an unmatched bracket)."""
    text = _drop_heredoc_bodies(cmd.replace("\\\n", ""))                # the shell drops a backslash-newline
    if _FUNC.search(text):
        raise ValueError("function definition not modelled")      # its body does not run now: nothing is denied
    toks = _tokens(text)
    out, argv, stdin, skip = [], [], False, False
    pipes = [False]                                   # per ( ) level: is this level's stdin a pipe
    piped = False                                     # the command being read is fed by a pipe

    def close():
        nonlocal argv, stdin
        if argv:
            out.extend(_unwrap(argv, stdin or piped or pipes[-1], depth))
        argv, stdin = [], False
    for text, is_op, glued in toks:
        if not is_op:
            if skip:
                skip = False
            else:
                argv.append(text)
            continue
        fd = None
        if glued and argv and argv[-1].isdigit() and text[0] in "<>":      # 2>file, 3<file: a descriptor number
            fd = int(argv.pop())
        k = 0
        while k < len(text):
            c = text[k]
            if c in "<>":
                m = k
                while m < len(text) and text[m] in "<>&|":
                    m += 1
                if c == "<" and fd in (None, 0) and not text.startswith("<(", k):
                    stdin = True
                if text.startswith("(", m):           # <( or >( : a process substitution, read as a group
                    close()
                    pipes.append(False)
                    out.append(OPEN)
                    m += 1
                else:
                    skip = True                       # the next word is the target
                k, fd = m, None
            elif c == "(":
                close()
                pipes.append(piped or pipes[-1])
                piped = False
                out.append(OPEN)
                k += 1
            elif c == ")":
                close()
                if len(pipes) == 1:
                    raise ValueError("unmatched )")
                pipes.pop()
                piped = False
                out.append(CLOSE)
                k += 1
            elif c == "|":
                close()
                two = text.startswith("||", k)
                piped = not two
                k += 2 if two or text.startswith("|&", k) else 1
            elif c == "\n" and not argv:             # a new line right after | && || or ; : the command goes on
                k += 1
            else:                                     # ; & && and a new line
                close()
                piped = False
                k += 1
    if skip or (not argv and toks and toks[-1][1] and toks[-1][0].rstrip("\n").endswith(("&&", "||", "|"))):
        raise ValueError("incomplete command")                    # `a &&` or `a >` with nothing after it
    close()
    if len(pipes) != 1:
        raise ValueError("unmatched (")
    return out


def _strip(argv):
    """argv without leading VAR=value and wrapper words (sudo -n, env -u X, npx ...). `command -v` looks a name up:
    it runs nothing, so the result is empty."""
    i = 0
    while i < len(argv):
        w = argv[i]
        if _ASSIGN.match(w):
            i += 1
        elif _base(w) in _WRAPPERS:
            name = _base(w)
            i += 1
            while i < len(argv) and argv[i].startswith("-"):
                if name == "command" and not argv[i].startswith("--") and ("v" in argv[i] or "V" in argv[i]):
                    return []
                i += 2 if argv[i] == "-u" else 1
        else:
            break
    return argv[i:]


def _unwrap(argv, stdin, depth):
    """Read through `slotq run ... --`, `sh -c "..."` and `eval "..."`. A nested command that cannot be read raises."""
    argv = _strip(argv)
    if not argv:
        return []
    prog = _base(argv[0])
    if prog == "slotq" and "run" in argv[1:2] and "--" in argv:
        return _unwrap(argv[argv.index("--") + 1:], stdin, depth)
    inner = None
    if prog in _SHELLS:
        j, noexec = 1, False
        while j < len(argv):                          # only the shell's own options, before the first plain word
            w = argv[j]
            if w in ("-o", "+o"):
                noexec = noexec or argv[j + 1:j + 2] == ["noexec"]
                j += 2
            elif w.startswith("--") and len(w) > 2:
                j += 1
            elif w.startswith("-") and len(w) > 1 and w != "--":
                noexec = noexec or "n" in w
                if "c" in w:
                    if noexec or any("n" in x for x in argv[j + 1:] if x.startswith("-") and not x.startswith("--")):
                        return []                     # bash -n -c: a syntax check, nothing runs
                    if j + 1 < len(argv):
                        inner = argv[j + 1]
                    break
                j += 1
            else:
                break
    elif prog == "eval" and len(argv) > 1:
        inner = " ".join(argv[1:])
    if inner is not None:
        if depth >= 3:
            raise ValueError("too deep")
        return [SH_OPEN] + [x if isinstance(x, list) else (x[0], x[1] or stdin)
                            for x in simple_commands(inner, depth + 1)] + [SH_CLOSE]
    return [(argv, stdin)]


def _is_temp(path, cwd):
    """True / False, or None when the path has shell variables ($VAR) or cannot be resolved."""
    if not path or "$" in path or "`" in path:
        return None
    p = os.path.expanduser(path)
    if not os.path.isabs(p):
        if not cwd:
            return None
        p = os.path.join(cwd, p)
    p = os.path.normpath(p)
    roots = ["/tmp", "/private/tmp", "/var/folders", "/private/var/folders", os.path.normpath(tempfile.gettempdir())]
    if os.environ.get("TMPDIR"):
        roots.append(os.path.normpath(os.environ["TMPDIR"]))
    return any(p.startswith(r + "/") for r in roots) or "/scratchpad/" in p + "/"


def _git(cwd, *args):
    """One line from git in cwd, or None."""
    import subprocess
    left = GIT_TOTAL - _git_state["spent"]
    if left < 0.1:
        _git_state["failed"] = True
        return None
    t0 = time.monotonic()
    try:
        r = subprocess.run(["git", "-C", cwd, *args], capture_output=True, text=True, timeout=min(GIT_BUDGET, left),
                           stdin=subprocess.DEVNULL)
        return (r.stdout.strip() or None) if r.returncode == 0 else None
    except subprocess.TimeoutExpired:
        _git_state["failed"] = True
        return None
    except Exception:
        return None
    finally:
        _git_state["spent"] += time.monotonic() - t0


def _branch(cwd):
    return _git(cwd, "symbolic-ref", "--short", "HEAD")


def _repo(cwd):
    top = _git(cwd, "rev-parse", "--show-toplevel")
    return _base(top) if top else None


_doubt = []


def _git_push(argv, cwd):
    """(what is pushed, the folder) when `git ... push ...` updates main/master or pushes tags, else None."""
    i, n = 1, len(argv)
    while i < n and argv[i].startswith("-"):
        if argv[i] == "-C" and i + 1 < n:
            cwd = os.path.normpath(os.path.join(cwd or "", os.path.expanduser(argv[i + 1])))
            if "$" in argv[i + 1] or "`" in argv[i + 1]:
                _doubt.append("git -C with a variable")
        i += 2 if argv[i] in ("-C", "-c", "--git-dir", "--work-tree") else 1
    if i >= n or argv[i] != "push":
        return None
    rest = argv[i + 1:]
    flags = [w for w in rest if w.startswith("-")]
    if any(f in ("--dry-run", "--help") or (not f.startswith("--") and ("n" in f or "h" in f)) for f in flags):
        return None
    pos = [w for j, w in enumerate(rest) if not w.startswith("-")
           and not (j and rest[j - 1] in ("-o", "--push-option", "--repo", "--receive-pack", "--exec"))]
    wide = next((f for f in flags if f in ("--tags", "--mirror", "--all", "--branches", "--follow-tags")), None)
    if wide:
        return wide, cwd
    specs = pos[1:]
    if not specs:
        b = _branch(cwd) if cwd else None
        _doubt.append("branch read before the command runs")
        return (b, cwd) if b in PROTECTED else None
    if specs[0] == "tag":
        return " ".join(specs[:2]), cwd
    hits = []
    for spec in specs:
        dst = spec.lstrip("+").rsplit(":", 1)[-1]
        if dst.startswith("refs/tags/"):
            return spec, cwd
        if dst.startswith("refs/heads/"):
            dst = dst[len("refs/heads/"):]
        if dst in ("HEAD", "@"):
            dst = _branch(cwd) if cwd else None
            _doubt.append("branch read before the command runs")
        if dst in PROTECTED:
            hits.append(dst)
    if hits:
        return ("master" if "master" in hits else hits[0]), cwd
    return None


def _hard_stop(argv, cwd, main_ok_repos=None):
    """(label, repo folder name or None) when the command is a hard stop of rule 15, else None."""
    allowed_main = main_ok_repos if main_ok_repos is not None else MAIN_OK_REPOS
    prog, rest = _base(argv[0]), argv[1:]
    words = [w for j, w in enumerate(rest) if not w.startswith("-") and not (j and rest[j - 1] in ("-R", "--repo"))]
    if prog == "git":
        hit = _git_push(argv, cwd)
        if hit:
            repo = _repo(hit[1]) if hit[1] else None
            if hit[0] == "main" and repo in allowed_main:
                return None
            return f"git push {hit[0]}", repo
        return None
    if "--help" in rest or "-h" in rest or any(w.startswith("--dry-run") for w in rest):
        return None
    if prog == "gh" and words[:2] in (["pr", "merge"], ["release", "create"]):
        return "gh " + " ".join(words[:2]), None
    if prog in ("npm", "pnpm", "yarn", "cargo") and words[:1] == ["publish"]:
        return f"{prog} publish", None
    if prog == "wrangler" and words[:1] in (["deploy"], ["publish"]):
        env = next((rest[j + 1] for j, w in enumerate(rest[:-1]) if w in ("--env", "-e")), None) or \
            next((w.split("=", 1)[1] for w in rest if w.startswith("--env=")), None)
        if any(w in ("--config", "-c") or w.startswith("--config=") for w in rest):
            _doubt.append("wrangler --config")
        return ("wrangler deploy", None) if env in (None, "production", "prod") else None
    if prog in ("vercel", "netlify") and "--prod" in rest and words[:1] not in (["build"], ["pull"], ["dev"]):
        return f"{prog} --prod", None
    return None


def _model_args(argv):
    """The arguments of a `claude` this command starts (directly, or through `hc run ... -- claude ...` /
    `herdr agent start --kind claude ... -- ...`), else None."""
    prog, rest = _base(argv[0]), argv[1:]
    if prog == "claude":
        return rest[:rest.index("--")] if "--" in rest else rest
    if prog in ("hc", "herdr") and "--" in rest:
        tail = rest[rest.index("--") + 1:]
        if prog == "herdr":
            head = rest[:rest.index("--")]
            return tail if any(w == "--kind" and head[j + 1:j + 2] == ["claude"] for j, w in enumerate(head)) else None
        sub = _strip(tail)
        if not sub or _base(sub[0]) != "claude":
            return None
        return sub[1:sub.index("--")] if "--" in sub else sub[1:]
    return None


def inspect(cmd, cwd):
    """(denies, findings). denies: [(kind, reason)] that hold for every caller; findings: [dict] to log, where a
    finding with "hard" is denied later when the caller is known to be a worker.
    Raises ValueError when the command cannot be parsed: nothing is denied."""
    denies, finds = [], []
    if not any(w in cmd for w in WORDS):
        return denies, finds
    root = harness_home()
    aliases = model_aliases(root)
    main_ok = main_push_allowed_repos(root)
    dirs = [cwd]
    been = [cwd]
    parens = 0
    items = simple_commands(cmd)
    fed = bool(re.search(r"(?:^|[\s;&|])exec\s+(?:0?<)|\}\s*(?:0?<|\|)", cmd))
    for item in items:
        if item is OPEN or item is SH_OPEN:
            dirs.append(dirs[-1])
            parens += item is OPEN
            continue
        if item is CLOSE or item is SH_CLOSE:
            if len(dirs) > 1:
                dirs.pop()
            parens -= item is CLOSE
            continue
        argv, stdin = item
        prog, rest = _base(argv[0]), argv[1:]
        here = dirs[-1]
        if prog == "cd":
            if len(argv) == 2 and "$" not in argv[1] and here:
                dirs[-1] = os.path.normpath(os.path.join(here, os.path.expanduser(argv[1])))
            else:
                dirs[-1] = None
            been.append(dirs[-1])
        elif prog == "codex":
            sub = next((w for j, w in enumerate(rest) if w in CODEX_SUBS and not (j and rest[j - 1] in CODEX_VALUE_OPTS)),
                       None)
            if sub in ("exec", "e") and not stdin and parens == 0 and not fed and "--help" not in rest and "-h" not in rest:
                denies.append(
                    (
                        "codex-stdin",
                        "AGENT-RULES rule 7: codex exec without stdin blocks waiting for keyboard input. "
                        "Redirect stdin explicitly (for example, append `< /dev/null`).",
                    )
                )
        elif prog == "rm":
            opts = rest[:rest.index("--")] if "--" in rest else rest
            flags = "".join(w[1:] for w in opts if w.startswith("-") and not w.startswith("--"))
            if "r" in flags or "R" in flags or "--recursive" in opts:
                targets = [w for w in opts if not w.startswith("-")] + (rest[rest.index("--") + 1:] if "--" in rest else [])
                temp = [_is_temp(t, here) for t in targets]
                finds.append({"kind": "rm-r", "targets": targets[:20],
                              "tempEach": ["yes" if x else "unknown" if x is None else "no" for x in temp[:20]],
                              "temp": "all" if temp and all(x is True for x in temp)
                              else "unknown" if all(x is not False for x in temp) else "no"})
        elif (prog == "hc" and rest[:1] in (["send"], ["keys"]) and "--help" not in rest and "-h" not in rest) or \
                (prog == "herdr" and rest[:2] in (["pane", "run"], ["agent", "prompt"])):
            finds.append({"kind": "hc-type", "sub": " ".join(rest[:2 if prog == "herdr" else 1])})
        else:
            del _doubt[:]
            hit = _hard_stop(argv, here, main_ok)
            if hit:
                moves = any(not isinstance(x, list) and _base(x[0][0]) == "git" and
                            any(w in ("switch", "checkout", "branch", "worktree") for w in x[0][1:4])
                            for x in items)
                sure = not [d for d in _doubt if moves or not d.startswith("branch")]
                if prog in ("npm", "pnpm", "yarn") and "dry_run" in cmd.lower():
                    sure = False
                if hit[0] == "git push main" and len(been) > 1:
                    sure = sure and all(d and _repo(d) not in main_ok for d in been) and not _git_state["failed"]
                if prog == "wrangler" and "CLOUDFLARE_ENV" in cmd:
                    sure = False
                finds.append({"kind": "hard-stop", "what": hit[0], "repo": hit[1], "hard": sure})
        margs = _model_args(argv)
        for j, w in enumerate(margs or []):
            val = margs[j + 1] if w == "--model" and j + 1 < len(margs) else w[8:] if w.startswith("--model=") else None
            if val in aliases:
                denies.append(
                    (
                        "model-alias",
                        f"AGENT-RULES rule 5: pass the full model ID, not an alias. Replace `--model {val}` "
                        f"with `--model {aliases[val]}`.",
                    )
                )
    return denies, finds


def main():
    who = os.environ.get("HC_TERMINAL_ID") or os.environ.get("HERDR_PANE_ID")
    if not who:
        return
    p = json.load(sys.stdin)
    tool = p.get("tool_name")
    ts = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    root = harness_home()
    old = {"ts": ts, "who": who, "tool": tool, "cwd": p.get("cwd")}
    recs, deny = [], None
    if tool == "AskUserQuestion":
        recs.append(dict(old, cmd=(p.get("tool_input") or {}).get("command", "")[:300]))
        deny = "AGENT-RULES rule 1: agents must not use interactive prompt dialogs. Ask the user via `ticket ask`."
    elif isinstance(tool, str) and tool.startswith("mcp__"):
        ignore_prefixes = connector_ignore_prefixes(root)
        if not any(x in tool for x in ignore_prefixes):
            recs.append({"ts": ts, "who": who, "tool": tool, "kind": "connector", "cwd": p.get("cwd")})
    elif tool == "Bash":
        cmd = (p.get("tool_input") or {}).get("command") or ""
        if RM.search(cmd):
            recs.append(dict(old, cmd=cmd[:300]))
        try:
            denies, finds = inspect(cmd, p.get("cwd"))
        except Exception:
            denies, finds = [], []
        started = bool(START.search(cmd.replace("\\\n", " ")))
        name = role = None
        orch = known = False
        if started or any(f["kind"] in ("hard-stop", "hc-type") for f in finds):
            try:
                name, role, orch = caller()
                known = bool(name and isinstance(role, str) and role.strip() and role not in ORCH_ROLES)
            except Exception:
                name, role, orch = None, None, False
        if started and not orch:
            recs.append({"ts": ts, "who": who, "tool": tool, "kind": "hc-run", "name": name, "role": role,
                         "cwd": p.get("cwd"), "cmd": cmd[:200]})
        for kind, reason in denies:
            recs.append({"ts": ts, "who": who, "tool": tool, "kind": kind, "action": "deny", "cwd": p.get("cwd"),
                         "cmd": cmd[:300]})
            deny = deny or reason
        for f in finds:
            hard = f.pop("hard", False)
            action = "log"
            if hard and known and not orch and not _git_state["failed"]:
                action = "deny"
                deny = deny or (
                    f"AGENT-RULES rule 15: {f['what']} is a hard stop that workers cannot run directly. "
                    f"Report the branch and commit to your lead (`herdr-send <lead> --kind report`) so they can "
                    f"confirm with the user."
                )
            rec = {"ts": ts, "who": who, "tool": tool, "action": action, "cwd": p.get("cwd"), "cmd": cmd[:300]}
            if f["kind"] in ("hard-stop", "hc-type"):
                rec.update(name=name, role=role)
            recs.append(dict(rec, **f))
    if not recs:
        return
    log = pathlib.Path(os.environ.get("AGENT_GUARD_LOG") or root / "coord/agent-guard/log.jsonl")
    log.parent.mkdir(parents=True, exist_ok=True)
    with log.open("ab") as f:
        f.write("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in recs).encode("utf-8", "backslashreplace"))
    if deny:
        sys.stdout.write(json.dumps({"hookSpecificOutput": {
            "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": deny}},
            ensure_ascii=False) + "\n")


if __name__ == "__main__":
    try:
        main()
    except Exception:
        pass
    sys.exit(0)
