# Current providers

The root selects revisions and re-exports products. The repository names
below are the identities used in the workspace under `repos/`.

| Repository | Current responsibility |
| --- | --- |
| phenix-flake-ci | Shared CI declarations, checks and workflow generation |
| phenix-pins | Common Nix inputs and constructors |
| phenix-packages | Development tools and Home Manager packages |
| phenix-shell | Shared Nix development shells |
| phenix-stitch | Discovery, verification, ordering and command execution |
| phenix-tools | Workspace lifecycle and tool packaging |
| phenix-ai | Agent implementation. The integrated revision supplies the ACP contract |
| phenix-ai.nvim | Neovim client. Its flake input alias is `phenix-ai-nvim` |
| phenix-nvim | Neovim distribution |
| phenix-plugins | Shared Rust plugin lifecycle, contribution registry and revision leases |
| phenix-qt-lib | Shared Phenix Qt Quick Controls style, QML style modules and UI components |
| phenix-de | Desktop modules and the graphical Shell under `configs/phenix-shell`; consumes `phenix-qt-lib` |
| phenix-hosts | Concrete workstation configurations |
| phenix-canvas | Canvas editor and its desktop and Android outputs |

See [the integration tracker](https://github.com/matthis-k/phenix/issues/54)
for planned transfers of responsibility. Check the source before moving a
shared implementation. Keep the existing consumers working throughout a move.
