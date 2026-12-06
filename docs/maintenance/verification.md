# Verification and independent review

Current CC-Switch TUI project policy for coding agents (English only).

## Default: verify your own change

Before declaring a code change complete:

1. Define the requirements, acceptance criteria and task boundaries before development, and keep changes within them: no unrelated refactoring or behavior changes. When a confirmed issue also exists upstream and fixing it would expand the task, prefer upstream parity.
2. Run targeted tests for what changed, and the full formatting, lint and test suite on the final candidate. Anything that executes code runs through `scripts/sandbox.sh`.
3. Exercise changed runtime behavior for real, not only through unit tests: running the code finds problems that reading it misses.
4. Read the complete diff once more before reporting.

Report pre-existing or out-of-scope problems you notice instead of fixing them.

## Independent review for high-risk changes

The author of a change reads it with their intent in mind and tends not to see what is missing. A reviewer without that context has to work out from the requirements how the code meets them, which is where missed cases show up.

Start one fresh subagent, with no inherited conversation context, when the change touches:

- writes to live app configuration files,
- credentials, secrets or their isolation,
- database schema or migrations,
- import, export or sync of user data.

The user may also ask for a review of any change.

- **Brief:** goal, intended behavior, acceptance criteria, task boundaries, the exact diff range (record the base commit at task start; mark new files with `git add -N`), relevant docs, and read-only validation commands. Tell the user what the reviewer was given.
- **Keep it blind:** do not describe the implementation approach, what was fixed or known concerns. The reviewer is read-only.
- **Findings:** severity (blocker, high, medium, low), file and line, a concrete failure scenario and a suggested direction, or an explicit "no findings".
- **Afterwards:** validate each finding against the source before acting on it; fix the confirmed in-scope ones and verify each fix with a test or a reproduction. Re-review only if a fix is substantial. The work is complete when no confirmed blocker, high-severity or data-integrity finding remains.
