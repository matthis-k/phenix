# Contributing to Phenix Qt Lib

Search open and closed issues and PRs before filing. Report bugs and feature
requests as the [shared guide](https://github.com/matthis-k/phenix/blob/dev/CONTRIBUTING.md#from-report-to-acceptance) describes. For a concrete change, open a
PR against `dev` following the [branch and pin lifecycle](https://github.com/matthis-k/phenix-flake-ci/blob/dev/docs/lifecycle.md).

## Qt checks

Follow the [component contracts](README.md) and [local checks](AGENTS.md#local-requirements).
For shared controls, verify affected host behavior as well as headless Qt tests.

For Qt QML changes, consult the [code quality guide](https://github.com/matthis-k/phenix/blob/dev/docs/code-quality.md).
The `code-quality` artifact highlights review candidates without changing required checks.
