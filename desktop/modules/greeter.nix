{
  perSystem =
    { config, pkgs, ... }:
    let
      quickshell = config.packages.quickshell;
      python = pkgs.python3.withPackages (ps: [ ps.pygobject3 ]);
      typelibPath = "${pkgs.glib}/lib/girepository-1.0";
      accounts = pkgs.writeShellApplication {
        name = "phenix-greeter-accounts";
        runtimeEnv.GI_TYPELIB_PATH = typelibPath;
        text = ''
          exec ${python}/bin/python3 ${../configs/phenix-greeter/accounts.py}
        '';
      };
      sessions = pkgs.writeShellApplication {
        name = "phenix-greeter-sessions";
        runtimeEnv.GI_TYPELIB_PATH = typelibPath;
        text = ''
          exec ${python}/bin/python3 ${../configs/phenix-greeter/sessions.py} "$@"
        '';
      };
      authConfig =
        application: shellFile:
        pkgs.runCommand "phenix-${application}-config" { } ''
          mkdir -p "$out/${application}" "$out/phenix-shell/services"
          cp ${shellFile} "$out/${application}/shell.qml"
          cp ${../configs/phenix-shell/services/PhenixTheme.qml} "$out/phenix-shell/services/PhenixTheme.qml"
        '';
      greeterConfig = authConfig "phenix-greeter" ../configs/phenix-greeter/shell.qml;
      lockConfig = authConfig "lock" ../configs/lock/shell.qml;
      greeter = pkgs.writeShellApplication {
        name = "phenix-greeter";
        text = ''
          if [[ $# -lt 1 || $# -gt 3 || "$1" != /* || ! -x "$1" ]]; then
            printf '%s\n' 'usage: phenix-greeter /absolute/default-session [/absolute/session-directory [default-session-id]]' >&2
            exit 2
          fi
          export PHENIX_GREETER_SESSION="$1"
          export PHENIX_GREETER_SESSION_DIR="''${2:-}"
          export PHENIX_GREETER_DEFAULT_ID="''${3:-}"
          export PHENIX_GREETER_ACCOUNTS_HELPER="${pkgs.lib.getExe accounts}"
          export PHENIX_GREETER_SESSION_HELPER="${pkgs.lib.getExe sessions}"
          exec ${pkgs.lib.getExe quickshell} -p "${greeterConfig}/phenix-greeter"
        '';
      };
    in
    {
      packages = {
        phenix-greeter = greeter;
        phenix-greeter-vm = import ../configs/phenix-greeter/tests/vm.nix { inherit pkgs greeter; };
        phenix-lock-config = lockConfig;
        phenix-lock-vm = import ../configs/lock/tests/vm.nix { inherit pkgs quickshell lockConfig; };
      };
    };
}
