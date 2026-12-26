# The `phenix` command: update and restart the Phenix machine it runs on.
{ pkgs }:
pkgs.writeShellApplication {
  name = "phenix";
  runtimeInputs = [ pkgs.coreutils ];
  text = ''
    case "''${1:-}" in
      switch)
        shift
        flake="''${PHENIX_FLAKE:-$HOME/phenix/repos/phenix-hosts}"
        if [ ! -e "$flake/flake.nix" ]; then
          flake="github:matthis-k/phenix-hosts"
        fi
        host="''${PHENIX_HOST:-$(cat /etc/hostname)}"
        exec /run/wrappers/bin/sudo /run/current-system/sw/bin/nixos-rebuild \
          switch --flake "$flake#$host" "$@"
        ;;
      reload-shell)
        shift
        exec ${pkgs.systemd}/bin/systemctl --user restart phenix-shell.service "$@"
        ;;
      *)
        echo "usage: phenix {switch|reload-shell}" >&2
        exit 2
        ;;
    esac
  '';
  meta.description = "Update and restart the local Phenix machine";
}
