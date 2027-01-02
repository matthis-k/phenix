{
  self,
  nixpkgs,
  nix-index-database,
  skills-mattpocock,
  pluginList,
  ...
}:
let
  system = "x86_64-linux";
  pkgs = import nixpkgs { inherit system; };
  inherit (pkgs) lib;
  workspace = builtins.fromTOML (builtins.readFile ./Cargo.toml);
  members = workspace.workspace.members;
  workspaceManifests = lib.genAttrs members (
    path: builtins.fromTOML (builtins.readFile (./. + "/${path}/Cargo.toml"))
  );
  memberFor =
    name:
    lib.findFirst (
      path: workspaceManifests.${path}.package.name == name
    ) (throw "Missing Cargo package ${name}") members;
  # Include dev/build dependencies too: semantic tests and examples need both.
  closure =
    manifests: roots:
    map (item: item.key) (
      builtins.genericClosure {
        startSet = map (key: { inherit key; }) roots;
        operator =
          { key }:
          map (key: { inherit key; }) (
            lib.concatMap
              (
                kind:
                lib.concatMap (
                  dep:
                  lib.optional (builtins.isAttrs dep && dep ? path) (
                    lib.removePrefix (toString ./. + "/") (toString (./. + "/${key}/${dep.path}"))
                  )
                ) (builtins.attrValues (manifests.${key}.${kind} or { }))
              )
              [
                "dependencies"
                "dev-dependencies"
                "build-dependencies"
              ]
          );
      }
    );
  sourceFor =
    paths:
    lib.cleanSourceWith {
      src = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions ([ ./Cargo.lock ] ++ map (path: ./. + "/${path}") paths);
      };
      filter =
        path: type:
        !(lib.elem (baseNameOf path) [
          "target"
          ".git"
        ]);
    };
  workspaceDeps = pkgs.rustPlatform.importCargoLock {
    lockFile = ./Cargo.lock;
    allowBuiltinFetchGit = true;
  };
  standardCatalog = lib.importJSON ./packages/phenix-agent-cli/plugins.json // {
    # Not in the file, because only Nix knows where the skills are.
    "skills.mattpocock" = {
      package = "phenix-skills";
      entry = "phenix_skills::directory";
      requires = [ "session.skills" ];
      options = {
        id = "mattpocock";
        path = "${skills-mattpocock}";
      };
    };
  };
  # What `phenix-agent-full` has on top of `phenix-agent`.
  fullCatalog = standardCatalog // lib.importJSON ./packages/phenix-agent-cli/plugins.full.json;
  # The plugins of this repository, for the list `mkPhenixAgent` takes. The ID
  # "provider.groq" is `agentPlugins.provider.groq`.
  listPlugins = lib.mapAttrsToList (
    id: plugin: {
      inherit id;
      requires = plugin.requires or [ ];
      parts.agent = removeAttrs plugin [ "requires" ];
    }
  );
  agentPlugins = lib.foldl' lib.recursiveUpdate { } (
    map (plugin: lib.setAttrByPath (lib.splitString "." plugin.id) plugin) (listPlugins fullCatalog)
  );
  selectPlugins = import ./nix/agent-plugins.nix {
    inherit lib pkgs pluginList;
    manifests = workspaceManifests;
    lock = lib.importTOML ./Cargo.lock;
    launcher = "packages/phenix-agent-cli";
    catalog = fullCatalog;
  };
  # Only the listed plugins are compiled. An empty list is the launcher alone.
  mkPhenixAgent = lib.makeOverridable (
    {
      plugins,
      release ? true,
    }:
    let
      selection = selectPlugins plugins;
    in
    mkRust {
      name = "agent-cli";
      packages = [ "phenix-agent-cli" ];
      inherit release;
      command = "cargo build --locked --offline -p phenix-agent-cli ${lib.optionalString release "--release"}";
      inherit (selection) manifests roots prepare;
      cargoDeps =
        if selection.lock == null then
          workspaceDeps
        else
          pkgs.rustPlatform.importCargoLock {
            lockFileContents = selection.lock;
            allowBuiltinFetchGit = true;
          };
      installPhase = ''
        mkdir -p "$out/bin"
        install -m755 target/${if release then "release" else "debug"}/phenix-agent "$out/bin/phenix-agent"
        # Loads every selected plugin, so an invalid one fails the build.
        "$out/bin/phenix-agent" --help
      '';
    }
  );
  mkRust =
    {
      name,
      packages,
      command,
      release ? false,
      installPhase ? "mkdir -p $out; touch $out/passed",
      # A build may replace member manifests, add member paths and edit
      # the unpacked source; `mkPhenixAgent` uses this to select plugins.
      manifests ? workspaceManifests,
      roots ? [ ],
      prepare ? "",
      cargoDeps ? workspaceDeps,
    }:
    let
      paths = closure manifests (map memberFor packages ++ roots);
      hasCurl = lib.any (path: lib.elem path paths) [
        "packages/phenix-provider-sse"
        "packages/phenix-credentials"
      ];
      # Newer nixpkgs make Cargo builds link SQLite from nixpkgs even when a
      # crate bundles it, so consumers that follow their own need it here.
      hasSqlite = lib.elem "packages/phenix-storage" paths;
      manifest = (pkgs.formats.toml { }).generate "Cargo.toml" (
        workspace
        // {
          workspace = workspace.workspace // {
            members = paths;
          };
        }
      );
    in
    pkgs.rustPlatform.buildRustPackage {
      pname = "phenix-${name}";
      version = "0.1.0";
      src = sourceFor paths;
      inherit cargoDeps installPhase;
      postUnpack = ''
        cp ${manifest} "$sourceRoot/Cargo.toml"
        ${prepare}
      '';
      nativeBuildInputs = [
        pkgs.clippy
        # Tests of worktrees and of the sandbox.
        pkgs.gitMinimal
        pkgs.bubblewrap
      ]
      ++ lib.optional (hasCurl || hasSqlite) pkgs.pkg-config;
      buildInputs =
        lib.optionals hasCurl [
          pkgs.curl
          pkgs.zlib
        ]
        ++ lib.optional hasSqlite pkgs.sqlite;
      buildType = if release then "release" else "debug";
      buildPhase = ''
        runHook preBuild
        # Prune workspace-only records after narrowing members; registry inputs stay vendored.
        cargo metadata --offline --format-version 1 > /dev/null
        ${command}
        runHook postBuild
      '';
      doCheck = false;
    };
  test =
    name: packages: flags:
    mkRust {
      inherit name packages;
      command = ''
        cargo test --locked --offline ${lib.concatMapStringsSep " " (p: "-p ${p}") packages} ${flags}
        cargo test --locked --offline ${lib.concatMapStringsSep " " (p: "-p ${p}") packages} --doc
      '';
    };
  allPackages = map (path: workspaceManifests.${path}.package.name) members;
  integrationPackages = lib.filter (
    name:
    lib.hasInfix "integration" name
    || name == "phenix-launcher"
    || name == "phenix-orchestrator"
    || name == "phenix-sessions"
    || name == "phenix-agent"
    || lib.hasPrefix "phenix-agent-" name
    || lib.hasPrefix "phenix-frontend-" name
    || lib.hasPrefix "phenix-credentials" name
    || name == "phenix-provider"
    || lib.hasPrefix "phenix-provider-" name
  ) allPackages;
  docSource = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./AGENTS.md
      ./CONTRIBUTING.md
      ./GLOSSARY.md
      ./docs
      ./packages
      ./tools
    ];
  };
  # A development tool with its own lockfile. It never ships with the agent.
  inspector = pkgs.rustPlatform.buildRustPackage {
    pname = "phenix-ai-inspect";
    version = "0.1.0";
    src = ./tools/phenix-ai-inspect;
    cargoLock.lockFile = ./tools/phenix-ai-inspect/Cargo.lock;
    nativeCheckInputs = [
      pkgs.clippy
      pkgs.rustfmt
    ];
    preCheck = ''
      cargo fmt --check
      cargo clippy --offline --all-targets -- -D warnings
    '';
    meta.mainProgram = "phenix-ai-inspect";
  };
  agent-shell = pkgs.writeShellApplication {
    name = "phenix-agent-shell";
    # Nix itself comes from the system, so that it fits the system's daemon.
    text = ''
      export AGENT_SHELL_NIXPKGS=${nixpkgs}
      export AGENT_SHELL_PICK=${./shell/pick.nix}
      export AGENT_SHELL_LOCATE=${
        nix-index-database.packages.${system}.nix-index-with-small-db
      }/bin/nix-locate
    ''
    + builtins.readFile ./shell/agent-shell.sh;
  };
