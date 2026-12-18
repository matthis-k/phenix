{
  schemaVersion = 1;
  system = "x86_64-linux";
  shardCount = 7;
  strategy = "generic";
  strategyOptions = { };
  checkHints = { };
  prebuildTargets = [ ];
  cache = {
    keyPrefix = "phenix-canvas-checks";
    keyFiles = [
      "flake.lock"
      "Cargo.lock"
    ];
  };
  ci = {
    trusted = {
      repository = "matthis-k/phenix-canvas";
      branches = [ "main" ];
      backend = "nix-remote";
      remote = {
        transport = "tailscale";
        workers = 4;
        slotsPerWorker = 2;
        credentials = "oidc";
      };
      workflowDispatch = true;
    };
    pullRequest.backend = "nix-dag";
  };
}
