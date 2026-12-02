#!/usr/bin/env python3
"""Build release metadata from a fixed, verified asset set; never publish by itself."""
import argparse
import hashlib
import json
import os
import re
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPO = 'zydo/cc-switch-tui'
PLATFORMS = ['darwin-arm64', 'darwin-x64', 'darwin-universal', 'linux-x64',
             'linux-x64-musl', 'linux-arm64', 'linux-arm64-musl', 'windows-x64']
RELEASE_PLATFORMS = [p for p in PLATFORMS if p not in {'darwin-arm64', 'darwin-x64'}]


def filename(platform):
    if platform not in PLATFORMS:
        raise ValueError('Unknown platform')
    return f'cc-switch-tui-{platform}' + ('.zip' if platform == 'windows-x64' else '.tar.gz')


def version():
    value = tomllib.loads((ROOT / 'src-tauri/Cargo.toml').read_text())['package']['version']
    if not re.fullmatch(r'\d+\.\d+\.\d+(?:-[A-Za-z0-9.-]+)?', value):
        raise ValueError('Unsupported Cargo release version')
    return value


def package(binary, platform, output):
    output.mkdir(parents=True, exist_ok=True)
    destination = output / filename(platform)
    name = 'cc-switch-tui.exe' if platform == 'windows-x64' else 'cc-switch-tui'
    if not binary.is_file() or binary.is_symlink():
        raise ValueError('Missing regular binary')
    if destination.suffix == '.zip':
        with zipfile.ZipFile(destination, 'w', zipfile.ZIP_DEFLATED) as archive:
            archive.write(binary, name)
            archive.write(ROOT / 'LICENSE', 'LICENSE')
    else:
        with tarfile.open(destination, 'w:gz') as archive:
            archive.add(binary, name, recursive=False)
            archive.add(ROOT / 'LICENSE', 'LICENSE', recursive=False)
    checksums(output)
    return destination


def checksums(directory):
    lines = []
    for path in sorted(directory.iterdir()):
        if path.is_file() and path.name not in {'checksums.txt', 'checksums.txt.minisig'}:
            lines.append(f'{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n')
    (directory / 'checksums.txt').write_text(''.join(lines))


def prepare(directory):
    for path in directory.iterdir():
        if path.name.endswith(('.tar.gz', '.zip')) and path.name not in {filename(p) for p in RELEASE_PLATFORMS}:
            raise ValueError(f'Unaccepted release package: {path.name}')
    for platform in RELEASE_PLATFORMS:
        path = directory / filename(platform)
        if not path.is_file() or path.is_symlink():
            raise ValueError(f'Missing release asset: {path.name}')
    for name in ['install.sh', 'install.ps1']:
        (directory / name).write_bytes((ROOT / name).read_bytes())
    checksums(directory)


def sign(directory, public_key):
    prepare(directory)
    secret = os.environ.get('CC_SWITCH_TUI_MINISIGN_SECRET_KEY')
    if not secret:
        raise ValueError('Signing secret is not configured')
    with tempfile.TemporaryDirectory(prefix='release-key-') as temporary:
        key = Path(temporary) / 'key'
        with open(key, 'x', opener=lambda p, flags: os.open(p, flags, 0o600)) as stream:
            stream.write(secret)
        def sign_one(path):
            signature = Path(str(path) + '.minisig')
            subprocess.run(['minisign', '-S', '-s', str(key), '-m', str(path), '-x', str(signature)], check=True)
            subprocess.run(['minisign', '-Vm', str(path), '-p', str(public_key), '-x', str(signature)], check=True)
        for name in [filename(p) for p in RELEASE_PLATFORMS] + ['install.sh', 'install.ps1']:
            sign_one(directory / name)
        base = f'https://github.com/{REPO}/releases/download/v{version()}'
        def entry(platform):
            name = filename(platform)
            return {'url': f'{base}/{name}',
                    'signature': (directory / (name + '.minisig')).read_text().strip()}
        manifest = {'version': f'v{version()}', 'pub_date': datetime.now(timezone.utc).isoformat(), 'platforms': {
            'darwin-aarch64': entry('darwin-universal'),
            'darwin-x86_64': entry('darwin-universal'),
            'windows-x86_64': entry('windows-x64'),
        }}
        for arch, target in [('x64', 'x86_64'), ('arm64', 'aarch64')]:
            item = entry(f'linux-{arch}-musl')
            item['variants'] = {'musl': entry(f'linux-{arch}-musl'), 'glibc': entry(f'linux-{arch}')}
            manifest['platforms'][f'linux-{target}'] = item
        (directory / 'latest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        sign_one(directory / 'latest.json')
        checksums(directory)
        sign_one(directory / 'checksums.txt')


def should_promote(tag, current):
    def stable(value):
        match = re.fullmatch(r'v(\d+)\.(\d+)\.(\d+)', value)
        if not match:
            raise ValueError('Latest stable release must have a vX.Y.Z tag')
        return tuple(map(int, match.groups()))
    if '-' in tag:
        return False
    return not current or stable(tag) > stable(current)


def promote_from_github(tag):
    import urllib.request
    import urllib.error
    request = urllib.request.Request(
        f'https://api.github.com/repos/{REPO}/releases/latest',
        headers={'Authorization': 'Bearer ' + os.environ['GH_TOKEN'],
                 'User-Agent': 'release-version-selection'})
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            current = json.load(response)['tag_name']
    except urllib.error.HTTPError as error:
        if error.code != 404:
            raise
        current = ''
    return should_promote(tag, current)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('version')
    p = sub.add_parser('promote')
    p.add_argument('tag')
    p = sub.add_parser('package')
    p.add_argument('binary', type=Path)
    p.add_argument('platform', choices=PLATFORMS)
    p.add_argument('output', type=Path)
    p = sub.add_parser('prepare')
    p.add_argument('directory', type=Path)
    p = sub.add_parser('sign')
    p.add_argument('directory', type=Path)
    p.add_argument('--public-key', type=Path, default=ROOT / 'src-tauri/updater/minisign.pub')
    args = parser.parse_args()
    if args.command == 'version':
        print(version())
    elif args.command == 'promote':
        print(str(promote_from_github(args.tag)).lower())
    elif args.command == 'package':
        print(package(args.binary, args.platform, args.output))
    elif args.command == 'prepare':
        prepare(args.directory)
    else:
        sign(args.directory, args.public_key)


if __name__ == '__main__':
    main()
