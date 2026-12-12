"""Offline unit tests for herdr-harness CLIs and shared library helpers."""

import importlib.machinery
import importlib.util
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

HARNESS_ROOT = pathlib.Path(__file__).resolve().parents[1]
BIN_DIR = HARNESS_ROOT / "bin"
LIB_DIR = HARNESS_ROOT / "lib"


def _run_cli(name, args, env):
    return subprocess.run(
        ["python3", "-B", str(BIN_DIR / name), *args],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )


class CliTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.home = pathlib.Path(self.tmp.name)
        for sub in ("tasks", "messages", "handoffs", "coord", "contracts", "reports", "intake"):
            (self.home / sub).mkdir(parents=True)
        shutil.copy2(HARNESS_ROOT / "config.example.json", self.home / "config.json")
        (self.home / "roles.json").write_text("{}\n", encoding="utf-8")

        self.env = os.environ.copy()
        self.env["PYTHONDONTWRITEBYTECODE"] = "1"
        self.env["HERDR_HARNESS_HOME"] = str(self.home)
        self.env["TICKET_HOME"] = str(self.home)
        self.env["ROLES_HOME"] = str(self.home)
        self.env["DORM_HOME"] = str(self.home)
        self.env["INTAKE_HOME"] = str(self.home)
        self.env["HERDR_HARNESS_SKIP_SOCKET_CHECK"] = "1"
        self.env["HERDR_AGENT"] = "main-orch"

    def tearDown(self):
        self.tmp.cleanup()

    def test_harness_config_skip_socket_check(self):
        if str(LIB_DIR) not in sys.path:
            sys.path.insert(0, str(LIB_DIR))
        import harness_config

        prev_skip = os.environ.get("HERDR_HARNESS_SKIP_SOCKET_CHECK")
        prev_watch_skip = os.environ.get("HERDR_WATCH_SKIP_SOCKET_CHECK")
        try:
            os.environ["HERDR_HARNESS_SKIP_SOCKET_CHECK"] = "1"
            os.environ.pop("HERDR_WATCH_SKIP_SOCKET_CHECK", None)
            self.assertTrue(harness_config.hc_core_up())

            os.environ.pop("HERDR_HARNESS_SKIP_SOCKET_CHECK", None)
            self.assertFalse(harness_config.hc_core_up())

            os.environ["HERDR_WATCH_SKIP_SOCKET_CHECK"] = "1"
            self.assertTrue(harness_config.hc_core_up("HERDR_WATCH_SKIP_SOCKET_CHECK"))

            self.assertEqual(harness_config.lead_orchestrator(self.home), "main-orch")
        finally:
            if prev_skip is None:
                os.environ.pop("HERDR_HARNESS_SKIP_SOCKET_CHECK", None)
            else:
                os.environ["HERDR_HARNESS_SKIP_SOCKET_CHECK"] = prev_skip
            if prev_watch_skip is None:
                os.environ.pop("HERDR_WATCH_SKIP_SOCKET_CHECK", None)
            else:
                os.environ["HERDR_WATCH_SKIP_SOCKET_CHECK"] = prev_watch_skip

    def test_ticket_plan_lint_and_herdr_watch_parse_roadmap(self):
        template = HARNESS_ROOT / "skills" / "roadmap-mode" / "assets" / "roadmap-template.md"
        res = _run_cli("ticket-plan", ["lint", "--file", str(template)], self.env)
        self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
        self.assertIn("0 error(s)", res.stdout)

        loader = importlib.machinery.SourceFileLoader("herdr_watch_mod", str(BIN_DIR / "herdr-watch"))
        spec = importlib.util.spec_from_loader("herdr_watch_mod", loader)
        hw = importlib.util.module_from_spec(spec)
        loader.exec_module(hw)

        milestones, errors = hw.parse_roadmap(template.read_text(encoding="utf-8"))
        self.assertEqual(errors, [])
        self.assertEqual(len(milestones), 3)
        self.assertEqual(milestones[0][:2], (False, False))
        self.assertEqual(milestones[2][:2], (False, True))

    def test_roles_put_show_check_and_retire(self):
        (self.home / "roles.json").write_text(
            json.dumps({"main-orch": {"role": "orch"}}) + "\n",
            encoding="utf-8",
        )
        fake_hc = self.home / "fake-hc"
        fake_hc.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os\n"
            'print(json.dumps({"name": "main-orch", "state": "live", "pid": os.getppid()}))\n',
            encoding="utf-8",
        )
        fake_hc.chmod(0o755)
        roles_env = dict(self.env)
        roles_env["ROLES_HC_BIN"] = str(fake_hc)
        roles_env["HC_TERMINAL_ID"] = "t1"

        r1 = _run_cli("roles", ["put", "app-api-dev", "--role", "dev", "--parent", "main-orch"], roles_env)
        self.assertEqual(r1.returncode, 0, r1.stderr)

        r_show = _run_cli("roles", ["show", "app-api-dev"], roles_env)
        self.assertEqual(r_show.returncode, 0, r_show.stderr)
        self.assertIn("main-orch", r_show.stdout)

        r_chk = _run_cli("roles", ["check", "--offline", "--json"], roles_env)
        self.assertEqual(r_chk.returncode, 0, r_chk.stderr)

        r_ret = _run_cli("roles", ["retire", "app-api-dev", "--note", "completed"], roles_env)
        self.assertEqual(r_ret.returncode, 0, r_ret.stderr)

    def test_ticket_lifecycle_ask_gate_donecheck_and_intake(self):
        (self.home / "roles.json").write_text(
            json.dumps(
                {
                    "main-orch": {"role": "orch"},
                    "app-api-dev": {"role": "dev", "parent": "main-orch"},
                }
            ),
            encoding="utf-8",
        )
        t_env = dict(self.env)
        t_env["TICKET_NO_HC"] = "1"
        t_env["TICKET_TEST_TRUST_BY"] = "1"

        report_file = self.home / "reports" / "tkt-01.md"
        report_file.write_text("# Report\nAll checks passed.\n", encoding="utf-8")

        r_proj = _run_cli(
            "ticket",
            ["project", "tkt", "--name", "Test", "--orchestrator", "main-orch", "--by", "main-orch"],
            t_env,
        )
        self.assertEqual(r_proj.returncode, 0, r_proj.stdout + r_proj.stderr)

        # Create ticket with passing done-check
        r_new = _run_cli(
            "ticket",
            [
                "put", "tkt-01",
                "--title", "Offline verification test",
                "--owner", "app-api-dev",
                "--lead", "main-orch",
                "--by", "main-orch",
                "--status", "in_progress",
                "--done-check", "true",
                "--done-check-cwd", str(self.home),
            ],
            t_env,
        )
        self.assertEqual(r_new.returncode, 0, r_new.stdout + r_new.stderr)

        # ask_gate rejects missing --why / -> consequence
        r_bad_ask = _run_cli(
            "ticket",
            ["ask", "tkt-01", "Proceed?", "--context", "Testing gate", "--options", "A=yes; B=no", "--by", "app-api-dev"],
            t_env,
        )
        self.assertNotEqual(r_bad_ask.returncode, 0)

        # ask_gate succeeds with full structured flags (unicode arrow supported)
        r_ok_ask = _run_cli(
            "ticket",
            [
                "ask", "tkt-01", "Which parser mode?",
                "--context", "We need to choose strict or lenient JSON parsing.",
                "--why", "Implementation depends on error strictness.",
                "--options", "A=Strict mode -> fail fast on invalid input; B=Lenient mode \u2192 warn and skip",
                "--rec", "A",
                "--rec-why", "Strict mode catches schema bugs early.",
                "--by", "app-api-dev",
            ],
            t_env,
        )
        self.assertEqual(r_ok_ask.returncode, 0, r_ok_ask.stdout + r_ok_ask.stderr)

        # Mark resolved directly in session
        r_ans = _run_cli(
            "ticket",
            ["answered", "tkt-01", "--note", "User picked A in pane", "--by", "main-orch"],
            t_env,
        )
        self.assertEqual(r_ans.returncode, 0, r_ans.stdout + r_ans.stderr)

        # Move to review (triggers done-check automatically)
        r_rev = _run_cli(
            "ticket",
            [
                "put", "tkt-01",
                "--status", "review",
                "--by", "app-api-dev",
                "--evidence", f"path:{HARNESS_ROOT / 'README.md'}",
                "--brief-bg", "Needed offline ticket verification.",
                "--brief-look", "Check tasks.jsonl and report.",
                "--brief-file", f"path:{report_file}",
            ],
            t_env,
        )
        self.assertEqual(r_rev.returncode, 0, r_rev.stdout + r_rev.stderr)

        r_dc = _run_cli("ticket", ["donecheck", "tkt-01"], t_env)
        self.assertEqual(r_dc.returncode, 0, r_dc.stdout + r_dc.stderr)

        r_done = _run_cli(
            "ticket",
            ["put", "tkt-01", "--status", "done", "--by", "main-orch", "--verified", "donecheck exited 0"],
            t_env,
        )
        self.assertEqual(r_done.returncode, 0, r_done.stdout + r_done.stderr)

        board = json.loads((self.home / "tasks" / "board.next.json").read_text(encoding="utf-8"))
        self.assertEqual(board.get("schema"), "herdr-harness-board/v1")

        r_chk = _run_cli("ticket", ["check", "--offline", "--json"], t_env)
        self.assertEqual(r_chk.returncode, 0, r_chk.stdout + r_chk.stderr)

        # Verify intake works against the created ticket
        r_in = _run_cli(
            "intake",
            ["put", "abcdef12", "--state", "ticketed", "--ticket", "tkt-01", "--note", "Tracked user request", "--by", "main-orch"],
            t_env,
        )
        self.assertEqual(r_in.returncode, 0, r_in.stdout + r_in.stderr)
        r_in_ls = _run_cli("intake", ["ls", "--json"], t_env)
        self.assertEqual(r_in_ls.returncode, 0, r_in_ls.stdout + r_in_ls.stderr)
        self.assertIn("abcdef12", r_in_ls.stdout)

    def test_dorm_ls_empty_offline(self):
        r = _run_cli("dorm", ["ls"], self.env)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


if __name__ == "__main__":
    unittest.main()
