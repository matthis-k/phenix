_: {
  perSystem = { self', ... }: {
    apps.default = {
      type = "app";
      program = "${self'.packages.nvim-nix}/bin/nvim-nix";
    };
  };
}
