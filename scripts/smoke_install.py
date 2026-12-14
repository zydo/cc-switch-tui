#!/usr/bin/env python3
"""Install real built archives through the public scripts in a disposable HOME."""
import argparse
import functools
import hashlib
import http.server
import os
import shutil
import subprocess
import tempfile
import threading
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('assets', type=Path)
    parser.add_argument('version')
    parser.add_argument('--glibc', action='store_true')
    args = parser.parse_args()
    assets = args.assets.resolve()
    with tempfile.TemporaryDirectory(prefix='cc-switch-install-smoke-') as tmp:
        root = Path(tmp)
        served = root / 'server/download' / ('v' + args.version)
        served.mkdir(parents=True)
        for path in assets.iterdir():
            if path.is_file():
                shutil.copy2(path, served / path.name)
        class ReleaseHandler(http.server.SimpleHTTPRequestHandler):
            extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, '.txt': 'application/octet-stream'}
        handler = functools.partial(ReleaseHandler, directory=str(root / 'server'))
        server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            home = root / 'home'
            home.mkdir()
            env = os.environ.copy()
            env.update({'HOME': str(home), 'USERPROFILE': str(home),
                        'CC_SWITCH_TUI_CONFIG_DIR': str(home / '.cc-switch-tui'),
                        'CC_SWITCH_TUI_TEST_HOME': str(home),
                        'CLAUDE_CONFIG_DIR': str(home / '.claude'), 'CODEX_HOME': str(home / '.codex'),
                        'XDG_CONFIG_HOME': str(home / '.config'), 'XDG_RUNTIME_DIR': str(home / '.runtime'),
                        'XDG_STATE_HOME': str(home / '.state'), 'CC_SWITCH_TUI_INSTALL_DIR': str(home / 'bin'),
                        'CC_SWITCH_TUI_RELEASES_URL': f'http://127.0.0.1:{server.server_port}',
                        'CC_SWITCH_TUI_FORCE': '1', 'CC_SWITCH_TUI_LINUX_LIBC': 'glibc' if args.glibc else 'auto'})
            windows = os.name == 'nt'
            command = (['pwsh', '-NoProfile', '-File', str(ROOT / 'install.ps1'), args.version] if windows
                       else ['bash', str(ROOT / 'install.sh'), args.version])
            binary = home / 'bin' / ('cc-switch-tui.exe' if windows else 'cc-switch-tui')
            if not windows:
                binary.mkdir(parents=True, mode=0o700)
                collision = subprocess.run(command, env=env, stdin=subprocess.DEVNULL, capture_output=True)
                assert collision.returncode != 0, 'Installer accepted a directory as an executable'
                assert binary.stat().st_mode & 0o777 == 0o700
                binary.rmdir()
            subprocess.run(command, env=env, check=True, stdin=subprocess.DEVNULL)
            result = subprocess.check_output([str(binary), '--version'], env=env, text=True).strip()
            assert result == f'cc-switch-tui {args.version}', result
            subprocess.run([str(binary), 'completions', 'bash'], env=env, check=True, stdout=subprocess.DEVNULL)
            before = binary.read_bytes()
            # Repeat with a corrupt advertised checksum: replacement must fail closed.
            checksum_file = served / 'checksums.txt'
            checksum_file.write_text('\n'.join('0' * 64 + line[64:] for line in checksum_file.read_text().splitlines()) + '\n')
            failed = subprocess.run(command, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True)
            assert failed.returncode != 0, 'Corrupt checksum was accepted'
            assert 'SHA-256' in failed.stdout + failed.stderr
            assert hashlib.sha256(binary.read_bytes()).digest() == hashlib.sha256(before).digest()
            for path in ['.cc-switch', '.claude', '.codex', '.cc-switch-tui']:
                assert not (home / path).exists(), f'Installer/smoke touched app state: {path}'
            print(f'PASS: real install, execution, completions and corrupt-update rejection: {result}')
        finally:
            server.shutdown()
            server.server_close()
            thread.join()


if __name__ == '__main__':
    main()
