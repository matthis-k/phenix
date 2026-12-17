{ inputs, ... }:
let
  ciLib = inputs.phenix-flake-ci.lib;
  stage = {
    enable = true;
    stage = "iso";
    name = "Live ISO acceptance";
    timeoutMinutes = 240;
  };
  step = name: runtimeInputs: exec: {
    inherit runtimeInputs exec;
    ci = stage // { stepName = name; };
  };
  maintenance = ciLib.mkMaintenance {
    name = "iso-ci";
    ci.github = {
      enable = true;
      outputName = "iso-ci";
      workflowName = "Live ISO CI candidate";
      gateName = "ISO acceptance";
      clean = false;
      nixCache = {
        enable = true;
        jobs = [ "iso" ];
        primaryKey = "phenix-iso-v1-\${{ runner.os }}-\${{ hashFiles('flake.lock', 'flake.nix', 'live-installer.nix', 'installer/**') }}";
        restorePrefixesFirstMatch = [ "phenix-iso-v1-\${{ runner.os }}-" ];
        gcMaxStoreSizeLinux = "8G";
        saveOnDefaultBranch = true;
      };
    };
    commands = {
      "01-syntax" = step "Check installer Python syntax" (pkgs: [ pkgs.python3 ]) ''
        python3 -m py_compile installer/test-live-vm.py installer/patch-calamares.py
      '';
      "02-prepare" = step "Prepare runner and KVM" (pkgs: [ pkgs.coreutils ]) ''
        if [[ "''${GITHUB_ACTIONS:-}" == true ]]; then
          sudo rm -rf /usr/share/dotnet /usr/local/lib/android /opt/ghc
          sudo apt-get update
          sudo apt-get install -y --no-install-recommends qemu-system-x86 ovmf gdisk
          if test -e /dev/kvm; then sudo chmod a+rw /dev/kvm; fi
          df -h /
        fi
      '';
      "03-hashes" = step "Verify locked source hashes" [ ] ''
        nix flake archive --refresh --accept-flake-config --no-update-lock-file
      '';
      "04-build" = step "Build exact live ISO" [ ] ''
        nix build --accept-flake-config --no-update-lock-file .#live-iso -L
      '';
      "05-smoke" = step "Boot and exercise live installer" (pkgs: [ pkgs.python3 ]) ''
        python3 installer/test-live-vm.py result/iso/phenix-live-x86_64.iso vm-results
      '';
      "06-install" = step "Install encrypted system and cold boot" (pkgs: [ pkgs.python3 ]) ''
        python3 installer/test-live-vm.py result/iso/phenix-live-x86_64.iso vm-install-results --install
      '';
    };
  };
in
{
  flake.lib.isoCiWorkflow = maintenance.ci.github.workflow;
  perSystem = { pkgs, system, ... }:
    let
      outputs = ciLib.mkMaintenanceOutputs {
        inherit maintenance;
        systems = [ system ];
        pkgsFor = _: pkgs;
        outputName = "iso-ci";
      };
    in
    {
      apps = outputs.apps.${system};
      packages = outputs.packages.${system};
    };
}
