# The source of a Canvas with the given plugins, which every build starts from:
# desktop, tests and the Android script.
#
# A plugin's part is its folder, holding a `plugin.json`. A folder from outside
# is copied in and may use the crates Canvas locks.
{
  lib,
  pkgs,
  rust,
  # Checks a plugin list: nix/plugin-list.nix.
  pluginList,
  # The committed source and the crates of its Cargo.lock.
  src,
  cargoDeps,
}:
let
  toml = pkgs.formats.toml { };
  read = folder: lib.importJSON (folder + "/plugin.json");
  ownFolders = lib.filterAttrs (id: type: type == "directory") (builtins.readDir ../plugins);
  crate = ../crates/canvas-standard/Cargo.toml;
  workspace = lib.importTOML ../Cargo.toml;
  standard = lib.importTOML crate;
  ownCrates = lib.filter (package: package != null) (
    lib.mapAttrsToList (id: _: (read (../plugins + "/${id}")).rust.package or null) ownFolders
  );
in
rec {
  # The plugins of this repository, by ID.
  own = lib.mapAttrs (id: _: {
    inherit id;
    requires = (read (../plugins + "/${id}")).requires or [ ];
    parts.canvas = ../plugins + "/${id}";
  }) ownFolders;

  sourceFor =
    list:
    let
      plugins = pluginList "canvas" list;
      outside = lib.filter (plugin: plugin.parts.canvas != own.${plugin.id}.parts.canvas or null) plugins;
      crates = lib.concatMap (
        plugin:
        let
          package = (read plugin.parts.canvas).rust.package or null;
        in
        lib.optional (package != null) {
          inherit (plugin) id;
          inherit package;
        }
      ) plugins;
      members = map (item: "plugins/${item.id}") (
        lib.filter (item: lib.any (plugin: plugin.id == item.id) outside) crates
      );
      # Only the listed plugins are dependencies of the application.
      dependencies = lib.genAttrs (map (item: item.package) crates) (package: {
        path = "../../plugins/${(lib.findFirst (item: item.package == package) null crates).id}";
      });
    in
    pkgs.stdenv.mkDerivation {
      name = "phenix-canvas-source";
      inherit src cargoDeps;
      nativeBuildInputs = [
        rust
        pkgs.rustPlatform.cargoSetupHook
      ];
      postUnpack = ''
        cp ${
          pkgs.writeText "list.json" (builtins.toJSON (map (plugin: plugin.id) plugins))
        } "$sourceRoot/plugins/list.json"
        ${lib.concatMapStrings (plugin: ''
          rm -rf "$sourceRoot/plugins/${plugin.id}"
          cp -r ${plugin.parts.canvas} "$sourceRoot/plugins/${plugin.id}"
          chmod -R u+w "$sourceRoot/plugins/${plugin.id}"
        '') outside}
        cp ${
          toml.generate "Cargo.toml" (
            standard
            // {
              dependencies = removeAttrs standard.dependencies ownCrates // dependencies;
            }
          )
        } "$sourceRoot/crates/canvas-standard/Cargo.toml"
        cp ${
          toml.generate "Cargo.toml" (
            workspace
            // {
              workspace = workspace.workspace // {
                members = lib.unique (workspace.workspace.members ++ members);
              };
            }
          )
        } "$sourceRoot/Cargo.toml"
      '';
      dontConfigure = true;
      # Fit the lock file to the selection. Every crate stays at its locked version.
      buildPhase = ''
        cargo metadata --offline --format-version 1 > /dev/null
      '';
      installPhase = ''
        rm -rf .cargo
        cp -r . "$out"
      '';
      dontFixup = true;
    };
}
