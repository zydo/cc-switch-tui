#!/usr/bin/env python3
"""Publish a data-only tap request after a stable release; never push tap main."""

import argparse
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import tempfile
import time
import urllib.request

TAP = "zydo/homebrew-tap"
SOURCE = "zydo/cc-switch-tui"
DATA = ".github/release-requests/cc-switch-tui.json"


def fetch(path):
    request = urllib.request.Request(
        "https://api.github.com/" + path, headers={"User-Agent": "release-handoff"}
    )
    if token := os.environ.get("GH_TOKEN"):
        request.add_unredirected_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(request, timeout=30) as response:
        raw = response.read(2 * 1024 * 1024 + 1)
    if len(raw) > 2 * 1024 * 1024:
        raise ValueError("GitHub response exceeds limit")
    return json.loads(raw)


def publish_request(version, source_sha, release_id, private_key):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version) or not re.fullmatch(
        r"[0-9a-f]{40}", source_sha
    ):
        raise ValueError("Stable version and immutable source SHA required")
    if type(release_id) is not int or release_id <= 0 or not private_key.strip():
        raise ValueError("Release identity and dedicated request credential required")
    release = fetch(f"repos/{SOURCE}/releases/tags/v{version}")
    if (
        release["id"] != release_id
        or release["draft"]
        or release["prerelease"]
        or release["tag_name"] != f"v{version}"
    ):
        raise ValueError("Published stable release does not match request")
    if fetch(f"repos/{SOURCE}/releases/latest")["id"] != release_id:
        print("Skip Homebrew handoff for non-latest stable release")
        return False
    target = fetch(f"repos/{SOURCE}/git/ref/tags/v{version}")["object"]
    for _ in range(4):
        if target["type"] == "commit":
            break
        if target["type"] != "tag":
            raise ValueError("Unsupported release tag object")
        target = fetch(f"repos/{SOURCE}/git/tags/{target['sha']}")["object"]
    if target["type"] != "commit" or target["sha"] != source_sha:
        raise ValueError("Source release tag does not point to the validated commit")
    with tempfile.TemporaryDirectory(prefix="homebrew-handoff-") as tmp:
        root = Path(tmp)
        key = root / "request-key"
        hosts = root / "known-hosts"
        repo = root / "tap"
        key.write_text(private_key)
        key.chmod(0o600)
        meta = fetch("meta")
        keys = meta["ssh_keys"]
        if not keys or any(
            not re.fullmatch(
                r"(ssh-ed25519|ssh-rsa|ecdsa-sha2-nistp256) [A-Za-z0-9+/=]+", k
            )
            for k in keys
        ):
            raise ValueError("Unexpected GitHub SSH host keys")
        hosts.write_text("".join("github.com " + k + "\n" for k in keys))
        env = os.environ.copy()
        env.pop("SSH_AUTH_SOCK", None)
        env["GIT_SSH_COMMAND"] = (
            "ssh -F /dev/null -o BatchMode=yes -o IdentityAgent=none -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile="
            + shlex.quote(str(hosts))
            + " -i "
            + shlex.quote(str(key))
        )

        def git(*args, output=False):
            command = ["git", "-C", str(repo), *args]
            return (
                subprocess.check_output(command, env=env, text=True).strip()
                if output
                else subprocess.run(command, env=env, check=True)
            )

        subprocess.run(
            [
                "git",
                "clone",
                "--depth=1",
                "--single-branch",
                "--branch",
                "main",
                f"git@github.com:{TAP}.git",
                str(repo),
            ],
            env=env,
            check=True,
        )
        base = git("rev-parse", "HEAD", output=True)
        branch = f"release/cc-switch-tui/v{version}"
        remote = git(
            "ls-remote", "--heads", "origin", f"refs/heads/{branch}", output=True
        )
        if remote:
            git("fetch", "--depth=1", "origin", f"refs/heads/{branch}")
            git("switch", "--detach", "FETCH_HEAD")
            old = json.loads((repo / DATA).read_text())
            if any(
                old[k] != v
                for k, v in {
                    "version": version,
                    "source_sha": source_sha,
                    "release_id": release_id,
                }.items()
            ):
                raise ValueError(
                    "Existing version request has different immutable release identity"
                )
            base = old["tap_base_sha"]
        if not re.fullmatch(r"[0-9a-f]{40}", base):
            raise ValueError("Invalid trusted tap base")
        path = repo / DATA
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            json.dumps(
                {
                    "version": version,
                    "source_sha": source_sha,
                    "release_id": release_id,
                    "tap_base_sha": base,
                    "nonce": time.time_ns(),
                },
                sort_keys=True,
            )
            + "\n"
        )
        git("config", "user.name", "Release handoff")
        git("config", "user.email", "noreply@github.com")
        git("add", "--", DATA)
        if git("diff", "--cached", "--name-only", output=True) != DATA:
            raise ValueError("Handoff may change only the request data file")
        git("commit", "-m", f"Request cc-switch-tui v{version} formula update")
        git("push", "origin", f"HEAD:refs/heads/{branch}")
    print(
        f"Homebrew request delivered for {version}; tap validates and starts its updater automatically"
    )
    return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("source_sha")
    parser.add_argument("release_id", type=int)
    args = parser.parse_args()
    publish_request(
        args.version.removeprefix("v"),
        args.source_sha,
        args.release_id,
        os.environ["HOMEBREW_TAP_REQUEST_KEY"],
    )
