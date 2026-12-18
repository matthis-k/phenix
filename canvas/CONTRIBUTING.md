# Contributing to Phenix Canvas

See the [shared Phenix guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance)
for reports and review. Search open and closed issues and PRs before filing.
Use an issue for a bug or feature request. Describe the outcome you need.
An example is enough to start.

For a concrete change, branch from verified `dev` and target `dev` in the PR.
Link relevant issues, explain what changed and report checks and gaps.
Keep feedback on the same PR. See [integration and releases](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#work-in-parallel).

## Canvas checks

Read the [architecture and interaction rules](AGENTS.md#architecture-rules)
and [interaction contract](docs/interactions.md). Exercise affected tools in
the relevant composition. For extension changes, check core-only behavior,
external plugins and document round trips. Distinguish automated checks
from tablet verification.
