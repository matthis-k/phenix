# Agent guidance

Start here for any Phenix work. This repository holds the ecosystem's combined state and no product code.

| You need to | Read |
| --- | --- |
| Find where something belongs | [Find the owner](CONTRIBUTING.md#find-the-owner) |
| Change code in any repository | [Work on a change](docs/workflow/changes.md), then that repository's `AGENTS.md` |
| Know the rules for branches, pins, CI and promotion | [Lifecycle](https://github.com/matthis-k/phenix-flake-ci/blob/dev/docs/lifecycle.md) |
| Report a bug or request | [From report to acceptance](CONTRIBUTING.md#from-report-to-acceptance) |
| Show the owner what is ready | [Review list](docs/workflow/changes.md#review-list-and-queue) |
| Release | [Compose a release](CONTRIBUTING.md#compose-a-release) |

## Always

- Answer questions directly. Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread.
- Merge only what the owner approved, through the queue. Keep issues open until acceptance on `main`.
- Edit in `changes/`, never in `repos/`. Stage and commit per repository. Pushes, lock updates and destructive Git operations need the permission granted for the task.
- Run the narrow check while iterating and the owning repository's full gate before asking for review.
- Keep logs, result links, caches, temporary workflows and generated diagnostics out of commits.

## In this repository

- Keep it aggregation-only, and keep checks in the owning repository. Run `nix run .#phenix-maintenance -- all` for the full root gate.
- Update the root lock as its own change, after a batch of merges.
- For cross-product changes, use the [code quality guide](docs/code-quality.md). Check one likely follow-up edit.
- Consult the [shared vocabulary](CONTRIBUTING.md#shared-vocabulary) when terms cross repositories.
