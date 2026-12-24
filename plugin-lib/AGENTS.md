# Agent guidance

This repository owns the shared Rust plugin lifecycle and contribution registry. Check phenix-ai and phenix-canvas for consumer behavior.

## Issues and pull requests

- Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread. Report bugs and feature requests as the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) describes.
- Follow the [branch and pin lifecycle](https://github.com/matthis-k/phenix-flake-ci/blob/dev/docs/lifecycle.md) for branches, PRs, pins and promotion. Merge only with delegated authority.

## Local requirements

- Follow [CONTRIBUTING.md](CONTRIBUTING.md).
- Keep this crate free of graph, storage, kernel, agent, UI and product dependencies.
- Preserve typed contribution identity, revision-lease lifetime and exact failure ownership across API changes.
- Add regression tests to the owning module or `tests/`; verify with `nix run .#phenix-maintenance -- test rust`.

## Code review

For Rust changes, apply the [Phenix quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
Keep registration and lease ownership here. A new plugin must not require this crate to know its product.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
