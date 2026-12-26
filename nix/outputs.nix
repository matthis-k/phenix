# Collect the outputs of every program folder under one flake.
# Packages and apps keep their names. Checks and development shells carry their
# folder's name, because several folders have a `format` or a `default`.
{ inputs, lib, ... }:
let
  programs = import ./programs.nix { inherit inputs; };
  inherit (programs)
    agent
    canvas
    desktop
    editor
    ;

  # desktop also lists the Qt library's packages and apps it runs on.
  reexported = kind: lib.attrNames programs.qt.${kind}.x86_64-linux;

  outputs =
    kind: system:
    lib.mapAttrs (_: program: removeAttrs (program.${kind}.${system} or { }) [ "default" ]) (
      programs
      // {
        desktop = desktop // {
          ${kind} = lib.mapAttrs (_: attrs: removeAttrs attrs (reexported kind)) desktop.${kind};
        };
      }
    );

  # Two folders that use one name fail here instead of shadowing each other.
  flat =
    kind: system:
    lib.foldlAttrs (
      all: folder: attrs:
      let
        clash = lib.attrNames (lib.intersectAttrs all attrs);
      in
      if clash == [ ] then
        all // attrs
      else
        throw "${folder} repeats ${kind} of another folder: ${lib.concatStringsSep ", " clash}"
    ) { } (outputs kind system);

  prefixed =
    kind: system:
    lib.concatMapAttrs (
      folder: program:
      lib.mapAttrs' (
        name: lib.nameValuePair (if name == "default" then folder else "${folder}-${name}")
      ) (program.${kind}.${system} or { })
    ) programs;

  app = program: {
    type = "app";
    inherit program;
  };
in
{

  flake = {
    inherit (desktop) homeModules lib nixosModules;
    overlays = {
      desktop = desktop.overlays.default;
      editor = editor.overlays.default;
    };
    # What each folder's content is called inside the packages built from it.
    revisions = lib.mapAttrs (_: program: program.rev) programs;
  };

  perSystem =
    { pkgs, system, ... }:
    {
      packages = flat "packages" system // {
        phenix = import ./phenix.nix { inherit pkgs; };
      };
      # Functions that build a program from a list of plugins.
      legacyPackages = flat "legacyPackages" system;
      checks =
        prefixed "checks" system
        // lib.optionalAttrs (system == "x86_64-linux") {
          editor-installed = import ./editor-installed.nix {
            inherit pkgs;
            editor = editor.packages.${system}.nvim-nix;
            client = programs.editor-chat;
            agent = inputs.phenix-ai-legacy.packages.${system};
          };
        };
      devShells = prefixed "devShells" system;
      apps =
        flat "apps" system
        // lib.optionalAttrs (system == "x86_64-linux") {
          phenix-agent = app "${agent.packages.${system}.phenix-agent}/bin/phenix-agent";
          phenix-canvas = canvas.apps.${system}.phenix-canvas;
          phenix-nvim = app "${editor.packages.${system}.nvim-nix}/bin/nvim-nix";
        };
    };
}
