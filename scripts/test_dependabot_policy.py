#!/usr/bin/env python3
"""Validate dependency scope and CI scheduling, cache, and release-gate policies."""
import base64
import copy
import io
import json
import os
import textwrap
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch
ROOT = next(p for p in Path(__file__).resolve().parents if (p / '.github/workflows/dependabot-auto.yml').is_file())
WORKFLOW = (ROOT / '.github/workflows/dependabot-auto.yml').read_text()
POLICY = textwrap.dedent(WORKFLOW.split("python3 - <<'PY'\n", 1)[1].split('\n          PY', 1)[0])
SHA = 'a' * 40
BASE = 'e' * 40


class PolicyTests(unittest.TestCase):
    def fixture(self):
        repo = 'zydo/cc-switch-tui'
        pr = {'user': {'login': 'dependabot[bot]'}, 'state': 'open', 'draft': False,
              'head': {'repo': {'full_name': repo}, 'ref': 'dependabot/github_actions/actions-test', 'sha': SHA},
              'base': {'ref': 'main', 'sha': BASE}, 'changed_files': 1}
        return repo, pr, [{'filename': '.github/workflows/ci.yml', 'status': 'modified'}]

    def evaluate(self, repo, pr, files, old=None, new=None, mode='100644', final=None):
        old = old or 'steps:\n  - uses: actions/checkout@' + 'b' * 40 + ' # v7.0.0\n'
        new = new or 'steps:\n  - uses: actions/checkout@' + SHA + ' # v7.0.1\n'
        reads = 0
        def response(args):
            nonlocal reads
            path = args[-1]
            if '/files?' in path: value = [files]
            elif '/git/trees/' in path:
                before = BASE in path
                value = [{'truncated': False, 'tree': [{'path': f['filename'], 'sha': ('1' if before else '2') * 40,
                          'mode': '100644' if before else mode, 'type': 'blob'} for f in files]}]
            elif '/git/blobs/' in path:
                data = old if path.endswith('1' * 40) else new
                value = [{'encoding': 'base64', 'content': base64.b64encode(data.encode()).decode()}]
            else:
                reads += 1
                value = [final if final and reads > 1 else pr]
            return json.dumps(value).encode()
        with patch.dict(os.environ, {'GH_REPO': repo, 'PR_NUMBER': '7', 'EXPECTED_HEAD': SHA}), patch('subprocess.check_output', side_effect=response), patch('subprocess.run') as writes, redirect_stdout(io.StringIO()):
            try:
                exec(compile(POLICY, '<workflow-policy>', 'exec'), {})
            except (ValueError, KeyError):
                self.assertEqual(writes.call_count, 0)
                raise
            self.assertEqual(writes.call_count, 2)
            self.assertIn('commit_id=' + SHA, writes.call_args_list[0].args[0])
            merge = writes.call_args_list[1].args[0]
            self.assertIn('--match-head-commit', merge)
            self.assertIn('--auto', merge)
            self.assertNotIn('--admin', merge)

    def test_valid_action_pins_and_app_lockfile_scope(self):
        repo, pr, files = self.fixture(); self.evaluate(repo, pr, files)
        pr['head']['ref'] = 'dependabot/cargo/compatible-lockfile-test'
        self.evaluate(repo, pr, [{'filename': 'src-tauri/Cargo.lock', 'status': 'modified'}])
        repo, pr, files = self.fixture(); repo = 'zydo/homebrew-tap'; pr['head']['repo']['full_name'] = repo
        self.evaluate(repo, pr, files)

    def test_identity_scope_modes_and_racing_heads_are_denied(self):
        repo, original, files = self.fixture()
        for key in ['author', 'fork', 'head', 'branch', 'count', 'base']:
            pr = copy.deepcopy(original)
            if key == 'author': pr['user']['login'] = 'someone'
            elif key == 'fork': pr['head']['repo']['full_name'] = 'someone/fork'
            elif key == 'head': pr['head']['sha'] = 'c' * 40
            elif key == 'branch': pr['head']['ref'] = 'feature/ordinary'
            elif key == 'base': pr['base']['ref'] = 'feature/other'
            else: pr['changed_files'] = 2
            with self.subTest(key=key), self.assertRaises((ValueError, KeyError)): self.evaluate(repo, pr, files)
        with self.assertRaises(ValueError): self.evaluate(repo, original, files, mode='120000')
        final = copy.deepcopy(original); final['head']['sha'] = 'c' * 40
        with self.assertRaises(ValueError): self.evaluate(repo, original, files, final=final)
        final = copy.deepcopy(original); final['base']['sha'] = 'c' * 40
        with self.assertRaises(ValueError): self.evaluate(repo, original, files, final=final)
        with self.assertRaises(ValueError): self.evaluate(repo, original, [{'filename': 'src-tauri/Cargo.toml', 'status': 'modified'}])

    def test_structure_order_and_logic_are_not_pin_revisions(self):
        repo, pr, files = self.fixture()
        old = 'steps:\n  - uses: actions/checkout@' + 'b' * 40 + '\n  - uses: actions/setup-python@' + 'c' * 40 + '\n'
        swapped = 'steps:\n  - uses: actions/setup-python@' + SHA + '\n  - uses: actions/checkout@' + SHA + '\n'
        for new in [swapped, old.replace('  - uses:', '    - uses:'), old + '  - run: arbitrary-command\n']:
            with self.subTest(new=new), self.assertRaises(ValueError): self.evaluate(repo, pr, files, old=old, new=new)

    def test_native_merge_is_authority_and_no_pr_code_executes(self):
        self.assertNotRegex(WORKFLOW, r'(?m)^\s*-\s*uses:')
        self.assertIn('workflow_run:', WORKFLOW)
        self.assertNotIn('pull_request_target:', WORKFLOW)
        self.assertIn("github.event.workflow_run.actor.login == 'dependabot[bot]'", WORKFLOW)
        self.assertNotIn('run_started_at', WORKFLOW)
        self.assertIn('Approval is not a CI attestation', WORKFLOW)
        self.assertNotIn('--admin', WORKFLOW)



