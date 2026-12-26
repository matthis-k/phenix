# Agent guidance

`desktop/` owns desktop integration and the graphical shell in `configs/phenix-shell`. Trace shared controls across canvas and shell. Machine policy lives in the phenix-hosts repository. The [root guidance](../AGENTS.md) applies here too.

The bar, dashboard, launcher and other surfaces are plugins: read [Shell plugins](docs/plugins.md) before you add one or make one use another.

The `phenix-shell` MCP server (`.mcp.json`) clicks, types and looks like a person would, in an isolated shell. Use it to reproduce a report, to check your change and to see the result. See [its guide](docs/mcp.md).

## Code review

For Qt QML changes, apply the [Phenix quality guide](../docs/code-quality.md).
Use Phenix.Ui for shared controls. A different Shell action should only require a host change. Check binding lifetime and layout ownership on the affected surface.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
