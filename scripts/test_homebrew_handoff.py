import importlib.util
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "handoff", Path(__file__).with_name("homebrew_handoff.py")
)
handoff = importlib.util.module_from_spec(spec)
spec.loader.exec_module(handoff)
SHA = "d" * 40


class HandoffTests(unittest.TestCase):
    def evaluate(self, latest=7, tag_sha=SHA):
        calls = []

        def fetch(path):
            if path == "meta":
                return {"ssh_keys": ["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFixture"]}
            if path.endswith("releases/latest"):
                return {"id": latest}
            if "/git/ref/tags/" in path:
                return {"object": {"type": "commit", "sha": tag_sha}}
            return {"id": 7, "tag_name": "v0.1.0", "draft": False, "prerelease": False}

        def run(args, **kwargs):
            calls.append(args)
            if args[:2] == ["git", "clone"]:
                Path(args[-1]).mkdir()
            return subprocess.CompletedProcess(args, 0)

        def output(args, **kwargs):
            calls.append(args)
            if "rev-parse" in args:
                return "a" * 40 + "\n"
            if "ls-remote" in args:
                return ""
            if "diff" in args:
                return handoff.DATA + "\n"
            raise AssertionError(args)

        with (
            patch.object(handoff, "fetch", side_effect=fetch),
            patch.object(handoff.subprocess, "run", side_effect=run),
            patch.object(handoff.subprocess, "check_output", side_effect=output),
        ):
            result = handoff.publish_request(
                "0.1.0", SHA, 7, "fixture private key, never actual credentials"
            )
        return result, calls

    def test_release_pushes_only_a_request_ref_without_force(self):
        result, calls = self.evaluate()
        self.assertTrue(result)
        pushes = [c for c in calls if "push" in c]
        self.assertEqual(len(pushes), 1)
        self.assertEqual(pushes[0][-1], "HEAD:refs/heads/release/cc-switch-tui/v0.1.0")
        self.assertFalse(
            any("--force" in x or x == "--admin" for c in calls for x in c)
        )

    def test_nonlatest_release_does_not_touch_tap(self):
        result, calls = self.evaluate(latest=8)
        self.assertFalse(result)
        self.assertEqual(calls, [])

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
                with (
                    self.subTest(version=version, key=bool(key)),
                    self.assertRaises(ValueError),
                ):
                    handoff.publish_request(version, SHA, 7, key)
            fetch.assert_not_called()


if __name__ == "__main__":
    unittest.main()
