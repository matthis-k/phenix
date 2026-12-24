# A development tool that lets an agent use the editor. No editor contains it.
{ inputs, ... }:
{
  perSystem =
    {
      lib,
      pkgs,
      self',
      system,
      ...
    }:
    let
      server = pkgs.rustPlatform.buildRustPackage {
        pname = "nvim-mcp";
        version = "0.1.0";
        src = lib.fileset.toSource {
          root = ../tools/nvim-mcp;
          fileset = lib.fileset.unions [
            ../tools/nvim-mcp/Cargo.toml
            ../tools/nvim-mcp/Cargo.lock
            ../tools/nvim-mcp/src
          ];
        };
        cargoLock.lockFile = ../tools/nvim-mcp/Cargo.lock;
        meta.mainProgram = "nvim-mcp";
      };
      fonts = [
        "${pkgs.dejavu_fonts}/share/fonts/truetype/DejaVuSansMono.ttf"
        "${pkgs.nerd-fonts.symbols-only}/share/fonts/truetype/NerdFonts/Symbols/SymbolsNerdFontMono-Regular.ttf"
      ];
      editor = lib.getExe' self'.packages.nvim-nix-fbp-advanced "nvim-nix-fbp-advanced";
    in
    {
      packages.nvim-mcp = pkgs.writeShellApplication {
        name = "nvim-mcp";
        text = ''
          exec ${lib.getExe server} --editor ${editor} \
            ${lib.concatMapStringsSep " " (font: "--font ${font}") fonts} "$@"
        '';
      };
      checks = lib.optionalAttrs (system == "x86_64-linux") {
        # The whole server with a bare Neovim, then what it reads from Phenix.
        mcp = pkgs.runCommand "phenix-nvim-mcp" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          export HOME="$TMPDIR"
          python3 ${../tools/nvim-mcp/tests/session.py} ${lib.getExe server} \
            ${lib.getExe inputs.neovim-nightly.packages.${system}.default} ${lib.escapeShellArgs fonts}
          python3 ${../tools/nvim-mcp/tests/session.py} --phenix ${lib.getExe self'.packages.nvim-mcp}
          touch "$out"
        '';
        # What a person can do with the editor. The result holds the pictures.
        scenarios = pkgs.runCommand "phenix-nvim-scenarios" { } ''
          ${lib.getExe self'.packages.nvim-mcp} play --artifacts "$out" ${../scenarios}
        '';
      };
    };
}
