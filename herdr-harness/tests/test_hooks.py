"""Offline unit tests for herdr-harness Claude Code hooks."""

import json
import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

HARNESS_ROOT = pathlib.Path(__file__).resolve().parents[1]
HOOKS_DIR = HARNESS_ROOT / "hooks"
RULES_DIR = HARNESS_ROOT / "rules"


def _base_env(home_dir):
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["HERDR_HARNESS_HOME"] = str(home_dir)
    env["HERDR_HARNESS_SKIP_SOCKET_CHECK"] = "1"
    return env


def _run_hook(script_name, payload, env, extra_args=None):
    cmd = ["python3", "-B", str(HOOKS_DIR / script_name)]
    if extra_args:
        cmd.extend(extra_args)
    return subprocess.run(
        cmd,
        input=json.dumps(payload),
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )


class HookTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.home = pathlib.Path(self.tmp.name)
        (self.home / "coord" / "agent-guard").mkdir(parents=True)
        (self.home / "messages").mkdir(parents=True)
        (self.home / "handoffs").mkdir(parents=True)
        (self.home / "rules").mkdir(parents=True)
        (self.home / "rules-seen").mkdir(parents=True)
        shutil.copy2(HARNESS_ROOT / "config.example.json", self.home / "config.json")
        shutil.copy2(RULES_DIR / "AGENT-RULES.md", self.home / "rules" / "AGENT-RULES.md")
        shutil.copy2(RULES_DIR / "AGENT-RULES-CHANGELOG.md", self.home / "rules" / "AGENT-RULES-CHANGELOG.md")
        (self.home / "roles.json").write_text(
            json.dumps(
                {
                    "main-orch": {"role": "orch", "pane": "w1:p0"},
                    "app-api-dev": {"role": "dev", "parent": "main-orch", "pane": "w1:p1"},
                }
            ),
            encoding="utf-8",
        )

    def tearDown(self):
        self.tmp.cleanup()

    def test_agent_guard_allows_outside_herdr_and_hc(self):
        env = _base_env(self.home)
        env.pop("HC_TERMINAL_ID", None)
        env.pop("HERDR_PANE_ID", None)
        res = _run_hook(
            "agent-guard.py",
            {"tool_name": "AskUserQuestion", "tool_input": {"questions": []}},
            env,
        )
        self.assertEqual(res.returncode, 0, res.stderr)
        self.assertNotIn("deny", res.stdout.lower())

    def test_agent_guard_blocks_dangerous_patterns_inside_hc(self):
        env = _base_env(self.home)
        env["HC_TERMINAL_ID"] = "app-api-dev"
        env["HERDR_PANE_ID"] = ""

        # 1. AskUserQuestion blocked
        r_ask = _run_hook("agent-guard.py", {"tool_name": "AskUserQuestion", "tool_input": {}}, env)
        self.assertEqual(r_ask.returncode, 0)
        self.assertIn("deny", r_ask.stdout.lower())

        # 2. codex exec without /dev/null blocked; with /dev/null allowed
        r_bad_codex = _run_hook(
            "agent-guard.py",
            {"tool_name": "Bash", "tool_input": {"command": 'codex exec "review patch"'}},
            env,
        )
        self.assertEqual(r_bad_codex.returncode, 0)
        self.assertIn("deny", r_bad_codex.stdout.lower())

        r_ok_codex = _run_hook(
            "agent-guard.py",
            {"tool_name": "Bash", "tool_input": {"command": 'codex exec "review patch" < /dev/null'}},
            env,
        )
        self.assertEqual(r_ok_codex.returncode, 0)
        self.assertNotIn("deny", r_ok_codex.stdout.lower())

        # 3. claude --model short alias blocked; full model ID allowed
        r_bad_model = _run_hook(
            "agent-guard.py",
            {"tool_name": "Bash", "tool_input": {"command": "claude --model sonnet -p hi"}},
            env,
        )
        self.assertEqual(r_bad_model.returncode, 0)
        self.assertIn("deny", r_bad_model.stdout.lower())

        r_ok_model = _run_hook(
            "agent-guard.py",
            {"tool_name": "Bash", "tool_input": {"command": "claude --model claude-sonnet-4-6 -p hi"}},
            env,
        )
        self.assertEqual(r_ok_model.returncode, 0)
        self.assertNotIn("deny", r_ok_model.stdout.lower())

        # 4. Worker git push main blocked when resolved offline via HERDR_PANE_ID -> roles.json;
        # feature branch and orchestrator push main allowed
        pane_env = _base_env(self.home)
        pane_env.pop("HC_TERMINAL_ID", None)
        pane_env["HERDR_PANE_ID"] = "w1:p1"

        r_push_main = _run_hook(
            "agent-guard.py",
            {"tool_name": "Bash", "cwd": str(self.home), "tool_input": {"command": "git push origin main"}},
            pane_env,
        )
        self.assertEqual(r_push_main.returncode, 0)
        self.assertIn("deny", r_push_main.stdout.lower())

        r_push_feat = _run_hook(
            "agent-guard.py",
            {"tool_name": "Bash", "cwd": str(self.home), "tool_input": {"command": "git push origin feat/clean-test"}},
            pane_env,
        )
        self.assertEqual(r_push_feat.returncode, 0)
        self.assertNotIn("deny", r_push_feat.stdout.lower())

        orch_env = _base_env(self.home)
        orch_env.pop("HC_TERMINAL_ID", None)
        orch_env["HERDR_PANE_ID"] = "w1:p0"
        r_orch_push = _run_hook(
            "agent-guard.py",
            {"tool_name": "Bash", "cwd": str(self.home), "tool_input": {"command": "git push origin main"}},
            orch_env,
        )
        self.assertEqual(r_orch_push.returncode, 0)
        self.assertNotIn("deny", r_orch_push.stdout.lower())

    def test_herdr_receipt_tracks_and_dedups_messages(self):
        env = _base_env(self.home)
        env["HC_TERMINAL_ID"] = "app-api-dev"

        msg_prompt = "[msg deadbeef01 · from main-orch · kind request]\nPlease inspect tests."
        r1 = _run_hook("herdr-receipt.py", {"prompt": msg_prompt, "session_id": "s1"}, env)
        self.assertEqual(r1.returncode, 0, r1.stderr)

        receipts_file = self.home / "messages" / "receipts.jsonl"
        self.assertTrue(receipts_file.is_file())
        lines = [json.loads(ln) for ln in receipts_file.read_text(encoding="utf-8").splitlines() if ln.strip()]
        self.assertTrue(any(row.get("id") == "deadbeef01" or row.get("msg") == "deadbeef01" for row in lines))

        r2 = _run_hook("herdr-receipt.py", {"prompt": msg_prompt, "session_id": "s1"}, env)
        blocked = (r2.returncode != 0) or ("block" in r2.stdout.lower()) or ("duplicate" in (r2.stdout + r2.stderr).lower())
        self.assertTrue(blocked, f"Expected duplicate suppression, got rc={r2.returncode} out={r2.stdout!r} err={r2.stderr!r}")

        r_user = _run_hook("herdr-receipt.py", {"prompt": "Direct user direction", "session_id": "s1"}, env)
        self.assertEqual(r_user.returncode, 0)
        self.assertTrue((self.home / "messages" / "last-input.jsonl").is_file())

    def test_rules_changes_and_rules_check_hook(self):
        env = _base_env(self.home)
        env["HC_TERMINAL_ID"] = "app-api-dev"
        seen_file = self.home / "rules-seen" / "app-api-dev.txt"
        seen_file.write_text("41\n", encoding="utf-8")

        r1 = subprocess.run(
            ["python3", "-B", str(HOOKS_DIR / "rules-changes.py"), "--agent", "app-api-dev"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(r1.returncode, 0, r1.stderr)
        self.assertIn("- v42", r1.stdout)
        self.assertIn("- v43", r1.stdout)
        self.assertEqual(seen_file.read_text(encoding="utf-8").strip(), "43")

        r2 = subprocess.run(
            ["python3", "-B", str(HOOKS_DIR / "rules-changes.py"), "--agent", "app-api-dev"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(r2.returncode, 0)
        self.assertEqual(r2.stdout.strip(), "")

        r_compact = _run_hook(
            "rules-check-hook.py",
            {"source": "compact", "session_id": "s-compact"},
            env,
        )
        self.assertEqual(r_compact.returncode, 0, r_compact.stderr)
        self.assertTrue((self.home / "messages" / "compact.jsonl").is_file())

    def test_ctx_handoff_precompact_and_sessionstart_inject(self):
        env = _base_env(self.home)
        env.pop("HC_TERMINAL_ID", None)
        env["HERDR_PANE_ID"] = "w1:p1"
        log_dir = self.home / "ctx-logs"
        state_dir = self.home / "ctx-state"
        cfg_file = self.home / "ctx-handoff.json"
        shutil.copy2(HOOKS_DIR / "ctx-handoff.config.example.json", cfg_file)
        env["CTX_HANDOFF_LOG_DIR"] = str(log_dir)
        env["CTX_HANDOFF_STATE_DIR"] = str(state_dir)
        env["CTX_HANDOFF_CONFIG"] = str(cfg_file)
        env["CTX_HANDOFF_NO_HERDR"] = "1"

        transcript = self.home / "transcript.jsonl"
        transcript.write_text(
            "\n".join(
                [
                    json.dumps(
                        {
                            "type": "user",
                            "message": {"role": "user", "content": "Implement offline unit tests for hooks."},
                        }
                    ),
                    json.dumps(
                        {
                            "type": "assistant",
                            "message": {
                                "role": "assistant",
                                "content": "Working on tests/test_hooks.py next.",
                                "usage": {"input_tokens": 50000, "output_tokens": 1200},
                            },
                        }
                    ),
                ]
            )
            + "\n",
            encoding="utf-8",
        )

        r_pre = _run_hook(
            "ctx-handoff.py",
            {
                "hook_event_name": "PreCompact",
                "session_id": "sess-1",
                "transcript_path": str(transcript),
                "trigger": "auto",
            },
            env,
        )
        self.assertEqual(r_pre.returncode, 0, r_pre.stderr)
        handoff_file = self.home / "handoffs" / "app-api-dev.md"
        self.assertTrue(handoff_file.is_file(), f"Missing {handoff_file}")

        r_start = _run_hook(
            "ctx-handoff.py",
            {
                "hook_event_name": "SessionStart",
                "source": "compact",
                "session_id": "sess-2",
            },
            env,
        )
        self.assertEqual(r_start.returncode, 0, r_start.stderr)
        self.assertIn("app-api-dev", r_start.stdout + r_start.stderr)


if __name__ == "__main__":
    unittest.main()
