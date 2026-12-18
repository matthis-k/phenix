# Agent guidance

This repository owns the shared Rust plugin lifecycle and contribution registry. Check phenix-ai and phenix-canvas for consumer behavior.

## Issues and pull requests

- Answer questions directly. Before filing, search open and closed issues and PRs in the owning and affected repositories. Reuse the matching thread.
- Report bugs and feature requests in issues with the expected outcome. For bugs, comment there with reproduction evidence and the cause or remaining uncertainty.
- Branch from verified `dev`. Open a PR to `dev` for a concrete diff. Link issues with `Refs owner/repo#N`. Keep review fixes on that PR. Report checks and gaps.
- Local work can proceed offline. Follow the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) when publishing. Merge only with delegated authority. Keep issues open until acceptance on `main`.
- Before promotion, [reconcile documentation](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#reconcile-documentation). Squash topics into `dev` and releases into `main`. Merge `main` back into `dev` normally.

## Local requirements

- Follow [CONTRIBUTING.md](CONTRIBUTING.md).
- Keep this crate free of graph, storage, kernel, agent, UI and product dependencies.
- Preserve typed contribution identity, revision-lease lifetime and exact failure ownership across API changes.
- Add regression tests to the owning module or `tests/`; verify with `nix run .#phenix-maintenance -- test rust`.

## Code review

For Rust changes, apply the [Phenix quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
Keep registration and lease ownership here. A new plugin must not require this crate to know its product.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
