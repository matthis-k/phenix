{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  sessionUnlock = config.programs.phenix-keyring.sessionUnlock;
  # Use oo7's checked file API. The CLI cannot read both passwords from
  # separate private inputs without putting one on the command line.
  rekey = pkgs.oo7.overrideAttrs (old: {
    postPatch = (old.postPatch or "") + ''
      cat > cli/src/main.rs <<'RUST'
      use oo7::{file::UnlockedKeyring, Secret};
      use std::{env, fs, path::PathBuf};

      #[tokio::main(flavor = "current_thread")]
      async fn main() -> Result<(), Box<dyn std::error::Error>> {
          let mut args = env::args_os().skip(1);
          let path = PathBuf::from(args.next().unwrap());
          let key = fs::read(args.next().unwrap())?;
          let old = rpassword::prompt_password("Current keyring password: ")?;
          let old = (!old.is_empty()).then(|| Secret::from(old));
          let ring = UnlockedKeyring::load(&path, old).await?;
          ring.change_secret(Secret::from(key.as_slice())).await?;
          UnlockedKeyring::load(&path, Some(Secret::from(key.as_slice()))).await?;
          Ok(())
      }
      RUST
    '';
  });
  paths = ''
    umask 077
    dir="''${XDG_DATA_HOME:-$HOME/.local/share}/keyrings"
    ring="$dir/v1/login.keyring"
    key="$dir/phenix-session.key"
  '';
  generate = ''
    mkdir -p "$dir"
    tmp=$(mktemp "$dir/.session.XXXXXXXX")
    trap 'rm -f "$tmp"' EXIT
    head -c 32 /dev/urandom | base64 -w0 > "$tmp"
    ln "$tmp" "$key"
    rm "$tmp"
    trap - EXIT
  '';
  start = pkgs.writeShellScript "phenix-start-keyring" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    ${paths}
    if [[ ! -e "$key" && ! -e "$ring" && ! -e "$dir/login.keyring" && ! -e "$dir/default.keyring" ]]; then
      ${generate}
    fi
    if [[ -s "$key" ]]; then
      exec /run/wrappers/bin/oo7-daemon --login < "$key"
    fi
    exec /run/wrappers/bin/oo7-daemon
  '';
  setup = pkgs.writeShellApplication {
    name = "phenix-keyring-setup";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.systemd
    ];
    text = ''
      ${paths}
      if [[ -e "$key" || ! -f "$ring" ]]; then
        echo "Setup requires an existing oo7 login keyring without a session key." >&2
        exit 1
      fi
      stage=$(mktemp -d "$dir/.setup.XXXXXXXX")
      cleanup() {
        rm -rf "$stage"
        systemctl --user unmask --runtime oo7-daemon.service
        systemctl --user start oo7-daemon.service
      }
      systemctl --user mask --runtime --now oo7-daemon.service
      trap cleanup EXIT
      cp "$ring" "$stage/login.keyring"
      head -c 32 /dev/urandom | base64 -w0 > "$stage/key"
      ${rekey}/bin/oo7-cli "$stage/login.keyring" "$stage/key"
      ln "$ring" "$ring.before-session-unlock"
      ln "$stage/key" "$key"
      if ! mv -T "$stage/login.keyring" "$ring"; then
        rm "$key" "$ring.before-session-unlock"
        exit 1
      fi
    '';
  };
  inherit (inputs.self.packages.${pkgs.stdenv.hostPlatform.system})
    phenix-keyring-unlock
    phenix-secret-prompt
    ;
in
{
  options.programs.phenix-keyring.enable = lib.mkEnableOption ''
    a keyring for application sign-ins (the Secret Service), with a password
    dialog in the Phenix style. oo7 stores the secrets and takes over what GNOME
    Keyring stored. With sessionUnlock enabled, automatic and password logins
    both unlock the keyring
  '';

  options.programs.phenix-keyring.sessionUnlock = lib.mkEnableOption ''
    automatic unlocking with a per-user random key stored beside the keyring.
    Anyone who can read the home directory can recover the secrets. For an
    existing oo7 login keyring, run phenix-keyring-setup once as its owner
  '';

  config = lib.mkIf config.programs.phenix-keyring.enable {
    environment.systemPackages = lib.optional sessionUnlock setup;
    security.pam.services = lib.mkIf sessionUnlock {
      login.oo7.enable = lib.mkForce false;
      passwd.oo7.enable = lib.mkForce false;
    };
    services = {
      # Only one program can provide the Secret Service.
      gnome.gnome-keyring.enable = false;
      oo7.enable = true;
      dbus.packages = [ phenix-secret-prompt ];
    };
    nixpkgs.overlays = [
      (_: prev: { oo7-server = import ../lib/oo7-server.nix prev.oo7-server; })
    ];
    # The portal names GNOME as its only desktop, so select it here. This file
    # replaces the one Hyprland ships, so it repeats the default from there.
    xdg.portal.config.hyprland = {
      default = [
        "hyprland"
        "gtk"
      ];
      "org.freedesktop.impl.portal.Secret" = [ "oo7-portal" ];
    };

    systemd.user.services = {
      # oo7 offers its Qt dialog interface to KDE only, and falls back to GNOME's.
      oo7-daemon.environment.XDG_CURRENT_DESKTOP = "KDE";
      oo7-daemon.serviceConfig.ExecStart = lib.mkIf sessionUnlock [
        ""
        "${start}"
      ];
      phenix-secret-prompt = {
        description = "Password dialog for the keyring";
        partOf = [ "graphical-session.target" ];
        after = [ "graphical-session.target" ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "dbus";
          BusName = "org.kde.secretprompter";
          ExecStart = "${phenix-secret-prompt}/libexec/phenix-secret-prompt";
          LimitCORE = 0;
        };
      };
      phenix-keyring-unlock = {
        description = "Ask once for the keyring password after login";
        wantedBy = [ "graphical-session.target" ];
        partOf = [ "graphical-session.target" ];
        after = [
          "graphical-session.target"
          "oo7-daemon.service"
        ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "exec";
          ExecStart = lib.getExe phenix-keyring-unlock;
        };
      };
    };
  };
}
