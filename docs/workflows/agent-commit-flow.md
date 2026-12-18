# Commit and publish

Follow [report intake and acceptance](../../CONTRIBUTING.md#from-report-to-acceptance)
and [the branch workflow](../../CONTRIBUTING.md#work-in-parallel).

Use `git status`, `git diff` and `git diff --cached` in the owning worktree.
A local commit stays local. Push the topic branch when publication is requested.
Stitch selects repositories and executes supplied commands. Use Git to commit
or push and Nix to update consumer locks after the provider lands.

For a read-only overview, run
`stitch exec --all --order providers-first -- git status --short`.
Review each affected repository instead of staging entire workspaces.
