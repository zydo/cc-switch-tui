#!/usr/bin/env python3
"""Validate metadata-only dependency scope, not a client-side CI timing model."""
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
        self.assertIn('pull_request_target:', WORKFLOW)
        self.assertIn("github.actor == 'dependabot[bot]'", WORKFLOW)
        self.assertNotIn('run_started_at', WORKFLOW)
        self.assertIn('Approval is not a CI attestation', WORKFLOW)
        self.assertNotIn('--admin', WORKFLOW)


if __name__ == '__main__': unittest.main()
