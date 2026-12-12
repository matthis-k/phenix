# Verify a Phenix Hyprland login

The smoke command is read-only unless you explicitly add `--lock`. Run it in
a terminal **inside** a Phenix Hyprland/UWSM session:

```sh
nix run .#phenix-desktop-session-smoke
```

It queries logind, checks the systemd user environment and autostart targets,
and checks the actual ScreenCast and FileChooser D-Bus interfaces and backend
owners. It does not activate the providers directly to mask a front-end issue.
The D-Bus checks are not a successful chooser response or PipeWire stream:
verify those with an actual sandboxed Wayland app. Open and save a file via a
portal chooser, then share a monitor and a window to a test call. Log out
normally, log back in, then repeat; an already-running portal must not retain
the prior display environment. Avoid using your primary session for the first
run if it holds unsaved work.

## Prove that a particular XDG autostart entry runs

The default smoke checks the systemd target, not a particular entry. Add the
following temporary module **in a test generation** to declare a generic
probe. The helper records the current logind session ID, so a stale marker
cannot pass after a different login.

```nix
{ pkgs, ... }:
let
  probe = pkgs.writeShellScript "phenix-autostart-probe" ''
    ${pkgs.systemd}/bin/loginctl show-session auto --property=Id --value \
      > "$XDG_RUNTIME_DIR/phenix-autostart-probe"
  '';
in
{
  environment.etc."xdg/autostart/phenix-session-smoke.desktop".text = ''
    [Desktop Entry]
    Type=Application
    Name=Phenix session smoke
    OnlyShowIn=Hyprland;
    Exec=${probe}
  '';
}
```

After a clean login:

```sh
nix run .#phenix-desktop-session-smoke -- --expect-autostart "$XDG_RUNTIME_DIR/phenix-autostart-probe"
```

For an override test, declare a user config of the same name under
`$XDG_CONFIG_HOME/autostart` with `Hidden=true`, log in again, and confirm the
system entry did not run (the file is absent or still belongs to the old
session). Remove the temporary probe and override afterwards.

## Opt into a real locker

On a host with a **tested** unlock method, enable this in the NixOS
configuration:

```nix
phenix.de.hyprland.screenLock.enable = true;
# Optional: phenix.de.hyprland.screenLock.configFile = ./hyprlock.conf;
```

This starts Hyprlock via Hypridle when logind requests a lock. The bridge
only updates logind's `LockedHint` when Hyprland reports the compositor
actually locked or unlocked, and requests locking before sleep. It does not
change any account credentials or authentication policy. The stock NixOS
Hyprlock module provides its dedicated PAM service. A locked-password account
with no other working authenticator must leave this disabled.

To try the Phenix screen instead, also set:

```nix
phenix.de.hyprland.screenLock.backend = "phenix";
```

This runs the pinned Quickshell in a separate user service. It uses
Wayland's compositor-enforced session lock, not a window over the desktop.
It prompts for PAM authentication only after the compositor confirms the
lock. Only successful authentication can unlock it. The locker stays running
after a successful unlock so that the compositor can process the request,
and only accepts lock requests over its local IPC. A crashed locker leaves
the compositor locked. The backend uses its own NixOS PAM service,
`phenix-lock`, with blank passwords disabled. Try it in a VM first.

In a test session, verify manual locking, unlocking, and suspend/resume. Use
`nix run .#phenix-desktop-session-smoke -- --lock` to test the same shell lock
path and observe the transition back to unlocked after authenticating
normally. Do not use this flag until you have a safe recovery path.

Upstream references: [Hypridle's logind hooks](https://wiki.hypr.land/0.57.0/hypr-ecosystem/user/hypridle/),
[UWSM startup and XDG Autostart](https://wiki.hypr.land/0.57.0/useful-utilities/uwsm/),
and [XDG autostart overrides](https://specifications.freedesktop.org/autostart/latest/).
