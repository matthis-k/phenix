# Shell plugins

The shell is a small kernel and a list of plugins. The kernel is `kernel/` in
`configs/phenix-shell`: it loads the listed plugins, gives each screen their
surfaces and knows which screen has the focus. It names no plugin.

## Choose the plugins

`mkPhenixShell` and `shellPlugins` are under the flake's
`legacyPackages.${system}`. Only the listed plugins are in the build, and an
empty list is a shell that shows nothing:

```nix
mkPhenixShell {
  plugins = [
    shellPlugins.wallpaper
    shellPlugins.bar
    {
      id = "clock";
      requires = [ "bar" ];
      parts.shell = ./clock;
    }
  ];
}
```

The build fails if a plugin's requirement is not listed, or if a plugin is
listed twice. The `phenix-shell` package has every plugin of
`modules/shell-plugins.nix`. To leave one out on a machine:

```nix
phenix.de.shell.package = phenix-shell.override (shell: {
  plugins = lib.filter (plugin: plugin.id != "radial") shell.plugins;
});
```

`phenix-shell ipc call shell plugins` lists what a running shell loaded.

## Write a plugin

A plugin is a folder with a `Plugin.qml`:

```qml
import Quickshell
import qs.kernel

ShellPlugin {
    surface: PanelWindow {
        required property ScreenHost host
        screen: host.screen
    }
}
```

- `surface` is created once for each screen. Objects beside it, such as an
  `IpcHandler`, exist once.
- Another plugin's surface on the same screen is `host.surfaces.<id>`. It is
  undefined if that plugin is not listed, so write `host.surfaces.dashboard ?? null`
  and work without it. Name the plugin in `requires` if you cannot.
- `Shell.focusedSurface(id)` is the surface on the focused screen.
- Do not import files from another plugin's folder. Shared code belongs in
  `services`, `components` or `utils`.
- In one window layer, a later plugin in the list is above an earlier one.

## Add to another plugin

A feature such as VPN shows up in the bar, the dashboard and the launcher. It
puts objects in slots, and whoever reads a slot shows what is there:

```qml
ShellPlugin {
    slots: ({ "network.links": [domain], "launcher.actions": [actions] })
    VpnDomain { id: domain; /* … */ }
    VpnActions { id: actions; vpn: domain }
}
```

| Slot | What goes in | Where it shows |
|---|---|---|
| `features` | a `Feature` (`services/domains/Feature.qml`) | an icon in the bar, a dashboard page and a tile on its overview |
| `network.links` | a `NetworkLink` (`services/domains/NetworkLink.qml`) | the network icon and its tooltip, a dashboard tile, a row and a page under Network |
| `launcher.actions` | an object with the members listed in `DesktopActionsBackend.qml` | launcher results |

A slot nobody reads does nothing, so a feature needs no `requires` for the
surfaces it adds to. Read a slot with `Shell.contributions(name)`. It has the
entries in the order of the plugin list. `plugins/bluetooth` and `plugins/vpn`
are complete examples.

## Add a plugin to this repository

Put it in `configs/phenix-shell/plugins/<id>` and add it to
`modules/shell-plugins.nix`. A shell that runs from a checkout reads the
checked-in `Plugins.qml`; its first lines say how to update it.

The `desktop-shell-plugins` check starts the shell without plugins, with one from
outside, and without each of ours.

## What is not split yet

VPN and Bluetooth are the feature plugins so far. Wi-Fi, audio, notifications,
power and the system monitor are still built into the bar, the dashboard and the
launcher. Without the dashboard,
the bar's status buttons do nothing, and the launcher still shows a few
"Settings" actions that do nothing.
