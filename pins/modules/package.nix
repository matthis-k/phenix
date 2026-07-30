{ inputs, ... }:
let
  phenixLib = import ../lib { lib = inputs.nixpkgs.lib; };
in
{
  flake = {
    inherit (inputs) nixpkgs;
    inherit (inputs) nixpkgs-unstable;
    inherit (inputs) nixpkgs-stable;
    lib = phenixLib;
  };

  perSystem =
    { pkgs, ... }:
    let
      fixtureSource = pkgs.writeTextDir "config/value" "store\n";
      fixtureRun = ''
        printf '%s:%s:' "$PHENIX_MODE" "$PHENIX_DEV"
        cat "$PHENIX_SOURCE_ROOT/value"
      '';
      fixtureStore = phenixLib.mkStoreProgram pkgs {
        name = "phenix-lib-fixture-store";
        source = "${fixtureSource}/config";
        run = fixtureRun;
      };
      fixtureDev = phenixLib.mkDevProgram pkgs {
        name = "phenix-lib-fixture-dev";
        repository = "phenix-example";
        sourcePath = "config";
        run = fixtureRun;
      };
      fixture = phenixLib.mkDevWrapper pkgs {
        name = "phenix-lib-fixture";
        store = fixtureStore;
        dev = fixtureDev;
      };
      programCheck =
        pkgs.runCommand "phenix-program-lib-check"
          {
            nativeBuildInputs = [
              fixture
              fixtureDev
              fixtureStore
            ];
          }
          ''
            export HOME="$TMPDIR/home"
            mkdir -p "$HOME"

            test "$(phenix-lib-fixture)" = "store:0:store"
            test "$(PHENIX_DEV=1 phenix-lib-fixture-store)" = "store:0:store"

            mkdir -p "$HOME/phenix/repos/phenix-example/config"
            printf 'development\n' > "$HOME/phenix/repos/phenix-example/config/value"
            test "$(PHENIX_DEV=1 phenix-lib-fixture)" = "dev:1:development"
            test "$(PHENIX_DEV=0 phenix-lib-fixture-dev)" = "dev:1:development"

            custom_root="$TMPDIR/custom-root"
            mkdir -p "$custom_root/repos/phenix-example/config"
            printf 'custom\n' > "$custom_root/repos/phenix-example/config/value"
            test "$(PHENIX_ROOT="$custom_root" phenix-lib-fixture-dev)" = "dev:1:custom"

            if PHENIX_DEV=invalid phenix-lib-fixture > invalid.log 2>&1; then
              echo "invalid PHENIX_DEV unexpectedly succeeded" >&2
              exit 1
            fi
            grep -q "Invalid PHENIX_DEV value" invalid.log

            if PHENIX_ROOT="$TMPDIR/missing" phenix-lib-fixture-dev > missing.log 2>&1; then
              echo "missing workspace unexpectedly succeeded" >&2
              exit 1
            fi
            grep -q "workspace is not initialized" missing.log

            touch "$out"
          '';
    in
    {
      checks.phenix-program-lib = programCheck;

      devShells.default = pkgs.mkShell {
        name = "phenix-pins-dev";
        packages = with pkgs; [
          devenv
          git
          nix
        ];
        shellHook = ''
          echo "phenix-pins dev shell"
          echo "  maintenance: devenv test"
          echo "  fixes:       devenv tasks run maintenance:fix"
        '';
      };
    };
}
