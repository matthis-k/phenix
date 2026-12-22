# Agent guidance

This repository owns the shared Qt Quick Controls style and QML components. Check phenix-de and phenix-canvas for host behavior.

## Issues and pull requests

- Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread. Report bugs and feature requests as the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) describes.
- Follow the [branch and pin lifecycle](https://github.com/matthis-k/phenix-flake-ci/blob/dev/docs/lifecycle.md) for branches, PRs, pins and promotion. Merge only with delegated authority.

## Local requirements

- Follow [CONTRIBUTING.md](CONTRIBUTING.md) and the behavior contract in [README.md](README.md).
- Keep reusable styling, controls and QML components here; do not fetch or authorize system operations from library controls.
- Preserve the public `Phenix.Style`, `Phenix.Ui` and `Phenix.Hints` modules and verify behavior with headless Qt tests.
- CI and git hooks are generated from `modules/development.nix`; edit the Nix declaration rather than `.github/workflows/ci.yml`.

## Code review

For Qt QML changes, apply the [Phenix quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
Keep shared appearance and gesture behavior reusable. A second host must be able to supply a different action without importing Quickshell.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
