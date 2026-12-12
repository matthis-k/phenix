{
  perSystem =
    { config, pkgs, ... }:
    let
      quickshell = config.packages.quickshell;
      greeter = pkgs.writeShellApplication {
        name = "phenix-greeter";
        text = ''
          if [[ $# -ne 1 || "$1" != /* || ! -x "$1" ]]; then
            printf '%s\n' 'usage: phenix-greeter /absolute/path/to/session' >&2
            exit 2
          fi
          export PHENIX_GREETER_SESSION="$1"
          exec ${pkgs.lib.getExe quickshell} -p ${../configs/phenix-greeter}
        '';
      };
    in
    {
      packages = {
        phenix-greeter = greeter;
        phenix-greeter-vm = import ../configs/phenix-greeter/tests/vm.nix { inherit pkgs greeter; };
        phenix-lock-vm = import ../configs/lock/tests/vm.nix { inherit pkgs quickshell; };
      };
    };
}
