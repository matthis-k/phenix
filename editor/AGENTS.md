# Agent guidance

`editor/` owns the editor distribution and configuration. Trace protocol and client behavior to `editor-chat/`. The [root guidance](../AGENTS.md) applies here too.

The `phenix-nvim` MCP server (`.mcp.json`) presses keys, clicks and looks like a person would, in an isolated editor. Use it to reproduce a report, to check your change and to see the result. Keep a finding as a scenario in `scenarios/`, which CI plays. See [the guide](docs/mcp.md).
