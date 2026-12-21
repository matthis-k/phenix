{ lib }:
let
  buildHyprcursorTheme = ./build-hyprcursor-theme.py;
in
{
  mkCatppuccinBreezeCursor =
    {
      pkgs,
      source,
      accent,
      version ? "dev",
    }:
    pkgs.runCommand "catppuccin-breeze-${accent}-${version}"
      {
        meta = {
          description = "Breeze cursors recolored to match Catppuccin ${accent} content and outline colors";
          homepage = "https://github.com/matthis-k/breeze-catppuccin";
          license = lib.licenses.gpl2Only;
        };
      }
      ''
        theme="$out/share/icons/Breeze-Catppuccin-${accent}"
        mkdir -p "$theme"
        cp -a "${source}/share/icons/Breeze-Catppuccin-${accent}/." "$theme/"
        chmod -R u+w "$theme"
        ${pkgs.python3}/bin/python3 ${buildHyprcursorTheme} "$theme"
      '';
}
