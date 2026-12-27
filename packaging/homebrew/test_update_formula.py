import importlib.util
import unittest
import json
import tempfile
from unittest.mock import patch
import subprocess
from pathlib import Path

spec = importlib.util.spec_from_file_location(
    "update_formula", Path(__file__).with_name("update_formula.py")
)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class FormulaTests(unittest.TestCase):
    def test_api_token_is_not_attached_to_asset_downloads_or_redirect_headers(self):
        for url, expected in [
            (
                "https://api.github.com/repos/zydo/cc-switch-tui/releases/latest",
                "Bearer fixture",
            ),
            (
                "https://github.com/zydo/cc-switch-tui/releases/download/v0.1.0/checksums.txt",
                None,
            ),
        ]:
            with (
                patch.dict(module.os.environ, {"GH_TOKEN": "fixture"}),
                patch.object(module.urllib.request, "urlopen") as open_url,
            ):
                open_url.return_value.__enter__.return_value.read.return_value = b"{}"
                module.fetch(url)
                request = open_url.call_args.args[0]
                self.assertEqual(request.get_header("Authorization"), expected)
                self.assertNotIn("Authorization", request.headers)

    def test_license_tracks_the_release_boundary(self):
        sums = "\n".join("a" * 64 + "  " + name for name in module.ASSETS.values())
        for version in ("0.1.0", "0.1.4"):
            text = module.formula(version, sums)
            self.assertIn("  license :cannot_represent\n", text)
            self.assertIn("Stable releases through v0.1.4 are MIT", text)
            self.assertIn("HEAD includes both MIT and MITNC-1.0", text)
            self.assertNotIn('  license "MIT"\n', text)
        for version in ("0.1.5", "0.1.10", "0.2.0"):
            self.assertIn(
                'license all_of: ["MIT", :cannot_represent]', module.formula(version, sums)
            )

    def test_stable_formula_uses_immutable_assets_and_checksums(self):
        sums = "\n".join("a" * 64 + "  " + name for name in module.ASSETS.values())
        result = module.formula("0.1.0", sums)
        self.assertIn("releases/download/v0.1.0/", result)
        self.assertNotIn("latest/download", result)
        self.assertIn("if build.head?", result)

    def test_requirement_is_embedded_not_loaded_from_an_installed_tap_path(self):
        sums = "\n".join("a" * 64 + "  " + name for name in module.ASSETS.values())
        text = module.formula("0.1.0", sums)
        requirement = Path(__file__).with_name("rust_requirement.rb").read_text()
        self.assertTrue(text.startswith(requirement))
        self.assertNotIn("require_relative", text)
        self.assertIn("depends_on CcSwitchTuiRustRequirement", text)

    def test_signature_verification_uses_the_pinned_public_key(self):
        with patch.object(module.subprocess, "run") as run:
            module.verify_checksums("checksum fixture", "signature fixture")
            args = run.call_args.args[0]
            self.assertEqual(args[:2], ["minisign", "-Vm"])
            self.assertIn(
                str(
                    Path(__file__).resolve().parents[2]
                    / "src-tauri/updater/minisign.pub"
                ),
                args,
            )
            self.assertTrue(run.call_args.kwargs["check"])

    def test_invalid_checksum_signature_cannot_write_a_formula(self):
        release = {
            "tag_name": "v0.1.0",
            "draft": False,
            "prerelease": False,
            "assets": [
                {"name": name}
                for name in set(module.ASSETS.values())
                | {"checksums.txt", "checksums.txt.minisig"}
            ],
        }
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "formula.rb"
            with (
                patch(
                    "sys.argv",
                    [
                        "update_formula.py",
                        "--version",
                        "0.1.0",
                        "--output",
                        str(output),
                    ],
                ),
                patch.object(
                    module,
                    "fetch",
                    side_effect=[json.dumps(release), "checksums", "invalid signature"],
                ),
                patch.object(
                    module,
                    "verify_checksums",
                    side_effect=subprocess.CalledProcessError(1, "minisign"),
                ),
            ):
                with self.assertRaises(subprocess.CalledProcessError):
                    module.main()
            self.assertFalse(output.exists())

    def test_invalid_data_cannot_become_ruby_code(self):
        for version in ['0.1.0"; system("false")', "latest", "v0.1.0", "0.1.0-rc1"]:
            with self.assertRaises(ValueError):
                module.formula(version, "")
        for sums in ["", "bad  file", "a" * 64 + "  x\n" + "a" * 64 + "  x"]:
            with self.assertRaises(ValueError):
                module.formula("0.1.0", sums)


if __name__ == "__main__":
    unittest.main()
