import importlib.util
import os
from pathlib import Path
import stat
import subprocess
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "handoff", Path(__file__).with_name("homebrew_handoff.py")
)
handoff = importlib.util.module_from_spec(spec)
spec.loader.exec_module(handoff)
SHA = "d" * 40
FORMULA = '  version "0.1.0"\nverified formula\n'


class HandoffTests(unittest.TestCase):
    def evaluate(
        self,
        latest=7,
        tag_sha=SHA,
        current="",
        push_failure=False,
        concurrent_formula=None,
        staged_path=None,
    ):
        calls = []
        remote_formula = current
        failures = 0

        def fetch(path):
            if path.endswith("releases/latest"):
                return {"id": latest}
            if "/git/ref/tags/" in path:
                return {"object": {"type": "commit", "sha": tag_sha}}
            return {"id": 7, "tag_name": "v0.1.0", "draft": False, "prerelease": False}

        def run(args, **kwargs):
            nonlocal remote_formula, failures
            calls.append(args)
            if args[:2] == ["git", "clone"]:
                repo = Path(args[-1])
                repo.mkdir()
                key = repo.parent / "deploy-key"
                self.assertTrue(key.read_text().endswith("\n"))
                self.assertEqual(stat.S_IMODE(key.stat().st_mode), 0o600)
                self.assertNotIn("GH_TOKEN", kwargs["env"])
                self.assertNotIn("HOMEBREW_TAP_REQUEST_KEY", kwargs["env"])
            elif args[3] == "reset":
                path = Path(args[2]) / handoff.DATA
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(remote_formula)
            elif args[3] == "push":
                if push_failure and failures == 0:
                    failures += 1
                    if concurrent_formula is not None:
                        remote_formula = concurrent_formula
                    raise subprocess.CalledProcessError(1, args)
                remote_formula = (Path(args[2]) / handoff.DATA).read_text()
            return subprocess.CompletedProcess(args, 0)

        with (
            patch.object(handoff, "fetch", side_effect=fetch),
            patch.object(handoff.update_formula, "generate", return_value=FORMULA),
            patch.object(handoff.subprocess, "run", side_effect=run),
            patch.object(
                handoff.subprocess,
                "check_output",
                return_value=staged_path or handoff.DATA,
            ),
            patch.object(handoff.time, "sleep"),
            patch.dict(
                os.environ,
                {"GH_TOKEN": "fixture", "HOMEBREW_TAP_REQUEST_KEY": "fixture"},
            ),
        ):
            result = handoff.publish_formula(
                "0.1.0", SHA, 7, "fixture key without newline"
            )
        return result, calls, remote_formula

    def test_release_pushes_only_formula_to_main_without_force(self):
        result, calls, written = self.evaluate()
        self.assertTrue(result)
        self.assertEqual(written, FORMULA)
        pushes = [call for call in calls if "push" in call]
        self.assertEqual(len(pushes), 1)
        self.assertEqual(pushes[0][-1], "HEAD:refs/heads/main")
        self.assertFalse(
            any(
                "--force" in value or value == "--admin"
                for call in calls
                for value in call
            )
        )

    def test_nonlatest_release_does_not_touch_tap(self):
        result, calls, _ = self.evaluate(latest=8)
        self.assertFalse(result)
        self.assertEqual(calls, [])

    def test_matching_formula_and_newer_versions_are_noops(self):
        for current in [FORMULA, '  version "0.2.0"\nnewer\n']:
            result, calls, written = self.evaluate(current=current)
            self.assertFalse(result)
            self.assertEqual(written, current)
            self.assertFalse(any("push" in call for call in calls))

    def test_concurrent_push_retries_against_current_main(self):
        result, calls, written = self.evaluate(push_failure=True)
        self.assertTrue(result)
        self.assertEqual(sum("push" in call for call in calls), 2)
        self.assertEqual(written, FORMULA)

    def test_retry_cannot_overwrite_a_newer_formula(self):
        newer = '  version "0.2.0"\nnewer\n'
        result, calls, written = self.evaluate(
            push_failure=True, concurrent_formula=newer
        )
        self.assertFalse(result)
        self.assertEqual(sum("push" in call for call in calls), 1)
        self.assertEqual(written, newer)

    def test_unrelated_staged_files_are_rejected(self):
        with self.assertRaises(ValueError):
            self.evaluate(staged_path="README.md")

    def test_wrong_source_commit_fails_before_credential_use(self):
        with self.assertRaises(ValueError):
            self.evaluate(tag_sha="e" * 40)

    def test_invalid_versions_and_missing_key_fail_before_network(self):
        with patch.object(handoff, "fetch") as fetch:
            for version, key in [
                ("0.1.0-rc1", "fixture"),
                ("../main", "fixture"),
                ("0.1.0", ""),
            ]:
                with self.subTest(version=version), self.assertRaises(ValueError):
                    handoff.publish_formula(version, SHA, 7, key)
            fetch.assert_not_called()


if __name__ == "__main__":
    unittest.main()
