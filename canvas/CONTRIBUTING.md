# Contributing to Phenix Canvas

Search open and closed issues and PRs before filing. Report bugs and feature
requests as the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) describes. For a concrete change, open a
PR against `dev` following the [branch and pin lifecycle](https://github.com/matthis-k/phenix-flake-ci/blob/dev/docs/lifecycle.md).

## Canvas checks

Read the [architecture and interaction rules](AGENTS.md#architecture-rules)
and [interaction contract](docs/interactions.md). Exercise affected tools in
the relevant composition. For extension changes, check core-only behavior,
external plugins and document round trips. Distinguish automated checks
from tablet verification.
