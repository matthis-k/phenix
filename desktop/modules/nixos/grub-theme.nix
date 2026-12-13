{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.phenix.de.theme.grub;
  colors = config.phenix.de.theme.palette.colors;
  fontName = size: "Phenix Hack Regular ${toString size}";
  mkFont =
    size:
    pkgs.runCommand "phenix-hack-${toString size}.pf2" { } ''
      font="$(find ${pkgs.hack-font} -name Hack-Regular.ttf -print -quit)"
      test -n "$font"
      ${lib.getExe' pkgs.grub2 "grub-mkfont"} \
        --name "Phenix Hack" --size ${toString size} --output "$out" "$font"
      # Fail the build rather than silently fall back to another font.
      grep -aqF "${fontName size}" "$out"
    '';
  terminalFont = mkFont cfg.terminalFontSize;
  menuFont = mkFont cfg.menuFontSize;
  themeText = pkgs.writeText "phenix-grub-theme.txt" ''
    desktop-color: "${colors.base}"
    desktop-image: "background.png"
    title-text: ""
    terminal-font: "${fontName cfg.terminalFontSize}"
    terminal-left: "5%"
    terminal-top: "10%"
    terminal-width: "90%"
    terminal-height: "80%"

    + boot_menu {
      left = 12%
      top = 14%
      width = 76%
      height = 68%
      menu_pixmap_style = "background_*.png"
      item_height = ${toString (cfg.menuFontSize + 28)}
      item_padding = 12
      item_spacing = 4
      item_icon_space = 0
      item_font = "${fontName cfg.menuFontSize}"
      item_color = "${colors.text}"
      selected_item_font = "${fontName cfg.menuFontSize}"
      selected_item_color = "${colors.base}"
      selected_item_pixmap_style = "selection_*.png"
    }

    + progress_bar {
      left = 12%
      top = 85%
      width = 76%
      height = ${toString (cfg.menuFontSize + 12)}
      id = "__timeout__"
      show_text = true
      font = "${fontName cfg.menuFontSize}"
      text = "@TIMEOUT_NOTIFICATION_MIDDLE@"
      border_color = "${colors.base}"
      bg_color = "${colors.base}"
      fg_color = "${colors.blue}"
      text_color = "${colors.text}"
    }
  '';
  pixel =
    name: color:
    pkgs.runCommand "phenix-grub-${name}.png" { } ''
      ${lib.getExe' pkgs.imagemagick "convert"} -size 1x1 'xc:${color}' "png32:$out"
    '';
  background = pixel "background" colors.base;
  theme = pkgs.runCommand "phenix-grub-theme" { } ''
    mkdir -p "$out"
    cp ${themeText} "$out/theme.txt"
    cp ${background} "$out/background.png"
    cp ${pixel "menu" colors.mantle} "$out/background_c.png"
    cp ${pixel "selection" colors.blue} "$out/selection_c.png"
    cp ${menuFont} "$out/menu.pf2"
    cp ${terminalFont} "$out/terminal.pf2"
  '';
in
{
  options.phenix.de.theme.grub = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Use the Phenix palette-aware GRUB theme instead of the default Stylix GRUB target.";
    };
    menuFontSize = lib.mkOption {
      type = lib.types.ints.between 12 48;
      default = 24;
      description = "GRUB menu bitmap font size, independent of desktop font sizes.";
    };
    terminalFontSize = lib.mkOption {
      type = lib.types.ints.between 12 48;
      default = 22;
      description = "GRUB command-line bitmap font size.";
    };
  };

  config = lib.mkIf (cfg.enable && config.stylix.enable && config.boot.loader.grub.enable) {
    # Stylix remains responsible for the other desktop and boot targets.
    stylix.targets.grub.enable = false;
    # The GRUB installer serializes PF2 paths directly to XML. Pass strings,
    # not derivation attrsets, to avoid traversing compiler bootstrap internals.
    boot.loader.grub = {
      font = lib.mkDefault (toString terminalFont);
      theme = lib.mkDefault (toString theme);
      splashImage = toString background;
      backgroundColor = colors.base;
      extraConfig = ''
        set gfxterm_font="${fontName cfg.terminalFontSize}"
      '';
    };
  };
}
