# Agent guidance

## Issues and pull requests

- Answer questions directly. Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread.
- Report bugs and feature requests in issues with the expected outcome. For bugs, comment there with reproduction evidence and the cause or remaining uncertainty.
- Branch from verified `dev`. Open a PR to `dev` for a concrete diff. Link issues with `Refs owner/repo#N`. Keep review fixes on that PR. Report checks and gaps.
- After dev advances, refresh active topics at safe checkpoints. Maintain the [manual verification queue](CONTRIBUTING.md#shared-verification-queue) in PR descriptions. [Test parallel changes together](CONTRIBUTING.md#test-parallel-changes-together) and give one pinned launch per app with a numbered checklist.
- Local work can proceed offline. Follow the [shared guide](CONTRIBUTING.md#from-report-to-acceptance) when publishing. Merge only with delegated authority. Keep issues open until acceptance on `main`.
- Before promotion, [reconcile documentation](CONTRIBUTING.md#reconcile-documentation). Squash topics into `dev` and releases into `main`. Merge `main` back into `dev` normally.

## Code review

For cross-product changes, use the [code quality guide](docs/code-quality.md).
Identify the owner of the changed rule and check one likely follow-up edit.

## Working in the root

- Keep this repository aggregation-only. Find the [owner](CONTRIBUTING.md#find-the-owner) and follow its local constraints and checks.
- Use the root workspace apps (`nix run .#init-workspace`, `nix run .#nixdev`, `nix run .#workspace-overrides`) for discovery and local evaluation. Update providers before consumers and regenerate consumer locks after provider merges.
- On revisions with `modules/development.nix`, run `nix run .#phenix-maintenance -- all` for the full root gate. Older revisions with `maintenance.nix` use `devenv test`. Keep checks in the owning repository.
- Keep logs, result links, caches, local devenv state, temporary workflows and generated diagnostics out of commits.
- Consult the [shared vocabulary](CONTRIBUTING.md#shared-vocabulary) when terms cross repositories and the [engineering references](CONTRIBUTING.md#shared-engineering-practices) as needed.
- Before a [checkpoint](CONTRIBUTING.md#cut-a-checkpoint), verify the selected revisions and the final lock. Report the commands, results and remaining gaps.
