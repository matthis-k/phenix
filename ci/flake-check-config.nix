# Read by the CI build layer: which system's checks to build, and the cache key.
{
  schemaVersion = 1;
  system = "x86_64-linux";
  shardCount = 8;
  strategy = "generic";
  strategyOptions = { };
  checkHints = { };
  prebuildTargets = [ ];
  cache = {
    keyPrefix = "phenix-checks";
    keyFiles = [
      "flake.lock"
      "agent/Cargo.lock"
      "canvas/Cargo.lock"
    ];
  };
}
