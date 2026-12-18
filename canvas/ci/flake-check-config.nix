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
  # GitHub-hosted shared staged DAG until repository Tailscale worker
  # credentials and grants are provisioned.
  ci.trusted.backend = "nix-dag";
  ci.pullRequest.backend = "nix-dag";
}
