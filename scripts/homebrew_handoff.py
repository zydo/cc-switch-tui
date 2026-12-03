#!/usr/bin/env python3
"""Publish the verified stable release formula directly to the Homebrew tap."""

import argparse
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import tempfile
import time
import sys

TAP = "zydo/homebrew-tap"
SOURCE = "zydo/cc-switch-tui"
DATA = "Formula/cc-switch-tui.rb"
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "packaging/homebrew"))
import update_formula

GITHUB_HOST_KEY = "github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"


def fetch(path):
    return json.loads(update_formula.fetch("https://api.github.com/" + path))


def publish_formula(version, source_sha, release_id, private_key):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version) or not re.fullmatch(
        r"[0-9a-f]{40}", source_sha
    ):
        raise ValueError("Stable version and immutable source SHA required")
    if type(release_id) is not int or release_id <= 0 or not private_key.strip():
        raise ValueError(
            "Release identity and dedicated deployment credential required"
        )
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
    candidate = update_formula.generate(version)
    with tempfile.TemporaryDirectory(prefix="homebrew-release-") as tmp:
        root = Path(tmp)
        key = root / "deploy-key"
        hosts = root / "known-hosts"
        repo = root / "tap"
        with open(
            key, "x", opener=lambda path, flags: os.open(path, flags, 0o600)
        ) as stream:
            stream.write(private_key.rstrip() + "\n")
        hosts.write_text(GITHUB_HOST_KEY + "\n")
        env = os.environ.copy()
        env.pop("SSH_AUTH_SOCK", None)
        env.pop("HOMEBREW_TAP_REQUEST_KEY", None)
        env.pop("GH_TOKEN", None)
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
        git("config", "user.name", "github-actions[bot]")
        git(
            "config",
            "user.email",
            "41898282+github-actions[bot]@users.noreply.github.com",
        )
        for attempt in range(3):
            git("fetch", "--depth=1", "origin", "main")
            git("reset", "--hard", "FETCH_HEAD")
            if fetch(f"repos/{SOURCE}/releases/latest")["id"] != release_id:
                print("Skip release superseded while updating the tap")
                return False
            path = repo / DATA
            existing = path.read_text() if path.exists() else ""
            current = re.search(r'^  version "(\d+\.\d+\.\d+)"$', existing, re.M)
            if current and tuple(map(int, current[1].split("."))) > tuple(
                map(int, version.split("."))
            ):
                print("Tap already carries a newer stable release")
                return False
            if existing == candidate:
                print("Tap already carries the verified formula")
                return False
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(candidate)
            git("add", "--", DATA)
            if git("diff", "--cached", "--name-only", output=True) != DATA:
                raise ValueError("Release update may change only its formula")
            git("commit", "-m", f"cc-switch-tui {version}")
            try:
                git("push", "origin", "HEAD:refs/heads/main")
                print(
                    f"Published cc-switch-tui {version} formula; tap CI validates the update"
                )
                return True
            except subprocess.CalledProcessError:
                if attempt == 2:
                    raise
                time.sleep(2)
    return False


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("source_sha")
    parser.add_argument("release_id", type=int)
    args = parser.parse_args()
    publish_formula(
        args.version.removeprefix("v"),
        args.source_sha,
        args.release_id,
        os.environ["HOMEBREW_TAP_REQUEST_KEY"],
    )
