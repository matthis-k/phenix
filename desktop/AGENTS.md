# Agent guidance

`desktop/` owns desktop integration and the graphical shell in `configs/phenix-shell`. Trace shared controls across canvas and shell. Machine policy lives in the phenix-hosts repository. The [root guidance](../AGENTS.md) applies here too.

## Code review

For Qt QML changes, apply the [Phenix quality guide](../docs/code-quality.md).
Use Phenix.Ui for shared controls. A different Shell action should only require a host change. Check binding lifetime and layout ownership on the affected surface.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
