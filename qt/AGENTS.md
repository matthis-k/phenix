# Agent guidance

This repository owns the shared Qt Quick Controls style and QML components. Check phenix-de and phenix-canvas for host behavior.

## Issues and pull requests

- Answer questions directly. Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread.
- Report bugs and feature requests in issues with the expected outcome. For bugs, comment there with reproduction evidence and the cause or remaining uncertainty.
- Branch from verified `dev`. Open a PR to `dev` for a concrete diff. Link issues with `Refs owner/repo#N`. Keep review fixes on that PR. Report checks and gaps.
- Local work can proceed offline. Follow the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) when publishing. Merge only with delegated authority. Keep issues open until acceptance on `main`.
- Before promotion, [reconcile documentation](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#reconcile-documentation). Squash topics into `dev` and releases into `main`. Merge `main` back into `dev` normally.

## Local requirements

- Follow [CONTRIBUTING.md](CONTRIBUTING.md) and the behavior contract in [README.md](README.md).
- Keep reusable styling, controls and QML components here; do not fetch or authorize system operations from library controls.
- Preserve the public `Phenix.Style`, `Phenix.Ui` and `Phenix.Hints` modules and verify behavior with headless Qt tests.
- CI and git hooks are generated from `modules/development.nix`; edit the Nix declaration rather than `.github/workflows/ci.yml`.

## Code review

For Qt QML changes, apply the [Phenix quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
Keep shared appearance and gesture behavior reusable. A second host must be able to supply a different action without importing Quickshell.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
