"""Tests for install.sh idempotency, dry-run, hook merging, launchd rendering, and uninstall."""

import json
import os
import pathlib
import subprocess
import tempfile
import unittest
import xml.etree.ElementTree as ET

HARNESS_ROOT = pathlib.Path(__file__).resolve().parents[1]
INSTALL_SH = HARNESS_ROOT / "install.sh"


class InstallTests(unittest.TestCase):
    def _run_install(self, args, env_extra=None):
        env = os.environ.copy()
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        if env_extra:
            env.update(env_extra)
        return subprocess.run(
            [str(INSTALL_SH), *args],
            cwd=str(HARNESS_ROOT),
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )

    def test_dry_run_creates_nothing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            bin_dir = root / "bin"
            data_dir = root / "data"
            state_dir = root / "state"
            claude_dir = root / "claude"
            res = self._run_install(
                [
                    "--bin-dir", str(bin_dir),
                    "--data-dir", str(data_dir),
                    "--state-dir", str(state_dir),
                    "--claude-dir", str(claude_dir),
                    "--with-launchd",
                    "--launchd-dir", str(root / "LaunchAgents"),
                    "--dry-run",
                ]
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn("[dry-run]", res.stdout)
            self.assertFalse(bin_dir.exists())
            self.assertFalse(data_dir.exists())
            self.assertFalse(state_dir.exists())
            self.assertFalse((claude_dir / "settings.json").exists())

    def test_install_idempotent_preserves_unrelated_settings_and_uninstalls(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            bin_dir = root / "bin"
            data_dir = root / "data"
            state_dir = root / "state"
            claude_dir = root / "claude"
            launchd_dir = root / "LaunchAgents"
            claude_dir.mkdir(parents=True)

            settings_path = claude_dir / "settings.json"
            settings_path.write_text(
                json.dumps(
                    {
                        "env": {"CUSTOM_FLAG": "keep-me"},
                        "hooks": {
                            "SessionStart": [
                                {
                                    "matcher": "^startup$",
                                    "hooks": [{"type": "command", "command": "/usr/local/bin/my-custom-hook.sh"}],
                                }
                            ]
                        },
                    },
                    indent=2,
                ),
                encoding="utf-8",
            )

            common_args = [
                "--bin-dir", str(bin_dir),
                "--data-dir", str(data_dir),
                "--state-dir", str(state_dir),
                "--claude-dir", str(claude_dir),
                "--with-launchd",
                "--launchd-dir", str(launchd_dir),
                "--launchd-prefix", "com.example.test",
            ]

            r1 = self._run_install(common_args)
            self.assertEqual(r1.returncode, 0, r1.stderr)
            r2 = self._run_install(common_args)
            self.assertEqual(r2.returncode, 0, r2.stderr)

            # Verify symlinks and scripts
            for cli in ("ticket", "roles", "herdr-send", "herdr-watch", "dorm", "ticket-plan", "intake", "retire-list"):
                link = bin_dir / cli
                self.assertTrue(link.is_symlink(), f"Missing symlink {link}")
                self.assertTrue(link.resolve().exists())
            self.assertTrue((state_dir / "config.json").is_file())
            self.assertTrue((state_dir / "roles.json").is_file())
            self.assertTrue((state_dir / "rules" / "AGENT-RULES.md").is_file())

            # Verify skills installed
            for sk in ("herdr", "roadmap-mode", "ai-team-pm"):
                self.assertTrue((claude_dir / "skills" / sk / "SKILL.md").is_file())

            # Verify plists are valid XML and carry prefix
            for pname in ("com.example.test.herdr-watch.plist", "com.example.test.hc-autolayout.plist"):
                pfile = launchd_dir / pname
                self.assertTrue(pfile.is_file())
                ET.parse(pfile)

            # Verify settings.json merged cleanly and is non-duplicated
            merged = json.loads(settings_path.read_text(encoding="utf-8"))
            self.assertEqual(merged.get("env"), {"CUSTOM_FLAG": "keep-me"})
            session_blocks = merged["hooks"]["SessionStart"]
            cmds = [h["command"] for blk in session_blocks for h in blk.get("hooks", [])]
            self.assertEqual(cmds.count("/usr/local/bin/my-custom-hook.sh"), 1)
            self.assertEqual(cmds.count(str(data_dir / "hooks" / "rules-check-hook.py")), 1)
            self.assertEqual(cmds.count(str(data_dir / "hooks" / "ctx-handoff.py")), 1)

            # Create sentinel state file that --uninstall must preserve
            marker = state_dir / "tasks" / "keep.txt"
            marker.write_text("user state\n", encoding="utf-8")

            ru = self._run_install([*common_args, "--uninstall"])
            self.assertEqual(ru.returncode, 0, ru.stderr)

            self.assertFalse((bin_dir / "ticket").exists())
            self.assertFalse(data_dir.exists())
            self.assertFalse((claude_dir / "skills" / "herdr").exists())
            self.assertFalse((launchd_dir / "com.example.test.herdr-watch.plist").exists())
            self.assertTrue(marker.is_file(), "--uninstall must preserve state dir")

            cleaned = json.loads(settings_path.read_text(encoding="utf-8"))
            self.assertEqual(cleaned.get("env"), {"CUSTOM_FLAG": "keep-me"})
            rem_cmds = [
                h["command"]
                for blk in cleaned.get("hooks", {}).get("SessionStart", [])
                for h in blk.get("hooks", [])
            ]
            self.assertEqual(rem_cmds, ["/usr/local/bin/my-custom-hook.sh"])
            self.assertNotIn("PreToolUse", cleaned.get("hooks", {}))


if __name__ == "__main__":
    unittest.main()
