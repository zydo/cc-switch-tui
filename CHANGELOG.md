# Changelog

Changes to the independently maintained **CC-Switch TUI** project are recorded here.
Its version sequence is separate from upstream CC-Switch CLI.

## Unreleased

- Establish the independent `cc-switch-tui` command, package and release identity.
- Separate manager storage, runtime resources, update signing and distribution from upstream.
- Prepare an independent Homebrew formula; it is not a published stable release.
- Remove inherited release automation, old release documents and legacy version tags; keep the fork-start archive branch.
- Retain the existing TUI and scriptable CLI. The rename avoids naming conflicts; it does not introduce a new TUI.
- Keep third-party provider presets without upstream affiliation flags, referral links or promotional styling.
- Replace inherited promotional material with fork-specific documentation and explicit upstream attribution.

## Fork starting point

This project starts from **CC-Switch CLI v5.11.4** (`9a2bdf5a`). The original tree,
including its historical changelog and release notes, is retained in the fixed
[`upstream-base/v5.11.4` archive branch](https://github.com/zydo/cc-switch-tui/tree/upstream-base/v5.11.4).
Those versions are not CC-Switch TUI releases; this project starts at **0.1.0** and
has not published a release or version tag.
