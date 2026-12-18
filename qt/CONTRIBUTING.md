# Contributing to Phenix Qt Lib

See the [shared Phenix guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance)
for reports and review. Search open and closed issues and PRs before filing.
Use an issue for a bug or feature request. Describe the outcome you need.
An example is enough to start.

For a concrete change, branch from verified `dev` and target `dev` in the PR.
Link relevant issues, explain what changed and report checks and gaps.
Keep feedback on the same PR. See [integration and releases](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#work-in-parallel).

## Qt checks

Follow the [component contracts](README.md) and [local checks](AGENTS.md#local-requirements).
For shared controls, verify affected host behavior as well as headless Qt tests.

For Qt QML changes, consult the [code quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
The `code-quality` artifact highlights review candidates without changing required checks.
