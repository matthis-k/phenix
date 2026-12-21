{ inputs, ... }:
{
  perSystem =
    { pkgs, system, ... }:
    let
      workspace = pkgs.writeShellApplication {
        name = "phenix-workspace";
        runtimeInputs = [
          pkgs.coreutils
          pkgs.findutils
          pkgs.git
          pkgs.jq
          pkgs.nix
          pkgs.python3
        ];
        text = builtins.readFile ./tools/phenix-workspace.sh;
      };
      phenixDev = pkgs.writeShellApplication {
        name = "phenix-dev";
        runtimeInputs = [
          pkgs.coreutils
          workspace
        ];
        text = builtins.readFile ./tools/phenix-dev.sh;
      };
      app =
        name: command:
        let
          wrapper = pkgs.writeShellApplication {
            inherit name;
            runtimeInputs = [ workspace ];
            text = ''exec phenix-workspace ${command} "$@"'';
          };
        in
        {
          type = "app";
          program = "${wrapper}/bin/${name}";
        };
      inventoryCheck =
        pkgs.runCommand "phenix-workspace-inventory"
          {
            nativeBuildInputs = [
              workspace
              pkgs.jq
              pkgs.diffutils
              pkgs.python3
            ];
          }
          ''
            export HOME="$TMPDIR"
            phenix-workspace --help > workspace-help
            grep -q 'nix NIX-COMMAND' workspace-help
            phenix-workspace --root ${inputs.self} init --dry-run > "$out"
            bash ${./tests/check-inventory.sh} ${inputs.self} "$out"
          '';
    in
    {
      packages = {
        phenix-workspace = workspace;
        phenix-dev = phenixDev;
        default = workspace;
      };

      checks = {
        phenix-workspace-package = workspace;
        phenix-workspace-inventory = inventoryCheck;
      };

      apps = {
        phenix-workspace = {
          type = "app";
          program = "${workspace}/bin/phenix-workspace";
        };
        default = {
          type = "app";
          program = "${workspace}/bin/phenix-workspace";
        };
        init-workspace = app "init-workspace" "init";
        sync-workspace = app "sync-workspace" "sync";
        clean-workspace = app "clean-workspace" "clean";
        nixdev = app "nixdev" "nix";
        dev = {
          type = "app";
          program = "${phenixDev}/bin/phenix-dev";
        };
        check-local = app "check-local" "check";
        workspace-overrides = app "workspace-overrides" "overrides";
      };
    };
}
