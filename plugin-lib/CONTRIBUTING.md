# Contributing to Phenix Plugins

Search open and closed issues and PRs before filing. Report bugs and feature
requests as the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) describes. For a concrete change, open a
PR against `dev` following the [branch and pin lifecycle](https://github.com/matthis-k/phenix-flake-ci/blob/dev/docs/lifecycle.md).

## Plugin checks

Use the [local checks](AGENTS.md#local-requirements). For public API changes,
check the affected consumers in Phenix AI and Canvas and report any gaps.

For Rust changes, consult the [code quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
The `code-quality` artifact highlights review candidates without changing required checks.
