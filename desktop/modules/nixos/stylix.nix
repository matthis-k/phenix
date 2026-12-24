{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  theme = import ../lib/theme.nix { inherit lib; };
  palette = config.phenix.de.theme.palette;
in
{
  imports = [
    inputs.stylix.nixosModules.stylix
    ./grub-theme.nix
  ];

  options.phenix.de.theme.palette = theme.paletteOption;

  config = {
    programs.dconf.enable = true;

    environment.sessionVariables = {
      XCURSOR_THEME = theme.cursor.name;
      XCURSOR_SIZE = toString theme.cursor.size;
      HYPRCURSOR_THEME = theme.cursor.name;
      HYPRCURSOR_SIZE = toString theme.cursor.size;
    };

    stylix = theme.mkStylixConfig { inherit pkgs palette; } // {
      homeManagerIntegration.autoImport = false;
    };
  };
}
