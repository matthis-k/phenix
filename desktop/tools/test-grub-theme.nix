let
  flake = builtins.getFlake (toString ../.);
  system = builtins.currentSystem;
  evaluated = flake.inputs.nixpkgs.lib.nixosSystem {
    inherit system;
    modules = [
      flake.nixosModules.stylix
      {
        boot.loader.grub = {
          enable = true;
          efiSupport = true;
          device = "nodev";
        };
        system.stateVersion = "26.05";
      }
    ];
  };
  inherit (evaluated) config pkgs;
  grub = config.boot.loader.grub;
in
assert builtins.isString grub.font;
assert builtins.isString grub.theme;
assert builtins.isString grub.splashImage;
assert builtins.isString config.system.build.installBootLoader.drvPath;
pkgs.runCommand "phenix-grub-theme-test" { } ''
  test -s ${grub.font}
  test -s ${grub.splashImage}
  test -s ${grub.theme}/theme.txt
  grep -aqF 'Phenix Hack Regular 24' ${grub.theme}/menu.pf2
  grep -aqF 'Phenix Hack Regular 22' ${grub.font}
  grep -qF 'item_height = 52' ${grub.theme}/theme.txt
  touch "$out"
''
