{ pkgs, ... }:
{
  programs = {
    git = {
      enable = true;
      package = pkgs.gitFull;
      # Who commits is up to the machine.
      settings = {
        pull.rebase = false;
        merge.conflictstyle = "diff3";
        init.defaultBranch = "main";
        core.editor = "nvim";
      };
    };

    delta = {
      enable = true;
      enableGitIntegration = true;
    };
  };
}
