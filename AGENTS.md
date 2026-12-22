# Agent guidance

## Issues and pull requests

- Answer questions directly. Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread.
- Report bugs and feature requests as the [shared guide](CONTRIBUTING.md#from-report-to-acceptance) describes. Keep issues open until acceptance on `main`.
- Follow the [branch and pin lifecycle](https://github.com/matthis-k/phenix-flake-ci/blob/dev/docs/lifecycle.md) for branches, PRs, pins and promotion. Merge only with delegated authority.

## Code review

For cross-product changes, use the [code quality guide](docs/code-quality.md).
Identify the owner of the changed rule and check one likely follow-up edit.

## Working in the root

- Keep this repository aggregation-only. Find the [owner](CONTRIBUTING.md#find-the-owner) and follow its local constraints and checks.
- Use the root workspace apps (`nix run .#init-workspace`, `nix run .#nixdev`, `nix run .#workspace-overrides`) for discovery and local evaluation. Update providers before consumers and regenerate consumer locks after provider merges.
- Run `nix run .#phenix-maintenance -- all` for the full root gate. Keep checks in the owning repository.
- Run the narrow check while iterating and the owning repository's full gate before merge. Use the root lock graph to find consumers affected by a shared contract.
- Stage and commit per repository; never stage a whole workspace. A local commit stays local; pushes, lock updates and destructive Git operations need the permission granted for the task.
- Keep logs, result links, caches, temporary workflows and generated diagnostics out of commits.
- Consult the [shared vocabulary](CONTRIBUTING.md#shared-vocabulary) when terms cross repositories and the [engineering references](CONTRIBUTING.md#shared-engineering-practices) as needed.
- Before a [release](CONTRIBUTING.md#compose-a-release), check the selected revisions with `nix run .#phenix-maintenance -- check pin-policy`. Report the commands, results and remaining gaps.
