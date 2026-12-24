{ inputs, ... }:
{
  perSystem =
    { pkgs, ... }:
    let
      source = pkgs.lib.cleanSource ../.;
      cargoDeps = pkgs.rustPlatform.importCargoLock { lockFile = ../Cargo.lock; };
      plugin = pkgs.rustPlatform.buildRustPackage {
        pname = "phenix-plugin";
        version = "0.1.0";
        src = source;
        inherit cargoDeps;
        cargoBuildFlags = [ "--lib" ];
        doCheck = false;
        installPhase = ''
          runHook preInstall
          mkdir -p "$out/lib"
          if [ -f target/release/libphenix_plugin.rlib ]; then
            cp target/release/libphenix_plugin.rlib "$out/lib/"
          else
            cp target/*/release/libphenix_plugin.rlib "$out/lib/"
          fi
          runHook postInstall
        '';
      };
    in
    {
      packages = {
        inherit plugin;
        phenix-plugin = plugin;
        default = plugin;
      };

      checks = {
        phenix-plugin = plugin;
        # Unit, integration and documentation tests.
        phenix-plugin-tests = plugin.overrideAttrs {
          pname = "phenix-plugin-tests";
          doCheck = true;
        };
      };
    };
}
