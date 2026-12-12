"""Sanitization and public-release hygiene tests across herdr-harness and slotq."""

import pathlib
import re
import unittest

TOOLBOX_ROOT = pathlib.Path(__file__).resolve().parents[2]
SCAN_DIRS = [TOOLBOX_ROOT / "herdr-harness", TOOLBOX_ROOT / "slotq"]
README_FILES = {
    TOOLBOX_ROOT / "README.md",
    TOOLBOX_ROOT / "herdr-harness" / "README.md",
    TOOLBOX_ROOT / "slotq" / "README.md",
}

SKIP_DIRS = {".git", "__pycache__", "target", "node_modules", ".pytest_cache"}
CJK_AND_LINE_SEP_RE = re.compile(
    r"[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff\u3000-\u303f\uff00-\uffef\u2028\u2029]"
)
LINE_SEP_RE = re.compile(r"[\u2028\u2029]")


def _build_forbidden_regex():
    raw_terms = [
        "/Users/" + "limin" + "chen",
        "alf" + "red-status",
        r"\b" + "limin" + "chen" + r"\b",
        r"\b" + "alf" + "red" + r"\b",
        "ALF" + "RED_STATUS",
        "gh-" + "alf" + "red-orch",
        r"com\.limin" + "chen",
        "alf" + "red-board/v1",
        r"\b" + "No" + "tes" + r"\b",
        "\u7e3d" + "\u7ba1",
        "Thought" + "Kit",
        "thought" + "kit-ds",
        "Jump" + "mark",
        r"\b" + "spa" + "rk" + r"\b",
        "Flock" + "book",
        "c9" + "watch",
        r"\b" + "rm" + "dv" + r"\b",
        r"\b" + "md" + "v" + r"\b",
        "topic-" + "tracker",
        r"mcl" + r"ee\.dev",
        r"\b" + "dic" + "tate" + r"\b",
        r"\b" + "Bur" + "row" + r"\b",
        "glass-" + "g0",
        "hearth" + "bot",
        "Ultra" + "code",
        "ob-" + "batch",
        "<" + "research-repo" + ">",
        "<" + "sim-repo" + ">",
        "<" + "notes-orch" + ">",
        "tk-" + "main-orch",
        "gh-" + "rm" + "dv-orch",
        "gh-" + "syscui-dev",
        "hgui-" + "main-orch",
        "ui-" + "tkmig-orch",
        "gh-" + "sysretro-res",
        "gh-" + "fmtunify-res",
        "gh-" + "maint-orch",
        "gh-" + "talk-res",
        "gh-" + "sysdes-dev",
        "gh-" + "arch-dev",
        "gh-" + "pafix-dev",
        "gh-" + "wffix-dev",
        "gh-" + "slot-res",
        "gh-" + "ctxcost-res",
        r"\b" + "cc" + "d_",
        "claude-code-" + "remote",
        r"claude\.ai/" + "artifact",
        "claude-(?:opus|sonnet|haiku|fable)-" + "5",
        r"gpt-6\.2-" + "sol",
        r"deepseek-v4\.1-" + "flash",
        "herdr-name-" + "restore",
        "rex __" + "internal",
    ]
    return re.compile("|".join(raw_terms))


FORBIDDEN_RE = _build_forbidden_regex()


def _iter_text_files():
    for base in SCAN_DIRS:
        if not base.exists():
            continue
        for p in sorted(base.rglob("*")):
            if any(part in SKIP_DIRS for part in p.parts):
                continue
            if not p.is_file():
                continue
            yield p
    top_readme = TOOLBOX_ROOT / "README.md"
    if top_readme.is_file():
        yield top_readme


class SanitizeTests(unittest.TestCase):
    def test_no_forbidden_terms_or_line_separators(self):
        hits = []
        for path in _iter_text_files():
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            for lineno, line in enumerate(text.splitlines(), 1):
                if LINE_SEP_RE.search(line):
                    hits.append(f"LINE_SEP {path}:{lineno}")
                m = FORBIDDEN_RE.search(line)
                if m:
                    hits.append(f"FORBIDDEN({m.group(0)}) {path}:{lineno}: {line[:100]}")
        self.assertEqual(hits, [], "\n".join(hits))

    def test_no_cjk_anywhere(self):
        cjk_re = re.compile(r"[\u4e00-\u9fff\u3400-\u4dbf\uf900-\ufaff\u3000-\u303f\uff00-\uffef]")
        hits = []
        for path in [*_iter_text_files(), *README_FILES]:
            if not path.is_file():
                continue
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            for lineno, line in enumerate(text.splitlines(), 1):
                if cjk_re.search(line):
                    hits.append(f"CJK {path}:{lineno}: {line[:100]}")
        self.assertEqual(hits, [], "\n".join(hits))


if __name__ == "__main__":
    unittest.main()
