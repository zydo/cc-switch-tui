#!/usr/bin/env python3
import hashlib
import importlib.util
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location('release', Path(__file__).with_name('release.py'))
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)


class ReleaseTests(unittest.TestCase):
    def test_package_contains_only_binary_and_license(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = root / 'binary'
            binary.write_bytes(b'fixture executable')
            archive = release.package(binary, 'linux-x64-musl', root / 'assets')
            with release.tarfile.open(archive) as stream:
                self.assertEqual(stream.getnames(), ['cc-switch-tui', 'LICENSE'])
            sums = (archive.parent / 'checksums.txt').read_text()
            self.assertIn(hashlib.sha256(archive.read_bytes()).hexdigest(), sums)

    def test_missing_platform_cannot_be_released(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(ValueError):
                release.prepare(Path(tmp))

    def test_zip_dependency_excludes_known_vulnerable_versions(self):
        lock = release.tomllib.loads((release.ROOT / 'src-tauri/Cargo.lock').read_text())
        versions = [p['version'] for p in lock['package'] if p['name'] == 'zip']
        self.assertTrue(versions)
        for version in versions:
            self.assertGreaterEqual(tuple(map(int, version.split('.'))), (9, 0, 5),
                                    'ZIP must include fixes for GHSA-m665-v7pm-7grj and related advisories')

    def test_latest_selection_is_monotonic(self):
        self.assertTrue(release.should_promote('v0.1.0', ''))
        self.assertTrue(release.should_promote('v0.10.0', 'v0.9.0'))
        self.assertFalse(release.should_promote('v0.1.1', 'v0.2.0'))
        self.assertFalse(release.should_promote('v0.2.0', 'v0.2.0'))
        self.assertFalse(release.should_promote('v0.3.0-rc1', 'v0.2.0'))
        with self.assertRaises(ValueError):
            release.should_promote('v0.3.0', 'unknown')

    def test_signed_manifest_and_all_platforms(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            public = root / 'test.pub'
            secret = root / 'test.key'
            subprocess.run(['minisign', '-G', '-W', '-p', str(public), '-s', str(secret)], check=True, stdout=subprocess.DEVNULL)
            assets = root / 'assets'
            assets.mkdir()
            for platform in release.RELEASE_PLATFORMS:
                (assets / release.filename(platform)).write_bytes(platform.encode())
            old = os.environ.get('CC_SWITCH_TUI_MINISIGN_SECRET_KEY')
            try:
                os.environ['CC_SWITCH_TUI_MINISIGN_SECRET_KEY'] = secret.read_text()
                release.sign(assets, public)
                release.sign(assets, public)  # Rehearsal reruns remain internally consistent.
            finally:
                if old is None:
                    os.environ.pop('CC_SWITCH_TUI_MINISIGN_SECRET_KEY', None)
                else:
                    os.environ['CC_SWITCH_TUI_MINISIGN_SECRET_KEY'] = old
            manifest = json.loads((assets / 'latest.json').read_text())
            self.assertEqual(len(manifest['platforms']), 5)
            for key in ['darwin-aarch64', 'darwin-x86_64']:
                self.assertTrue(manifest['platforms'][key]['url'].endswith('darwin-universal.tar.gz'))
            self.assertEqual(set(manifest['platforms']['linux-aarch64']['variants']), {'musl', 'glibc'})
            for row in (assets / 'checksums.txt').read_text().splitlines():
                digest, name = row.split('  ', 1)
                self.assertEqual(digest, hashlib.sha256((assets / name).read_bytes()).hexdigest())
            self.assertFalse(any('key' in p.name for p in assets.iterdir()))


if __name__ == '__main__':
    unittest.main()
