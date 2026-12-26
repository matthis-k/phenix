# The plugins of the desktop shell, and the file that loads a list of them.
#
# A plugin is `{ id; requires ? [ ]; parts.shell = ./folder; }`. The folder has a
# Plugin.qml whose root is the kernel's ShellPlugin. In one window layer, a later
# plugin is above an earlier one.
{ lib, pluginList }:
let
  source = ../configs/phenix-shell/plugins;
  plugin = id: {
    inherit id;
    parts.shell = source + "/${id}";
  };

  # A plugin's folder is also its QML import name.
  typeName =
    id:
    if builtins.match "[a-z][a-zA-Z0-9]*" id == null then
      throw "shell plugins: the id \"${id}\" must be letters and digits, starting in lower case"
    else
      lib.toUpper (lib.substring 0 1 id) + lib.substring 1 (-1) id;
in
{
  # Every plugin of this repository. Checked in as Plugins.qml, which a shell
  # started from a checkout loads.
  all = [
    (plugin "wallpaper")
    (plugin "bar")
    (plugin "dashboard")
    # Hangs its previews below the bar.
    (plugin "windowPreview" // { requires = [ "bar" ]; })
    (plugin "radial")
    (plugin "launcher")
    (plugin "network")
    (plugin "vpn")
    (plugin "bluetooth")
    (plugin "audio")
    (plugin "notifications")
    (plugin "power")
    (plugin "stats")
  ];

  check = pluginList "shell";

  # Imports are static, because Quickshell finds modules by reading them.
  loader = plugins: ''
    // Written by modules/shell-plugins.nix from the plugin list. To update the
    // checked-in copy: cp "$(nix build --no-link --print-out-paths .#phenix-shell-config)/Plugins.qml" desktop/configs/phenix-shell/
    import QtQml
    import qs.kernel
    ${lib.concatMapStrings (plugin: ''
      import "plugins/${plugin.id}" as ${typeName plugin.id}
    '') plugins}
    QtObject {
        readonly property list<ShellPlugin> list: [${
          lib.concatMapStringsSep "," (plugin: ''

            ${"        "}${typeName plugin.id}.Plugin { pluginId: "${plugin.id}" }'') plugins
        }
        ]
    }
  '';
}
