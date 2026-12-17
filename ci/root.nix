{ inputs, ... }:
let
  ciLib = inputs.phenix-flake-ci.lib;
  maintenance = ciLib.mkMaintenance {
    name = "root-ci";
    ci.github = {
      enable = true;
      outputName = "root-ci";
      workflowName = "Root CI candidate";
      gateName = "Root maintenance acceptance";
      locked = true;
      runDrafts = true;
      clean = false;
    };
    commands = ciLib.mkCi {
      ci.timeoutMinutes = 150;
      test.maintenance = {
        runtimeInputs = pkgs: [ pkgs.devenv ];
        exec = "devenv test";
        quiet = false;
      };
    };
  };
in
{
  flake.lib.rootCiWorkflow = maintenance.ci.github.workflow;
  perSystem =
    { pkgs, system, ... }:
    let
      outputs = ciLib.mkMaintenanceOutputs {
        inherit maintenance;
        systems = [ system ];
        pkgsFor = _: pkgs;
        outputName = "root-ci";
      };
    in
    {
      apps = outputs.apps.${system};
      packages = outputs.packages.${system};
    };
}
