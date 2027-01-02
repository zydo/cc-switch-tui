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
            self.assertNotIn('--auto', merge)
            self.assertIn('--merge', merge)
            self.assertIn(SHA, merge)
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

    def test_verified_ci_is_required_and_no_pr_code_executes(self):
        self.assertNotRegex(WORKFLOW, r'(?m)^\s*-\s*uses:')
        self.assertIn('workflow_run:', WORKFLOW)
        self.assertNotIn('pull_request_target:', WORKFLOW)
        self.assertIn("github.event.workflow_run.actor.login == 'dependabot[bot]'", WORKFLOW)
        self.assertNotIn('run_started_at', WORKFLOW)
        self.assertIn("github.event.workflow_run.conclusion == 'success'", WORKFLOW)
        self.assertIn(".merged == true", WORKFLOW)
        self.assertIn('--force-with-lease="$ref:$SHA"', WORKFLOW)
        self.assertNotIn('--admin', WORKFLOW)



TRUSTED_MAIN = "github.ref == 'refs/heads/main' && (github.event_name == 'push' || github.event_name == 'workflow_dispatch')"


class CiEfficiencyTests(unittest.TestCase):
    def workflow(self, name):
        return (ROOT / '.github/workflows' / name).read_text()

    def all_workflows(self):
        return sorted(path.name for path in (ROOT / '.github/workflows').glob('*.yml'))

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
        blocks = re.findall(r'^      - (?:name: [^\n]+\n        )?uses: Swatinem/rust-cache@[a-f0-9]{40}[^\n]*\n        with:\n((?:          [^\n]+\n)+)', self.workflow('rust-ci.yml'), re.M)
        self.assertEqual(len(blocks), 3)
        for block in blocks:
            self.assertIn('save-if: ${{ ' + TRUSTED_MAIN + ' }}', block)
            self.assertNotIn('cache-workspace-crates: true', block)
        shared = [block for block in blocks if 'shared-key: linux-tests' in block]
        self.assertEqual(len(shared), 2, 'unit and integration tests share one dependency cache')
        fmt = self.workflow('rust-ci.yml').split('  library-only:', 1)[0]
        self.assertNotIn('Swatinem/rust-cache@', fmt)

    def test_release_style_builds_start_from_a_clean_target(self):
        for name in self.all_workflows():
            workflow = self.workflow(name)
            with self.subTest(workflow=name):
                self.assertNotIn('sccache', workflow.lower())
        for name in ['benchmark.yml', 'release-build.yml']:
            with self.subTest(workflow=name):
                self.assertNotIn('Swatinem/rust-cache@', self.workflow(name))

    def test_every_native_acceptance_and_release_gate_remains_required(self):
        import re
        release = self.workflow('release-build.yml')
        matrix = re.findall(r'- \{os: ([^,]+), platform: ([^,]+), target: ([^}]+)\}', release)
        self.assertEqual({platform for _, platform, _ in matrix}, {'darwin-arm64', 'darwin-x64', 'linux-x64', 'linux-x64-musl', 'linux-arm64', 'linux-arm64-musl', 'windows-x64'})
        self.assertEqual(len(matrix), 7)
        self.assertIn('os: [macos-15-intel]', release)
        self.assertIn('os: macos-15-intel, platform: darwin-arm64', release)
        self.assertIn('os: macos-15-intel, platform: darwin-x64', release)
        self.assertIn('needs: [build, macos-install]', release)
        self.assertIn('lipo cc-switch-tui -verify_arch arm64 x86_64', release)
        ci = self.workflow('ci.yml')
        validation = self.workflow('release-validation.yml')
        publication = self.workflow('release.yml')
        self.assertIn('needs: [changes, metadata, rust, tooling]', ci)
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

    def embedded_python(self, name, step):
        workflow = self.workflow(name)
        after = workflow.split(f'name: {step}\n', 1)[1]
        return textwrap.dedent(after.split("python3 - <<'PY'\n", 1)[1].split('\n          PY', 1)[0])

    def run_gate(self, name, step, results):
        code = self.embedded_python(name, step)
        with patch.dict(os.environ, {'RESULTS': json.dumps(results)}):
            exec(compile(code, name, 'exec'), {})

    def test_aggregate_gates_fail_closed_for_failed_skipped_or_missing_dependencies(self):
        ci_success = {'changes': {'result': 'success', 'outputs': {'code': 'true'}},
                      'metadata': {'result': 'success'}, 'rust': {'result': 'success'},
                      'tooling': {'result': 'success'}}
        validation_success = {name: {'result': 'success'} for name in ['ci', 'benchmark', 'packages']}
        for name, step, success in [('ci.yml', 'Require every CI check to succeed', ci_success),
                                    ('release-validation.yml', 'Require CI, benchmarks and all installer checks', validation_success)]:
            self.run_gate(name, step, success)
            for dependency in success:
                for result in ['failure', 'cancelled', 'skipped', None]:
                    values = copy.deepcopy(success)
                    if result is None: del values[dependency]
                    else: values[dependency]['result'] = result
                    with self.subTest(workflow=name, dependency=dependency, result=result), self.assertRaises(SystemExit):
                        self.run_gate(name, step, values)

    def test_documentation_only_changes_may_skip_only_rust_and_tooling(self):
        step = 'Require every CI check to succeed'
        docs = {'changes': {'result': 'success', 'outputs': {'code': 'false'}},
                'metadata': {'result': 'success'}, 'rust': {'result': 'skipped'},
                'tooling': {'result': 'skipped'}}
        self.run_gate('ci.yml', step, docs)
        for dependency, result in [('rust', 'failure'), ('rust', 'cancelled'), ('tooling', 'failure'),
                                   ('metadata', 'skipped'), ('changes', 'failure'), ('changes', None)]:
            values = copy.deepcopy(docs)
            if result is None: del values[dependency]
            else: values[dependency]['result'] = result
            with self.subTest(dependency=dependency, result=result), self.assertRaises(SystemExit):
                self.run_gate('ci.yml', step, values)

    def detect_changes(self, files=None, event='pull_request', error=False, base='b' * 40, head='c' * 40, before=None, sha=None):
        import subprocess, tempfile
        if before is None:
            before = base
        if sha is None:
            sha = head
        code = self.embedded_python('ci.yml', 'Skip Rust and tooling checks for documentation or license-only changes')
        def compare(args):
            if error: raise subprocess.CalledProcessError(1, args)
            pair = f'{before}...{sha}' if event == 'push' else f'{base}...{head}'
            self.assertEqual(args[-1], f'repos/zydo/cc-switch-tui/compare/{pair}')
            return json.dumps({'files': files}).encode()
        with tempfile.NamedTemporaryFile('r+') as output, patch.dict(os.environ, {
                'GITHUB_OUTPUT': output.name, 'GH_REPO': 'zydo/cc-switch-tui', 'EVENT': event,
                'BASE': base, 'HEAD': head, 'BEFORE': before, 'SHA': sha}), patch('subprocess.check_output', side_effect=compare), redirect_stdout(io.StringIO()):
            exec(compile(code, 'ci.yml', 'exec'), {})
            return output.read().strip()

    def test_only_documentation_only_pull_requests_skip_code_checks(self):
        docs = [{'filename': 'README.md'}, {'filename': 'docs/ja/cli.md'}, {'filename': 'assets/agents/pi-dark.svg'}]
        licenses = [{'filename': 'LICENSE'}, {'filename': 'LICENSES/LicenseRef-MITNC-1.0.txt'}, {'filename': 'packaging/LICENSE-MIT'}]
        self.assertEqual(self.detect_changes(docs), 'code=false')
        self.assertEqual(self.detect_changes(licenses), 'code=false')
        self.assertEqual(self.detect_changes(docs + licenses), 'code=false')
        for files in [docs + [{'filename': 'src-tauri/src/lib.rs'}],
                      licenses + [{'filename': 'src-tauri/src/lib.rs'}],
                      [{'filename': 'docs/notes.md', 'previous_filename': 'src-tauri/src/notes.rs'}],
                      [{'filename': '.github/workflows/ci.yml'}],
                      [{'filename': 'README.md'}] * 300, [], None]:
            with self.subTest(files=files):
                self.assertEqual(self.detect_changes(files), 'code=true')
        self.assertEqual(self.detect_changes(docs, error=True), 'code=true')
        self.assertEqual(self.detect_changes(docs, base=''), 'code=true')
        self.assertEqual(self.detect_changes(docs, event='push'), 'code=false')
        self.assertEqual(self.detect_changes(licenses, event='push'), 'code=false')
        self.assertEqual(self.detect_changes(docs, event='push', before='0' * 40), 'code=true')
        for event in ['workflow_dispatch', 'workflow_call']:
            with self.subTest(event=event):
                self.assertEqual(self.detect_changes(docs, event=event), 'code=true')

    def test_push_path_filter_matches_pull_request_classifier(self):
        ci = self.workflow('ci.yml')
        self.assertIn("paths-ignore: ['**.md', 'docs/**', 'assets/**', 'LICENSE', '**/LICENSE', 'LICENSE.*', '**/LICENSE.*', 'LICENSE-*', '**/LICENSE-*', 'LICENSES/**', '**/LICENSES/**']", ci)
        self.assertIn("DOC_SUFFIX = '.md'", ci)
        self.assertIn("DOC_PREFIXES = ('docs/', 'assets/')", ci)
        self.assertIn('def license_path(path):', ci)
        for job in ['rust', 'tooling']:
            self.assertIn(f"  {job}:\n    needs: changes\n    if: needs.changes.outputs.code == 'true'\n", ci)

    def test_dependabot_merge_runs_only_after_ci_finishes(self):
        self.assertIn('types: [completed]', WORKFLOW)
        self.assertIn("branches: ['dependabot/**']", WORKFLOW)
        self.assertNotIn('requested', WORKFLOW)

    def test_every_job_on_a_runner_has_a_timeout(self):
        import re
        for name in self.all_workflows():
            jobs = self.workflow(name).split('\njobs:\n', 1)[1]
            for job, body in re.findall(r'(?m)^  ([A-Za-z0-9_-]+):\n((?:(?:    [^\n]*)?\n)*)', jobs + '\n'):
                if 'runs-on:' in body:
                    with self.subTest(workflow=name, job=job):
                        self.assertRegex(body, r'(?m)^    timeout-minutes: \d+$')

    def test_cargo_commands_respect_the_lockfile_and_checkout_defaults(self):
        import re
        for name in self.all_workflows():
            workflow = self.workflow(name)
            with self.subTest(workflow=name):
                for command in re.findall(r'cargo (?:test|check|build|tree)\b[^\n]*', workflow):
                    self.assertIn('--locked', command)
                self.assertNotIn('github.event.pull_request.head.sha ||', workflow)

    def test_toolchain_and_test_isolation_have_one_source(self):
        action = (ROOT / '.github/actions/setup-rust/action.yml').read_text()
        self.assertIn('src-tauri/rust-toolchain.toml', action)
        self.assertRegex(action, r'uses: dtolnay/rust-toolchain@[a-f0-9]{40}')
        for name in self.all_workflows():
            workflow = self.workflow(name)
            with self.subTest(workflow=name):
                self.assertNotIn('dtolnay/rust-toolchain', workflow)
                self.assertNotIn('toolchain: 1.', workflow)
                self.assertNotIn('export HOME=', workflow)
        self.assertEqual(self.workflow('rust-ci.yml').count('. ../scripts/isolated-test-env.sh "$(mktemp -d)"'), 3)
        sandbox = (ROOT / 'scripts/sandbox.sh').read_text()
        self.assertIn('. /work/scripts/isolated-test-env.sh /home/tester', sandbox)
        self.assertNotIn('RUST_VERSION="1.', sandbox)



if __name__ == '__main__': unittest.main()
