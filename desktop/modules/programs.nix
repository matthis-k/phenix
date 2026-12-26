# Programs configured by the Home Manager modules, for use without them. They
# take their settings from an evaluation of those modules, so there is one source.
{ inputs, ... }:
{
  perSystem =
    { lib, pkgs, ... }:
    let
      home =
        (inputs.home-manager.lib.homeManagerConfiguration {
          inherit pkgs;
          modules = [
            inputs.self.homeModules.default
            {
              home = {
                username = "phenix";
                homeDirectory = "/home/phenix";
                stateVersion = "26.05";
                enableNixpkgsReleaseCheck = false;
                # Fish would set these, with paths in this home directory.
                sessionVariables = lib.mkForce { };
              };
            }
          ];
        }).config;

      # A package whose main program starts with these makeWrapper arguments.
      wrap =
        package: arguments:
        pkgs.symlinkJoin {
          inherit (package) name;
          paths = [ package ];
          nativeBuildInputs = [ pkgs.makeWrapper ];
          postBuild = ''
            wrapProgram "$out/bin/${package.meta.mainProgram}" ${lib.escapeShellArgs arguments}
          '';
          passthru = lib.optionalAttrs (package ? shellPath) { inherit (package) shellPath; };
          meta = { inherit (package.meta) description mainProgram; };
        };

      starshipConfig = [
        "--set-default"
        "STARSHIP_CONFIG"
        "${home.home.file.${home.programs.starship.configPath}.source}"
      ];
      gitConfig = pkgs.writeText "gitconfig" ''
        [include]
          path = /etc/gitconfig
          path = ${home.xdg.configFile."git/config".source}
      '';
      # The programs behind the aliases and key bindings.
      shellPrograms = pkgs.buildEnv {
        name = "phenix-shell-programs";
        paths = with home.programs; [
          bat.package
          direnv.package
          eza.package
          fd.package
          fzf.package
          ripgrep.package
          starship.package
          yazi.package
          zoxide.package
          pkgs.dust
        ];
        pathsToLink = [ "/bin" ];
      };

      localsend = pkgs.writeShellApplication {
        name = "localsend";
        runtimeInputs = [
          pkgs.coreutils
          pkgs.jq
        ];
        text = builtins.readFile ../tools/localsend.sh;
        runtimeEnv.LOCALSEND = lib.getExe pkgs.localsend;
      };
    in
    {
      packages = {
        # Fish reads its own configuration first. On a machine with these
        # modules that is the same one, which loads only once.
        fish = wrap home.programs.fish.package (
          starshipConfig
          ++ [
            "--suffix"
            "PATH"
            ":"
            "${shellPrograms}/bin"
            "--add-flags"
            "--init-command 'source ${home.xdg.configFile."fish/config.fish".source}'"
          ]
        );
        starship = wrap home.programs.starship.package starshipConfig;
        # As system settings, so that a user's identity and choices win.
        git = wrap home.programs.git.package [
          "--set-default"
          "GIT_CONFIG_SYSTEM"
          "${gitConfig}"
        ];
        zen = pkgs.symlinkJoin {
          name = "zen";
          paths = [ home.programs.zen-browser.package ];
          postBuild = ''
            ln -s zen-beta "$out/bin/zen"
          '';
          meta.mainProgram = "zen";
        };
        localsend = pkgs.symlinkJoin {
          name = "localsend";
          paths = [
            localsend
            pkgs.localsend
          ];
          # The desktop entry starts `localsend_app`.
          postBuild = ''
            ln -sf localsend "$out/bin/localsend_app"
          '';
          meta.mainProgram = "localsend";
        };
      };
    };
}