TRUSTED_MAIN = "github.ref == 'refs/heads/main' && (github.event_name == 'push' || github.event_name == 'workflow_dispatch')"


class CiEfficiencyTests(unittest.TestCase):
    def workflow(self, name):
        return (ROOT / '.github/workflows' / name).read_text()

    def test_only_superseded_pr_runs_are_cancelled(self):
        import re
        for name in ['ci.yml', 'rust-ci.yml', 'benchmark.yml']:
            with self.subTest(workflow=name):
                block = re.search(r'^concurrency:\n((?:  [^\n]+\n)+)', self.workflow(name), re.M).group(1)
                self.assertIn('github.ref', block)
                self.assertIn("cancel-in-progress: ${{ github.event_name == 'pull_request' }}", block)

    def test_version_and_security_updates_have_separate_groups(self):
        import re
        config = (ROOT / '.github/dependabot.yml').read_text()
        updates = re.split(r'^  - package-ecosystem: ', config, flags=re.M)[1:]
        self.assertEqual(len(updates), 2)
        for update in updates:
            groups = re.findall(r'^      ([a-z-]+):\n((?:        [^\n]+\n?)+)', update, re.M)
            scopes = []
            for name, body in groups:
                scope = re.search(r'^        applies-to: ([a-z-]+)$', body, re.M)
                self.assertIsNotNone(scope, name)
                scopes.append(scope.group(1))
                self.assertIn("patterns: ['*']", body)
            self.assertCountEqual(scopes, ['version-updates', 'security-updates'])
        self.assertIn('versioning-strategy: lockfile-only', config)
        self.assertIn('open-pull-requests-limit: 1', config)

    def test_dependency_cache_is_saved_only_by_trusted_main(self):
        import re
        count = 0
        for name in ['rust-ci.yml', 'benchmark.yml', 'release-build.yml']:
            blocks = re.findall(r'^      - (?:name: [^\n]+\n        )?uses: Swatinem/rust-cache@[a-f0-9]{40}[^\n]*\n        with:\n((?:          [^\n]+\n)+)', self.workflow(name), re.M)
            for block in blocks:
                count += 1
                self.assertIn('save-if: ${{ ' + TRUSTED_MAIN + ' }}', block)
                self.assertNotIn('cache-workspace-crates: true', block)
        self.assertEqual(count, 5)
        fmt = self.workflow('rust-ci.yml').split('  library-only:', 1)[0]
        self.assertNotIn('Swatinem/rust-cache@', fmt)

    def assert_immutable_compiler_cache_action(self, workflow):
        self.assertRegex(workflow, r'(?m)^        uses: Mozilla-Actions/sccache-action@[a-f0-9]{40}(?:[ \t]+#[^\n]*)?$')

    def test_future_compiler_cache_action_pins_remain_eligible(self):
        import re
        for name in ['benchmark.yml', 'release-build.yml']:
            workflow = self.workflow(name)
            def replace_pin(pin):
                return re.sub(r'(Mozilla-Actions/sccache-action@)[^\n]+', lambda match: match[1] + pin, workflow)
            self.assert_immutable_compiler_cache_action(replace_pin('a' * 40 + ' # v0.0.12'))
            self.assert_immutable_compiler_cache_action(replace_pin('b' * 40))
            for pin in ['main', 'v0.0.11', 'a' * 39, 'a' * 41]:
                with self.subTest(workflow=name, pin=pin), self.assertRaises(AssertionError):
                    self.assert_immutable_compiler_cache_action(replace_pin(pin))

    def test_compiler_cache_is_pinned_and_read_only_outside_main(self):
        for name in ['benchmark.yml', 'release-build.yml']:
            workflow = self.workflow(name)
            self.assert_immutable_compiler_cache_action(workflow)
            self.assertIn('version: v0.20.1', workflow)
            self.assertIn('SCCACHE_GHA_ENABLED: "true"', workflow)
            self.assertIn("SCCACHE_GHA_RW_MODE: ${{ " + TRUSTED_MAIN + " && 'READ_WRITE' || 'READ_ONLY' }}", workflow)
            self.assertIn('RUSTC_WRAPPER: sccache', workflow)
            self.assertNotIn('continue-on-error:', workflow)
        release = self.workflow('release-build.yml')
        self.assertLess(release.index('- name: Install native musl compiler'), release.index('uses: Swatinem/rust-cache@'))

    def test_every_native_acceptance_and_release_gate_remains_required(self):
        import re
        release = self.workflow('release-build.yml')
        matrix = re.findall(r'- \{os: ([^,]+), platform: ([^,]+), target: ([^}]+)\}', release)
        self.assertEqual({platform for _, platform, _ in matrix}, {'darwin-arm64', 'darwin-x64', 'linux-x64', 'linux-x64-musl', 'linux-arm64', 'linux-arm64-musl', 'windows-x64'})
        self.assertEqual(len(matrix), 7)
        self.assertIn('os: [macos-15-intel]', release)
        self.assertIn('os: macos-15-intel, platform: darwin-arm64', release)
        self.assertIn('needs: [build, macos-install]', release)
        self.assertIn('lipo cc-switch-tui -verify_arch arm64 x86_64', release)
        ci = self.workflow('ci.yml')
        validation = self.workflow('release-validation.yml')
        publication = self.workflow('release.yml')
        self.assertIn('needs: [metadata, rust, tooling]', ci)
        self.assertIn('needs: [ci, benchmark, packages]', validation)
        self.assertIn('uses: ./.github/workflows/ci.yml', validation)
        self.assertIn('needs: [metadata, validation]', publication)
        self.assertIn('needs: [metadata, sign]', publication)
        self.assertIn("if: startsWith(github.ref, 'refs/tags/v') && github.event_name == 'push'", publication)
        self.assertIn('cancel-in-progress: false', publication.split('  publish:', 1)[1])

    def test_validation_workflows_cannot_sign_or_publish(self):
        for name in ['ci.yml', 'release-validation.yml']:
            workflow = self.workflow(name)
            for forbidden in ['secrets.', 'contents: write', 'gh release ', 'homebrew_handoff.py "$TAG"', 'scripts/release.py sign', 'release_validation:']:
                with self.subTest(workflow=name, forbidden=forbidden):
                    self.assertNotIn(forbidden, workflow)
        ci = self.workflow('ci.yml')
        self.assertTrue(ci.startswith('name: CI\n'))
        self.assertNotIn('tags:', ci)
        self.assertIn('name: Required CI', ci)
        self.assertIn('workflows: ["CI"]', WORKFLOW)
        publication = self.workflow('release.yml')
        self.assertTrue(publication.startswith('name: Release\n'))
        self.assertIn("tags: ['v*']", publication)
        self.assertNotIn('workflow_dispatch:', publication)
        self.assertNotIn('workflow_call:', publication)
        self.assertIn('test "$REF_NAME" = "v$version"', publication)
        self.assertIn('git merge-base --is-ancestor HEAD origin/main', publication)
        self.assertIn('test -f "docs/releases/v$version.md"', publication)

    def test_aggregate_gates_fail_closed_for_failed_skipped_or_missing_dependencies(self):
        for name, dependencies in [('ci.yml', ['metadata', 'rust', 'tooling']),
                                   ('release-validation.yml', ['ci', 'benchmark', 'packages'])]:
            workflow = self.workflow(name)
            code = textwrap.dedent(workflow.split("python3 - <<'PY'\n", 1)[1].split('\n          PY', 1)[0])
            success = {dependency: {'result': 'success'} for dependency in dependencies}
            with patch.dict(os.environ, {'RESULTS': json.dumps(success)}):
                exec(compile(code, name, 'exec'), {})
            for dependency in dependencies:
                for result in ['failure', 'cancelled', 'skipped', None]:
                    values = copy.deepcopy(success)
                    if result is None: del values[dependency]
                    else: values[dependency]['result'] = result
                    with self.subTest(workflow=name, dependency=dependency, result=result), patch.dict(os.environ, {'RESULTS': json.dumps(values)}), self.assertRaises(SystemExit):
                        exec(compile(code, name, 'exec'), {})



if __name__ == '__main__': unittest.main()