in
{
  packages.${system} = {
    phenix-agent-shell = agent-shell;
    kernel-smoke = mkRust {
      name = "kernel-smoke";
      packages = [ "phenix-kernel" ];
      release = true;
      command = "cargo build --locked --offline -p phenix-kernel --release --example basic";
      installPhase = ''
        mkdir -p "$out/bin"
        install -m755 target/release/examples/basic "$out/bin/kernel-smoke"
        "$out/bin/kernel-smoke"
      '';
    };
    phenix-agent = mkPhenixAgent { plugins = listPlugins standardCatalog; };
    phenix-agent-full = mkPhenixAgent { plugins = listPlugins fullCatalog; };
    phenix-ai-inspect = pkgs.writeShellApplication {
      name = "phenix-ai-inspect";
      text = ''
        exec ${inspector}/bin/phenix-ai-inspect --agent "${
          self.packages.${system}.phenix-agent
        }/bin/phenix-agent" "$@"
      '';
    };
  };
  legacyPackages.${system} = { inherit mkPhenixAgent agentPlugins; };
  checks.${system} = {
    docs = pkgs.runCommand "phenix-doc-links" { nativeBuildInputs = [ pkgs.python3 ]; } ''
      python3 ${./ci/check-doc-links.py} ${docSource}
      touch $out
    '';
    # Without a Nix daemon nothing can be fetched here, only chosen.
    agent-shell =
      let
        pick =
          command: candidates:
          (import ./shell/pick.nix {
            inherit
              nixpkgs
              system
              command
              candidates
              ;
          }).choice;
      in
      assert pick "jq" [ "gojq" ] == "jq";
      assert pick "rg" [ "ripgrep" ] == "ripgrep";
      assert
        pick "magick" [
          "imagemagick"
          "imagemagickBig"
        ] == "imagemagick";
      assert
        pick "latexmk" [
          "texliveFull"
          "texliveMedium"
        ] == null;
      pkgs.runCommand "phenix-agent-shell-check" { nativeBuildInputs = [ agent-shell ]; } ''
        export HOME="$TMPDIR" SOME_TOKEN=secret
        test "$(phenix-agent-shell -c 'echo "a$SOME_TOKEN"')" = a
        status=0
        phenix-agent-shell -c 'exit 7' || status=$?
        test "$status" = 7
        status=0
        phenix-agent-shell -c 'no-such-program' 2> errors || status=$?
        test "$status" = 127
        grep "no-such-program: command not found" errors
        touch $out
      '';
    kernel-smoke = self.packages.${system}.kernel-smoke;
    agent-cli =
      pkgs.runCommand "phenix-agent-smoke"
        { nativeBuildInputs = [ self.packages.${system}.phenix-agent ]; }
        ''
          phenix-agent provider list
          phenix-agent skills grilling
          phenix-agent skills | grep -- '- wayfinder: '
          printf 'smoke\n' | phenix-agent run --frontend terminal --provider fake --database :memory:
          touch $out
        '';
    # The build loads every plugin once.
    agent-full = self.packages.${system}.phenix-agent-full.override { release = false; };
    # Without plugins only the launcher itself is compiled.
    agent-core =
      let
        agent = mkPhenixAgent {
          release = false;
          plugins = [ ];
        };
      in
      pkgs.runCommand "phenix-agent-core" { nativeBuildInputs = [ agent ]; } ''
        phenix-agent --help | tee help
        grep "No plugin provides a command." help
        # `! command` would not stop the build.
        if phenix-agent run; then exit 1; fi
        if grep -r phenix-graph ${agent}/bin; then exit 1; fi
        touch $out
      '';
    # Scenario files, and one MCP session, against the shipped executable.
    scenarios =
      pkgs.runCommand "phenix-ai-scenarios"
        {
          nativeBuildInputs = [
            pkgs.python3
            self.packages.${system}.phenix-ai-inspect
          ];
        }
        ''
          mkdir -p "$out"
          for file in ${./scenarios}/*.json; do
            phenix-ai-inspect --scenario "$file" | tee -a "$out/results.txt"
          done
          python3 ${./tools/phenix-ai-inspect/tests/session.py} phenix-ai-inspect
        '';
    # A trimmed selection plus one data and one Rust plugin from outside.
    agent-plugins =
      let
        verification = entry: {
          src = ./verification/agent-plugin;
          package = "phenix-agent-plugin-verification";
          entry = "phenix_agent_plugin_verification::${entry}";
        };
        agent = mkPhenixAgent {
          release = false;
          plugins = with agentPlugins; [
            command.provider
            protocols.basic
            provider.groq
            {
              id = "provider.example-data";
              requires = [ "protocols.basic" ];
              parts.agent = {
                package = "phenix-provider";
                entry = "phenix_provider::declared";
                options = {
                  id = "example-data";
                  endpoint = "https://api.example.com/v1";
                  auth = "bearer";
                  protocol.chat-completions.route = "chat/completions";
                };
              };
            }
            {
              id = "provider.example-rust";
              requires = [ "protocols.basic" ];
              parts.agent = verification "definition";
            }
            {
              id = "command.example";
              parts.agent = verification "command";
            }
          ];
        };
        evaluates = plugins: (builtins.tryEval (mkPhenixAgent { inherit plugins; }).drvPath).success;
      in
      # A missing requirement and a repeated plugin fail before anything builds.
      assert !evaluates [ agentPlugins.provider.groq ];
      assert
        !evaluates (
          with agentPlugins;
          [
            command.provider
            command.provider
          ]
        );
      pkgs.runCommand "phenix-agent-plugins" { } ''
        ${agent}/bin/phenix-agent provider list | tee actual
        echo '["example-data","example-rust","groq"]' | diff - actual
        test "$(${agent}/bin/phenix-agent example --name plugin)" = "Hello plugin"
        # The selection has no `run` command.
        if ${agent}/bin/phenix-agent run; then exit 1; fi
        touch $out
      '';
    format =
      pkgs.runCommand "phenix-format"
        {
          nativeBuildInputs = [
            pkgs.cargo
            pkgs.rustfmt
            pkgs.nixfmt
          ];
        }
        ''
          cp -r ${sourceFor members} source
          chmod -R u+w source
          cp ${./Cargo.toml} source/Cargo.toml
          cd source
          cargo fmt --all --check
          nixfmt --check ${./outputs.nix} ${./nix}/*.nix ${./shell}/*.nix
          touch $out
        '';
    clippy = mkRust {
      name = "clippy";
      packages = allPackages;
      command = "cargo clippy --locked --offline --workspace --all-targets -- -D warnings";
    };
    storage = test "storage" [ "phenix-storage" "phenix-schema" ] "--all-targets";
    graph = mkRust {
      name = "graph";
      packages = [ "phenix-graph" ];
      command = ''
        cargo test --locked --offline -p phenix-graph --all-targets
        cargo test --locked --offline -p phenix-graph -p phenix_port_args_derive --doc
      '';
    };
    kernel = test "kernel" [ "phenix-kernel" ] "--all-targets";
    agent-construction = mkRust {
      name = "agent-construction";
      packages = [ "phenix-agent" ];
      command = ''
        cargo test --locked --offline -p phenix-agent --example mock --test frontend --test tool_extension --test real_harness --test model_provider --test diagnostics --test context --test turn_driver --test conversation -- --nocapture
      '';
    };
    no-default = mkRust {
      name = "no-default";
      packages = allPackages;
      command = ''
        cargo test --locked --offline ${
          lib.concatMapStringsSep " " (p: "-p ${p}") allPackages
        } --no-default-features --lib --tests
        cargo test --locked --offline --workspace --no-default-features --doc
        # Workspace dependents can re-enable graph's default features.
        cargo test --locked --offline -p phenix-graph --no-default-features --lib --tests
        cargo test --locked --offline -p phenix-graph --no-default-features --doc
      '';
    };
    integration =
      let
        packages = [ "phenix-kernel" ] ++ integrationPackages;
      in
      mkRust {
        name = "integration";
        inherit packages;
        command = ''
          cargo test --locked --offline ${lib.concatMapStringsSep " " (p: "-p ${p}") packages} --all-targets
          # The same commands through the shell that the editor's chat uses.
          PATH=${agent-shell}/bin:$PATH PHENIX_SHELL_STATE=$TMPDIR/agent-shell \
            cargo test --locked --offline -p phenix-orchestrator --test orchestration commands
          test -d "$TMPDIR/agent-shell/bin"
        '';
      };
  };
  devShells.${system}.default = pkgs.mkShell {
    packages = [
      pkgs.cargo
      pkgs.rustc
      pkgs.rustfmt
      pkgs.clippy
      pkgs.pkg-config
      pkgs.curl
      pkgs.zlib
      pkgs.binutils
      pkgs.lld
      pkgs.bubblewrap
    ];
  };
  formatter.${system} = pkgs.nixfmt;
}
