# Agent guidance

This repository owns desktop integration and currently contains the graphical shell in `configs/phenix-shell`. Trace shared controls across Canvas and the shell. Check phenix-hosts for machine policy.

## Issues and pull requests

- Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread. Report bugs and feature requests as the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) describes.
- Follow the [branch and pin lifecycle](https://github.com/matthis-k/phenix-flake-ci/blob/dev/docs/lifecycle.md) for branches, PRs, pins and promotion. Merge only with delegated authority.

## Code review

For Qt QML changes, apply the [Phenix quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
Use Phenix.Ui for shared controls. A different Shell action should only require a host change. Check binding lifetime and layout ownership on the affected surface.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
