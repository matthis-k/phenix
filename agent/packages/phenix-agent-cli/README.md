# Native agent executable

Build with `nix build .#phenix-agent` or `cargo build -p phenix-agent-cli`.

The native line-oriented frontend reads one prompt per line and writes streaming
text to stdout. A newline is written only after successful settlement and
conversation append. Errors terminate the process; previously streamed output
and tool effects are not rolled back. It is not a machine framing protocol.

Offline smoke. It uses the ordinary composed loop and a deterministic tool
roundtrip:

```sh
printf 'hello\n' | ./result/bin/phenix-agent run --frontend terminal --provider fake --database :memory:
```

Real OpenAI text inference uses an explicitly selected model, existing
credential source and conversation SQLite path:

```sh
./result/bin/phenix-agent run --frontend terminal --provider openai \
  --connection api --protocol chat-completions --model MODEL \
  --credential env:OPENAI_API_KEY --database ./conversation.sqlite
```

Use a private directory for the database; it contains plaintext prompts and
responses. Use `:memory:` for ephemeral history. One process should own each
database. The real-provider mode has no tool grants by default, no remote
environment, and no automatic credential fallback. Provider access is billed
according to the configured API account, not a ChatGPT subscription.

The terminal is the plugin `frontend.terminal`. It opens one session and waits
for each turn to end before it reads the next line. ACP is the plugin
`frontend.acp`. It uses the same session service, not terminal text parsing. An
agent built without one of them does not have that front end.

### Command structure

Use `phenix-agent --help` or `phenix-agent run --help`. All runtime
choices are named options. Provider and protocol IDs are resolved by the host,
not Clap enum values. Remote requests require explicit connection, model,
protocol and credential selections. The current launcher composes terminal
or ACP with the built-in profiles. For ACP fixtures use `--ephemeral` or a
private `--session-root`. There is no positional compatibility grammar.
Workspace and file grants are independent options; no grants are implicit.

### Restore a preselected session

Use the original workspace, provider, connection, protocol, model, and tool
grants. A mismatch prevents restore before the frontend can use the history.
The binding does not contain credential values, command arguments, or Unix
filesystem paths. Turn limits can change without changing the binding.

On Unix, the default workspace identity uses the directory device and inode.
Use `--workspace-id ID` when you need to move the workspace to a different
filesystem. Supply the same ID at creation and restore. With a workspace
grant, ACP must still name that directory. Otherwise, when you set an ID,
ACP must name the launcher's working directory. File aliases bind to the
opened files, so replacing a file can still prevent restore.

To adopt a populated journal without a binding, verify its original
configuration, then start with `--adopt-unbound-session`. Remove the flag
after adoption. The flag never overrides a mismatch. Without `--provider`, chats
have their own project and account binding, and `run` rejects both flags.

### Turn limits

Both frontends accept named host limits on the run command. For example,
`phenix-agent run --frontend acp --provider fake --ephemeral --max-tool-calls=8 --max-output-bytes=65536`
allows eight tool calls and 64 KiB of assistant text per turn. Set
`--max-tool-calls=0` for text-only turns.

All four turn limits are off by default. Each flag enables only its own limit.
Use `--max-jobs-without-progress=N` to cap consecutive jobs between nonempty
text deltas or tool requests, and `--max-jobs=N` for an absolute job ceiling.
Zero is an active turn limit. A new turn receives a fresh budget. The launcher
applies no default ceiling to the number or size of journaled turns.

For a real provider, independently enable a positive completion-token ceiling,
request or response byte budget, or transfer deadline with `--provider-max-tokens=N`,
`--provider-request-bytes=N`, `--provider-response-bytes=N`, or
`--provider-timeout-seconds=N`. Individual SSE frames are bounded to 1 MiB.

### Credential sources

Select exactly one source for either frontend:

- `env:OPENAI_API_KEY`: read the named environment variable per provider request.
- `file:/absolute/private-directory/key`: Unix private file slot, plaintext at
  rest; use a trusted directory with mode 0700.
- `keyring:openai.personal`: Linux Secret Service slot; requires an unlocked
  desktop keyring.

Store or rotate a key by piping its exact bytes (no newline) from a trusted
secret prompt to `phenix-agent credential save --source SOURCE`. The command refuses
interactive stdin so it does not echo typed secrets. Do not put keys in
command-line arguments. Remove a stored key with
`phenix-agent credential clear --source SOURCE`. Neither command accepts env sources.
No fallback, automatic login or OAuth provider flow is implied.

### Provider authoring

To add or remove a provider, edit [`plugins.json`](plugins.json) and rebuild.
See [Plugin manifest](#plugin-manifest). A provider is composed from a trusted endpoint, an explicit request authentication method and
a protocol adapter. The shared `phenix-provider` crate validates connection and
protocol selection and delegates model construction to the existing native
`Model` contribution. Discovery is independently replaceable. Provider login
and account lifecycle are separate from request authorization; this launcher
still selects one credential source explicitly. The host binds that source to
one exact committed provider plugin revision, connection and local account
ID through a `ProviderFactory`. Each authorization constructs an independent
`ProviderInstance` with its own grant ID. Clones share that grant. Account
IDs may be persisted by a host; optional display labels are metadata only.
One ACP launcher reuses its authorized instance across sessions, while model
backends remain session-local. The current CLI generates an ephemeral account
ID and supplies no label; it does not persist account metadata. An instance
explicitly selects a protocol for discovery or model creation. Revoking an instance denies future request authorization across its
clones but leaves other instances and the shared credential source unchanged.
Already authorized requests may finish. Protocol adapters receive only a narrow
request authority for relative routes within the connection, not raw secrets.
New model and discovery construction rejects stale or foreign plugin revisions.
Local account metadata is not a remotely verified account identity and is not
emitted by the CLI catalog command. Routing and account pools are outside the
provider abstraction.

### Plugin manifest

`plugins.json` selects the plugins compiled into the launcher. It is an object
keyed by plugin name. The launcher itself only loads plugins and runs the
subcommands they contribute. An empty object is valid and leaves just `--help`.
The order of entries does not matter.

Each plugin names a Rust function (`entry`) and the Cargo package that owns it.
Add the package to this crate's dependencies. The function returns a
`Result<impl PluginInstance, _>`:

```json
{
  "provider.example": { "package": "example-provider", "entry": "example_provider::definition" }
}
```

`requires` lists plugins that must be selected too, or the build fails. With `options`, the function receives them as JSON text. A provider that speaks
an existing protocol needs no Rust, only options for `phenix_provider::declared`:

```json
{
  "provider.example": {
    "package": "phenix-provider",
    "entry": "phenix_provider::declared",
    "options": {
      "id": "example",
      "label": "Example API",
      "endpoint": "https://api.example.com/v1",
      "auth": "bearer",
      "protocol": {
        "chat-completions": { "route": "chat/completions", "catalog": "models" }
      }
    }
  }
}
```

- `label` names what a request draws from. Clients show it. It is optional.
- `auth` is `"bearer"`, `"anonymous"` or `{ "header": "x-api-key" }`.
- `protocol` maps protocol IDs to their options. A loaded plugin must offer each one.
- The connection ID is always `api`.

A provider picks the protocols that its models speak. Each takes the `route` of
its requests, and `catalog`, the route of the provider's model list:

| Protocol | Offered by | Also takes |
| --- | --- | --- |
| `chat-completions` | `protocols.basic` | |
| `responses` | `protocols.basic` | Without options it is the variant of ChatGPT accounts |
| `messages` | `protocols.messages` | |

Phenix has no model list of its own. It asks the provider, and reads the lists of
OpenAI, Anthropic, OpenRouter, OpenCode and Mistral, or a bare JSON list with an
`id` for each model. Models that cannot chat are left out if the list says so. If
the list names the protocols of each model, as OpenCode's does, a model is offered
over the one that the list recommends.

A connection takes a pasted key. Its provider can add a browser sign-in with
`ConnectionDefinition::with_sign_in`: either one that replaces the key, as for
ChatGPT, or one that issues a key, as for OpenRouter.

A plugin offers a provider by contributing a `ProviderDefinition`, and a protocol
by contributing a `ProtocolFactory`. A provider that is only useful with its own
protocol can embed it with `ProtocolDefinition::new`.

Unknown keys fail the build. Invalid endpoints, unknown protocol options, missing
or ambiguous protocols, duplicate provider IDs and duplicate commands fail when
the plugins load. The Nix build loads them once; with Cargo, run `phenix-agent --help`.
Durable sessions are bound to the provider ID, so changing it prevents their
restore.

### Add a subcommand

A plugin adds a subcommand by contributing a `phenix_launcher::Command`, which
wraps an ordinary Clap command. It can use the builder API, or derived `Args` and
`Subcommand` types through `with_args` and `with_subcommands`:

```rust
pub fn command() -> Result<Command, Infallible> {
    let clap = clap::Command::new("example").about("Greet someone");
    Ok(Command::with_args(clap, |args: ExampleArgs, _plugins| {
        println!("Hello {}", args.name);
        Ok(ExitCode::SUCCESS)
    }))
}
```

Run it with `phenix-agent example --name you`. Two plugins cannot provide the
same command or alias. `run`, `provider`, `credential` and `recovery` are
added this way by the `command.*` plugins.

### Add skills

A skill is a folder with a `SKILL.md` in the
[Agent Skills](https://agentskills.io/specification) format. `session.skills` tells the
model of each chat and agent which skills there are, and gives it a tool to load one.
Skills with `disable-model-invocation: true` are the user's: the model only
proposes them, until the user agrees or writes a line that begins with `/name`.

- The user adds skills in the folders that the options of `session.skills` name.
- A plugin adds them by contributing a `phenix_skills::Collection`, from files compiled into it
  or from a directory. `skills.mattpocock` is such a directory, which the Nix build adds.

`phenix-agent skills` lists them, and `phenix-agent skills NAME` shows what the
model gets. `session.log` records each use, and whether the user had named the skill.

### Add a front end

`run --frontend NAME` uses the front end that a plugin contributes under that
name as a `phenix_sessions::Frontend`. Two plugins cannot provide the same name.
There are two kinds. Both send messages through the session service, listen to
events and return when the user is done:

- `Frontend::new` shows one session that `run` has opened. It needs `--database`.
  `frontend.terminal` is an example.
- `Frontend::hosting` opens and loads sessions itself. It needs `--session-root`
  or `--ephemeral`, and it is the only kind for the managed and Advanced
  profiles. `run` passes it a `Source`, which either has the model and tools
  selected already or lets the user select them for each session. Grants stay in
  `run`: a front end cannot reach an account that it was not given.
  `frontend.acp` is an example.

### Add options and tools to `run`

A plugin can add options to the command of another plugin with
`phenix_launcher::Options`. They are ordinary Clap options and appear in its
`--help`. An option name that the command already has fails the build.

With `phenix_sessions::ToolOptions`, a plugin turns its options of `run` into
tools for sessions whose model `run` selected. The options are the user's
permission. A stored session only opens again with the same permissions.

`tools.files` adds `--workspace`, `--workspace-write` and `--file`.
`tools.commands` adds `--command` and requires `tools.files`. Without them, the
agent has neither the options nor the code behind them. Sessions started by
other sessions, and chats that read the project, use the file tools of
`tools.files`, so `run` refuses them without it.

### Add tools to sessions

A plugin changes sessions that run without `--provider` by contributing a
`phenix_sessions::SessionExtension`, which wraps a `SessionPlugin`. Its `extend` adds
tools and instructions when a session is composed, `finished` runs after each
turn, and `start` gets the `Service`, to follow all sessions as a `Listener`.

### Select plugins with Nix

`mkPhenixAgent` builds a launcher from a list of plugins. Only those are compiled,
and an empty list gives the launcher alone. Both names are under the flake's
`legacyPackages.${system}`:

```nix
mkPhenixAgent {
  plugins = with agentPlugins; [
    command.run
    protocols.basic
    provider.openai
    {
      id = "provider.example";
      requires = [ "protocols.basic" ];
      parts.agent = {
        src = inputs.example-provider;
        package = "example-provider";
        entry = "example_provider::definition";
      };
    }
  ];
}
```

`agentPlugins` holds the plugins of `plugins.json`. `parts.agent` takes the same
fields as an entry there, without `requires`. The build fails and names the
plugin if one it requires is not listed, or if a plugin is listed twice. A
package from this repository needs no `src`. The `phenix-agent` package is
`mkPhenixAgent` with every plugin of `plugins.json`. `phenix-agent-full` adds or
replaces those of [`plugins.full.json`](plugins.full.json), which aim at the same quality for
fewer tokens. To leave some out, override its list:

```nix
phenix-agent.override (agent: {
  plugins = lib.filter (plugin: plugin.id != "session.review") agent.plugins;
})
```

`src` is the crate's root, for a package outside this repository. The build:

- replaces its `phenix-*` dependencies with the launcher's own copies, so it must
  compile against the launcher's revision;
- takes third-party crates from its `Cargo.lock`, except where the launcher
  already locks a compatible version. Commit that lock if the plugin adds any;
- reads only its `[dependencies]` and `[build-dependencies]`. It cannot inherit
  fields from a Cargo workspace, and Phenix crates in target-specific tables
  are not replaced.

Outside plugins are trusted native code. Only the packages of selected plugins
and their dependencies are compiled.

### Default providers

`phenix-agent provider list` lists the loaded provider IDs. Every declaration uses
the same explicit host selection, account/instance lifecycle, credential source
and native model contribution. The terminal and ACP launchers use the same
inventory.

If a model requests several tools in one answer, they run one after the other. A
request that Phenix cannot use, such as an unknown tool or wrong arguments, does
not run. The model learns why and can correct it. After three such answers in a
row, the turn fails.

A model's reasoning is returned to its provider within the turn, but not stored.
Some providers refuse a conversation without it. Later requests then say that it
is missing.

The API connections use Chat Completions. The managed ChatGPT connection uses Responses. Live interoperability remains unverified.
In particular, provider-specific request parameters, usage reporting and native
protocol support require separate acceptance. A catalog lists observations, not executable offers.

Providers without a `catalog` use explicit model IDs until their discovery format
and route are validated. Mistral's endpoint is a public preview. Gemini's compatibility endpoint is beta and does not replace
a native GenerateContent adapter. References for the additional endpoints:

- https://api-docs.deepseek.com/api/create-chat-completion/
- https://console.groq.com/docs/openai
- https://ai.google.dev/gemini-api/docs/openai
- https://docs.mistral.ai/inference/conversations/chat-completion
- https://docs.together.ai/docs/inference/openai-compatibility
- https://inference-docs.cerebras.ai/resources/openai
- https://docs.z.ai/guides/capabilities/mcp-call

Example using a declared provider and an explicitly selected compatible model:

```sh
phenix-agent run --frontend terminal --provider groq \
  --connection api --protocol chat-completions --model MODEL \
  --credential env:GROQ_API_KEY --database :memory:
phenix-agent run --frontend acp --provider deepseek \
  --connection api --protocol chat-completions --model MODEL \
  --credential env:DEEPSEEK_API_KEY --session-root /private/session-root
```

OpenAI Responses and Gemini GenerateContent remain distinct
protocol work, not new endpoint declarations. ChatGPT subscription auth requires
its own supported login lifecycle. xAI's current Responses interface is a
target of the Responses adapter rather than adding a new legacy integration.

### Claude with an API key

The `anthropic` provider uses the Messages API with a key from the Claude
Console. It bills that organization, never a Claude plan. Anthropic reports no
usage limits for such a key.

```sh
phenix-agent run --frontend terminal --provider anthropic \
  --connection api --protocol messages --model claude-opus-5-6 \
  --credential env:ANTHROPIC_API_KEY --database :memory:
```

### Claude through Claude Code

The `claude-code` provider runs your installed Claude Code (`claude -p`). The
process answers a turn and waits up to 15 minutes for the next one, so that the
conversation is not sent again. Claude Code signs in and contacts Anthropic itself. Phenix never sees
the credential, so the connection counts as anonymous. Install Claude Code and run
`claude auth login` in a terminal first. Managed clients learn from
`claude auth status` whether that is done. Phenix does not offer that sign-in:
[Anthropic does not permit it in third-party applications](https://code.claude.com/docs/en/legal-and-compliance).

```sh
printf 'Reply with a short greeting.\n' | phenix-agent run --frontend terminal \
  --provider claude-code --connection local --protocol claude-code --model sonnet \
  --credential anonymous --database :memory:
```

`--effort high` says how much a model thinks. It works with every remote provider
whose model has such levels.

For managed or Advanced ACP, grant each model you want to offer, for example
`--grant-anonymous-model claude-code/local/claude-code/sonnet`. Model IDs are the
aliases or full names that `claude --model` accepts. Grant
`claude-code/local/claude-code/*` for every model. `_phenix/providers/models`
with a null `profile_id` then returns what Claude Code itself offers, with the
version that each alias means now. Claude Code can leave older versions out of its
list but runs them. Send one as `name`, such as `Opus 5.5` or `claude-opus-5-5`:
Claude Code checks it with your account, and it then stays in the list, in
`.accounts` of the session root.

- A signed-in Claude plan pays through its limits. If `ANTHROPIC_API_KEY` is set
  where Phenix starts, Claude Code bills that key instead.
- Claude Code runs without its own tools, project files, hooks, plugins or MCP
  servers, and does not store the session. It still tells the model the working
  directory and platform.
- Claude can request the Phenix tools you granted. Phenix asks for approval and
  runs them as for any other model. Claude Code reaches them through an MCP
  server on 127.0.0.1 that exists for that turn and requires a random token. If
  an organization policy blocks MCP servers, the turn fails with a message.
- `--provider-timeout-seconds` restarts after each tool, so waiting for your
  approval does not count.
- Phenix sends the conversation as JSON text with `@` escaped. Otherwise, Claude
  Code would attach any file named as `@path` in a prompt or an earlier answer.

### Anonymous live smoke test

OVHcloud documents anonymous access and lists Olala-v1.0-mini-7A1B as free.
Use an explicitly anonymous connection (never a dummy or fallback API key).
Send only synthetic prompts; do not grant any local tools for this smoke test.

```sh
printf 'Reply with a short greeting.\n' | phenix-agent run --frontend terminal --provider ovhcloud-anonymous \
  --connection api --protocol chat-completions --model Olala-v1.0-mini-7A1B \
  --credential anonymous --database :memory: \
  --provider-timeout-seconds=60 --provider-response-bytes=1048576
```

The standalone **Provider Live Smoke** workflow uses OpenRouter on trusted
main revisions. It sends a synthetic prompt to `openrouter/free` with the
repository secret `OPENROUTER_API_KEY`. Missing credentials skip live
verification. Pull requests and offline checks need no provider credentials.
A completed nonempty stream passes; exit 75 means an inconclusive upstream
HTTP 429/5xx, known DNS/connect failure or an explicit transfer deadline
(including after response bytes arrive), and emits a SKIPPED notice rather
than claiming compatibility. Exit 75 remains a failed turn, never a successful
partial response. TLS, protocol, premature EOF, authentication, configuration
and cleanup failures are failures, not skips. Do not retry
automatically or use this test to infer that other models work. Anonymous
access is rate-limited to two requests per minute per IP and model.

References:
- https://docs.ovhcloud.com/en/guides/public-cloud/ai-machine-learning/ai-endpoints-getting-started
- https://www.ovhcloud.com/en/public-cloud/ai-endpoints/catalog/olala-v1-0-mini-7a1b/

### Credential verification

```sh
phenix-agent provider verify --provider openrouter --connection api --credential env:OPENROUTER_API_KEY
```

OpenRouter uses its authenticated current-key endpoint, not the public model
catalog. A successful response is an observation about the credential at that
moment, not model entitlement or a persistent login state. HTTP 401 is a
credential rejection; transport failures and other HTTP errors remain errors.
OpenCode Go reads the subscription's usage, because its model catalog is public.
HTTP 403 there means that the key has no active Go subscription.
Providers without a declared verification method report unsupported. No
inference request, credential mutation or retry is performed.

### Model catalog observation

Use the selected provider and credential source to request its reported model IDs:

```sh
phenix-agent provider models --provider openai --connection api --protocol chat-completions --credential env:OPENAI_API_KEY
phenix-agent provider models --provider openrouter --connection api --protocol chat-completions --credential env:OPENROUTER_API_KEY
phenix-agent provider models --provider opencode-go --connection api --protocol chat-completions --credential env:OPENCODE_GO_API_KEY
phenix-agent provider models --provider opencode-zen --connection api --protocol chat-completions --credential env:OPENCODE_API_KEY
```

The command returns JSON with the plugin/revision, provider, connection,
protocol and sorted model IDs. The
catalog endpoint is fixed by the provider declaration, not derived from user or
model input. Optional `--provider-timeout-seconds` and `--provider-response-bytes`
apply to this request. A catalog response is an observation, not proof of
inference entitlement, available quota, protocol compatibility or an authenticated
ACP connection. Some providers offer public catalogs. No model is implicitly
selected and no session or credentials are changed. The manually selected
Chat Completions model has no asserted model-specific capabilities: the
adapter's support for streaming, tools and usage does not establish that the
remote model supports these features.

### OpenRouter

Both launchers also support an explicitly selected OpenRouter Chat Completions
model and its own credential source:

```sh
phenix-agent run --frontend terminal --provider openrouter \
  --connection api --protocol chat-completions --model PROVIDER/MODEL \
  --credential env:OPENROUTER_API_KEY --database :memory:
phenix-agent run --frontend acp --provider openrouter \
  --connection api --protocol chat-completions --model PROVIDER/MODEL \
  --credential env:OPENROUTER_API_KEY --session-root /private/session-root
```

The same bounded text/tool SSE adapter is reused, with a fixed OpenRouter HTTPS
endpoint and distinct provider identity. Select a compatible model; alternate
protocols are not supported by this adapter. Use a separate session root when
switching provider configuration. Endpoint and request format reference:
https://openrouter.ai/docs/api/api-reference/chat/send-chat-completion-request
Live provider calls have not been exercised in CI.

### Workspace read access (Linux)

Explicitly grant a trusted workspace directory using `--workspace /absolute/root`. It is an option of the plugin `tools.files`:
`workspace-list` enumerates directory names and `workspace-read` reads UTF-8
files up to 128 KiB. The client cwd is not a grant. Kernel openat2 beneath-root
resolution denies symlinks, absolute/parent paths and mount crossings; there
is no fallback on unsupported kernels. The host must choose a root whose
contents are appropriate to send to the selected model provider (including
hidden files and hardlinks). No writes or command execution are granted.

### Explicit file editing

Use `--workspace-write /absolute/root` instead of `--workspace /absolute/root` to
add the independently granted `workspace-edit` tool. It takes a relative path,
nonempty old text and replacement text; the old text must occur exactly once,
including overlapping matches. Existing regular UTF-8 files only, with one
hardlink and a 128 KiB limit before and after. Edits preserve the inode; a
cooperating file lock serializes calls. This is not atomic crash-safe editing
or a CAS against non-cooperating editors; an I/O error can leave partial changes.
Use version control and a trusted workspace. No deletion or commands.

The same explicit write grant adds `workspace-create` for a relative path and
UTF-8 text (128 KiB limit) in an existing directory. A temporary sibling file
is written and synced, then published with Linux no-replace rename. Existing
entries (including symlinks) are never overwritten. New files use mode 0600
subject to umask. Publication can succeed even if directory sync subsequently
fails; a crash before rename can leave a temporary file. No implicit directory
creation. As with editing, a trusted workspace is required; directory handles
retain authority if a directory is renamed by another process.

### Approved commands (Linux)

With an explicit workspace grant, the plugin `tools.commands` can run fixed commands
by alias:

```sh
phenix-agent run --frontend terminal --provider openrouter \
  --connection api --protocol chat-completions --model PROVIDER/MODEL \
  --credential env:OPENROUTER_API_KEY --database :memory: \
  --workspace-write /absolute/project --command 'check=["/absolute/path/to/cargo","check"]'
```

The model sees the alias `check`, not authority to supply new executable names,
arguments, shell expressions or environment variables. Commands run with the
host user's OS authority, not inside a filesystem sandbox. Only PATH is inherited;
API-key variables are not passed directly. Select trusted commands and workspace
contents; build scripts can execute arbitrary code with the user's permissions.
The runner caps stdout and stderr at 64 KiB each and sets a 60-second deadline.
Timeout/error kills the direct child and attempts to kill its process group
before reaping. A daemonized descendant may escape; commands must not daemonize.
ACP cancellation retires the activation and signals the command runner to stop.
The direct child and its process group are terminated on observed cancellation;
this remains cooperative, not arbitrary native callback preemption.

### OpenCode Console (Zen) and Go

Select `opencode-zen` or `opencode-go` using the provider option in either frontend. Each is an explicit endpoint and provider identity,
with independently selected credentials. The Go endpoint is separate to avoid
silently routing subscription requests to the balance-billed Console endpoint.

```sh
phenix-agent run --frontend terminal --provider opencode-go \
  --connection api --protocol chat-completions --model glm-5.3 \
  --credential env:OPENCODE_GO_API_KEY --database :memory:
phenix-agent run --frontend acp --provider opencode-zen \
  --connection api --protocol chat-completions --model kimi-k3 \
  --credential env:OPENCODE_API_KEY --session-root /private/session-root
```

These commands use the current Console inference URLs, not the older Zen
URLs. The environment variable names above are launcher choices, not implicit
credential lookup. Models speak `chat-completions`, `messages` or `responses`;
`provider models` lists those of one protocol. Gemini models use a protocol that
Phenix does not support, so they are not offered.

OpenCode Go requires an ID for each conversation (`x-opencode-session`). Phenix
sends a pseudonym that stays the same when a managed conversation is reopened,
never its own session name. A provider asks for this with
`ConnectionDefinition::with_conversation_header`.

See https://opencode.ai/docs/console/api/inference/ and
https://opencode.ai/docs/console/go/ for current API details.


### Verified credential enrollment

`phenix-agent provider list --details` reports declared connections, protocols
and verification support, not authenticated accounts or usable model offers.

A native management client may submit exact secret bytes over stdin to
`phenix-agent provider authenticate --provider openrouter --connection api
--credential keyring:openrouter.personal`. This stages the proposed key in
memory and verifies it remotely before replacing the named OS Secret Service
slot. Rejection, unavailable verification, cancellation, or unsupported
verification leaves the existing slot unchanged. No environment variable or
plaintext fallback is needed. A private file slot remains an explicit host
choice. OpenRouter checks its current-key endpoint and OpenAI checks the authenticated API model catalog. Successful enrollment is not quota or model entitlement
proof. A subsequent run selects the exact same credential source.

The managed Neovim launcher uses the native enrollment operation with its
own account slots. Use `:Phenix auth` to enroll a key in that launcher.


### Managed ACP authentication boundary

Without `--provider`, you choose a model for each chat. A trusted launcher may
then start ACP without a session root or credential environment variable:

```sh
phenix-agent run --frontend acp \
  --credential-store keyring \
  --grant-account openrouter/api/df1f6b8c-04d9-4c62-9d73-2cdafc3db6b2=Personal
```

The example UUID is illustrative; the real host must supply its own stable
account UUID. The launcher grants an exact provider/connection/account.
The runtime derives its credential slot from that complete identity. The
existing ACP authentication UI can enumerate only granted actionable
authentication methods, submit a key, query provider verification and
remove the local credential. Arbitrary slot names and paths are not
accepted over ACP. A regular inference launcher has no management grant.

With an additional explicitly granted private `--session-root`, the host
can compose a new session from a verified account catalog. The existing
`_phenix/providers/models` request returns paged observations. The standard
ACP `session/new` request must include
`_meta["io.github.matthis-k.phenix-ai/modelSelection"]` containing exactly
`provider_id`, `connection_id`, `profile_id`, `protocol_id`, `model_id`
and `revision` from that catalog. Stale or unoffered selections are denied.
If the catalog lists `efforts` for the model, the selection can also have one of
them as `effort`. Without it the model keeps its default. The session keeps the
choice until another selection.
The host verifies the exact credential again before composing, and refuses
a changed credential on subsequent requests. Local credential removal or
replacement revokes current instances. Removing an API key only deletes its
local copy. ChatGPT sign-out also attempts to revoke the renewable session.


For an installed editor launcher, use `--grant-provider openrouter/api`
instead of hardcoding a UUID. The launcher must grant an existing private
`--session-root`. Under that root's exclusive lock, Phenix creates/reuses
one stable local account identity per explicitly granted connection.
The registry contains UUID metadata only; the secret stays in the credential store.
This initially provisions one Personal profile per connection; additional
independent account identities can be explicitly granted. No automatic
provider routing or account pool is involved.

### Account storage and grants

`--credential-store` decides where the secrets of managed accounts go:

| Value | Storage |
| --- | --- |
| `keyring` (recommended) | The unlocked desktop keyring (Linux Secret Service) |
| `file` | `.credentials/` in the session root, one mode 0600 file per account |
| `auto` | The keyring where one exists, otherwise files |

Files are **not encrypted**: anyone who can read your files, or a backup of them,
can use the account. Saving to a locked keyring asks for its password. If you
cancel, `auto` saves no new sign-in, and it updates one that is already in a file
there. After you add a keyring, `auto` moves each secret there when it next
changes, for example when you sign in again. To check that nothing is left in a
file, list `.credentials/`.

Use the following grants. Choose a provider in `:Phenix auth`. The browser must
share the host's loopback interface.

| Grant | Authentication | Inference |
| --- | --- | --- |
| `--grant-provider openai/api` | OpenAI API key | Chat Completions |
| `--grant-provider openai/chatgpt` | Sign in with ChatGPT | Account-specific models via streaming Responses |
| `--grant-provider openrouter/api` | OpenRouter API key | Chat Completions |

The ChatGPT grant uses one local registration per launcher root. The host
checks PKCE, state, signed identity and plan permission before enrollment.
The ACP client sees a browser URL and an attempt ID. Tokens stay in the
credential store. Refresh keeps the enrollment. Signing in again creates a fresh
enrollment and invalidates earlier sessions. Raw key import, environment
binding and direct terminal credential selection are disabled for ChatGPT.
The Responses connection sends the selected history with `store: false`.
See [Sign in with ChatGPT](https://developers.openai.com/siwc/token-sharing-open-source).

### Anonymous model selection and replay

To offer one remote model without a key, run the launcher from your project.
Use an existing private directory for `--session-root`.

```sh
phenix-agent run --frontend acp --session-root /private/sessions \
  --grant-anonymous-model ovhcloud-anonymous/api/chat-completions/Olala-v1.0-mini-7A1B
```

You can combine this grant with `--grant-provider openrouter/api --credential-store auto`.
ACP advertises the anonymous choices under
`agentCapabilities._meta["io.github.matthis-k.phenix-ai/anonymousModels"]`.
Send one complete choice as the `modelSelection` value on `session/new`.
Only that explicit selection enables anonymous inference. The provider
receives your prompts and chat history.

### Project files in chats

On Linux, `--workspace` without `--provider` lets your chats read the
project. Launch from the project directory. Keep session storage private and
outside the project. Select a model with tool calling support in the ACP client.

```sh
phenix-agent run --frontend acp --workspace "$(pwd -P)" \
  --session-root /private/sessions --max-tool-calls 8 \
  --credential-store auto --grant-provider openrouter/api \
  --grant-provider openai/api --grant-provider openai/chatgpt
```

Actual tool use depends on the selected model. The provider request gets these
tools in the environment `project`:

| Tool | Result |
| --- | --- |
| `workspace-list` | One directory listing, up to 512 names |
| `workspace-read` | One UTF-8 file, up to 128 KiB, or some of its lines: `PATH:FIRST-LAST`. Every tenth line starts with its number, such as `40|` |

In a Git project, these tools do not ask. A repository at your home directory or
above it does not count. Elsewhere each use asks, and you can allow the reads of
the open chat. Files whose names suggest secrets, such as `.env` and private keys,
always ask. `--ask-every-read` asks every time.

Review the provider, root and relative path before allowing a request.
Results go to the provider and are saved in plaintext in
the conversation. They can remain in future context. Denying a new
read does not remove previously shared content. Project reads reject links
and mount crossings. Without `--provider`, `run` refuses command and write
grants, because nothing would ask you before each use.

If a turn is interrupted while the result of a tool is unknown, it requires explicit review before the next prompt.
Review never repeats the operation.
Several launchers can share a session root and its accounts. A chat is open in one
of them at a time; the others answer `InUse` until it is closed there. With
`--provider`, a launcher needs the session root for itself. A chat keeps what it was created
with: a launcher without `--workspace` does not list or open chats that can read
the project, and the reverse.

### Long chats

| Plugin | Effect |
| --- | --- |
| `session.recent-turns` | The model receives only your 12 to 23 latest messages with what followed them, and reviewed interruptions. `turns` sets the lower number; that many leave at once, so that the start of the chat stays cached. Turns that only agents caused do not count. You still see the full chat. With `results`, long tool results from before the latest turn also leave, together once they exceed that many bytes. The model sees a note with an ID and can ask for the result again with `history-result`. `results_uncached` is the limit for a chat in which less than a fifth of the input came from the provider's cache, measured from 50,000 input tokens on. `phenix-agent-full` sets 100,000 and 20,000 |
| `session.history-search` | The model can search the completed messages of the same chat, up to six excerpts |

They apply to chats that you open without `--provider`, not to agents. Leave them
out of the plugin list to send the full history.

### Agents and reviews

In an ACP chat whose model you chose, the model can start other sessions and direct
them. Ask for it in words, for example "let two agents compare these parsers".
You talk to the chat you opened, and it reports what the agents found.

| Plugin | Adds |
| --- | --- |
| `session.agents` | Tools to start agents on any model you granted, write to them, stop and list them. Also `diff-explain` and `diff-review` |
| `session.review` | Tools to let two models work on one change until both approve it, and to let several models review the project together |
| `session.shell` | With `--shell`, a tool to run any command |
| `session.log` | A log of turns and reviews, and `phenix-agent churn` |
| `session.chat-search` | The agents' tools `code-search` and `code-size` in the chat itself, for the `--agent-project`. Only in `phenix-agent-full` |

Remove an entry from `plugins.json` to remove the feature. Agents and reviews go on
until they are done or you stop them. Set `options` of `session.agents` to limit what
one chat can start: `sessions` in total, `running` at the same time, `turns` that you
did not start for each agent, and `tokens` of all agents together, without cached
input. The model is told to start agents only when you ask for them; `"start": "free"`
lets it decide. `rounds` of `session.review` limits reviews that name no limit themselves.
Your own messages are never limited, and `--max-tool-calls` and similar
options do not apply to agents.

Agents do not talk to each other. The chat can attach the last report of one agent to a
message for another one. Phenix adds the text word for word, below a line that starts with
"Attached by Phenix" and names the agent and its model, and tells the chat what was
delivered and when the receiver reads it. An unknown agent or one without a report is an
error, and nothing is sent. A report over 64 KiB is cut, and both sides see that.

An agent is an ordinary session. `session/list` names its parent, and `session/load`
opens it, also while it works. You can write to it; the chat that started it gets
a note. A message to a busy session waits. Cancelling the first chat also stops its
agents. After a restart, agents are listed as stopped and continue with the next
message. A review cannot continue after a restart, but its branch stays: start a new
review with that branch as its base.

Agents have no files by default. Two options give them a Git project:

```sh
phenix-agent run --frontend acp --session-root /private/session-root \
  --grant-anonymous-model claude-code/local/claude-code/opus \
  --grant-anonymous-model claude-code/local/claude-code/sonnet \
  --agent-project /absolute/project --agent-check 'test=["cargo","test"]'
```

- `--agent-project` lets agents read the project **without asking you for each
  file**, and send its content to their provider. This includes untracked files.
  With `session.chat-search`, the chat itself can also search the project **without
  asking you**. A search leaves out files whose name suggests a secret, such as `.env`
  or private keys.
- Agents write only in private worktrees below the session root (Linux). They start
  from the last commit, so uncommitted changes are missing. The host commits their
  work after each turn to a branch `phenix/NAME-ID`. It never touches your checkout
  or your branches and merges nothing. If you moved that branch or have it checked
  out, the next commits go to `phenix/NAME-ID-2`, and so on. Worktrees that were unused for two weeks
  are removed; branches stay. If the project is a folder inside a repository, agents
  can only read it, because a worktree always holds the whole repository.
- `--agent-check` adds a command that the host runs in a worktree after each change.
  Agents can also run it, but cannot change it. It **runs code that a model wrote,
  with your permissions**, gets only a few harmless environment variables, and ends
  after 30 minutes. Afterwards the host undoes its changes, except in files that Git
  ignores, and ends the processes it started. If a model wrote an ignored file, the
  report says that no commit has it.

`--shell` gives chats a `shell` tool in the directory where you started, and agents that
write one in their worktree. It works without `--agent-project` too. Agents that only read
get none.

- Every command runs **with your permissions and without asking you**. It can read, change
  and send everything that is not hidden. Text that a model reads, such as a web page, can
  mislead it into running something.
- Secrets are hidden with bubblewrap, which must be on `PATH`: keys, sign-ins, browser
  profiles and shell histories in your home directory, `/run/secrets`, this program's own
  data, and files in the project that are not in Git and look like secrets, such as
  `.env`. The list is in [`sandbox.rs`](../phenix-orchestrator/src/sandbox.rs).
- `--permissions FILE` changes what is hidden and what can be written; see below.
- `sudo`, the keyring, the desktop and Docker are out of reach too, because each of them
  leads to the secrets. So is `git push` with an SSH key.
- **The Nix daemon is not out of reach. If you are in its `trusted-users`, a command can become
  root through it.** A command can also change a file that you run later, such as `~/.bashrc` or
  a Git hook. This protects from accidents, not from a program made to break out.
- Each command is a new shell without input. It ends after 10 minutes, together with what
  it left in the background.
- The middle of a long output is left out. All of it is in a private file in `/tmp` until the next
  long output or the end of the session.
- If a command names a hidden file, or writes where it can only read, the result says so.
- Variables whose names suggest secrets, such as `OPENAI_API_KEY`, are not passed on.
- If an agent commits or switches branches in its worktree, Phenix moves `HEAD` back and
  keeps the files, because it commits them itself.
- Before each command of an agent, Phenix saves the files of its worktree as a commit on
  `worktree/saved`, a ref that only this worktree has. The agent can get back what a
  command of its own lost. Not saved are files that Git ignores, and new ones that are
  larger than 10 MB, have a name that suggests a secret or are in a repository of their own.

`--permissions` takes a JSON file, in the editor
`~/.config/phenix/permissions.json`. It works like the permissions of a user, for each kind
of sandbox:

```json
{
  "all": { "files": { "~": "read", "~/.cache": "write", "~/notes": "none" } },
  "chats": { "files": { "~/.ssh": "read" } },
  "agents": { "network": false },
  "checks": { "files": { "~/.cache": "read" } }
}
```

- `none` hides a path, `read` allows only reading, `write` allows everything. The closest rule
  above a file applies. Without a rule a file can be written, unless it is one of the secrets
  above. A rule for exactly that path, or for one below it, opens a secret again.
- `all` applies to every sandbox that has no rule of its own for the same path. The directory in
  which a command runs can always be written, unless a rule names that directory itself.
- The kernel applies the rules, so they hold for every program that a command starts, such as
  `cat`, `sed` or a script, and cannot be undone from inside.
- What a chat starts can do no more than the chat: agents also have the rules of `chats`, and
  checks also those of `agents`, because agents can run them.
- Rules only take away from your own permissions. They apply from the next start, and a path that
  does not exist is an error.
- `"network": false` also cuts off `localhost`. Nix can still fetch, because its daemon runs
  outside. Close that with `"/nix/var/nix/daemon-socket": "none"`.
- The file tools follow `none` too: agents cannot read such a file, and a chat asks you first. It
  also works without `--shell`, for checks. A file that Git tracks stays readable in
  worktrees and in Git's history.

If `phenix-agent-shell` is on `PATH`, Nix provides the tools. The editor always includes it;
elsewhere install `phenix#phenix-agent-shell`. Then:

- A command has the project's development shell: the `.envrc` if you allowed it with
  `direnv`, or else the default shell of the closest `flake.nix`. **Its `shellHook` runs with
  the first command, also in a project that you only wanted to look at.** The shell is
  evaluated again only when a tracked `.nix` or lock file changes. If a flake has only
  named shells, the model is told their names and chooses one with
  `phenix-agent-shell --dev-shell NAME`. That stays chosen for the project and its worktrees;
  you can run the command yourself too.
- A missing command is fetched from the nixpkgs that Phenix was built with, and then runs.
  If several packages have it and none is the obvious one, the model gets the list.
- What `make`, `xargs`, an `sh` script or Python does not find is fetched after the command, and
  the model is told to run it again.
- Libraries come from `nix-shell -p`. Nothing is installed in your profile. Links to fetched
  programs and the kept development shells are in `~/.cache/phenix/agent-shell`.
- Programs that are not in nixpkgs or are unfree, and services, are not provided.

Agents with files can also search them (`code-search`) and measure lines and nesting
(`code-size`). Both leave out files that Git ignores, files whose names suggest secrets and
what `--permissions` hides.

A review that changes the project goes like this:

1. Both models read the project and assess the task without seeing each other.
2. Each criticizes the other's assessment once.
3. The first one writes. The host commits and runs the checks.
4. The other one reviews the commit and records findings.
5. They swap. The run ends when both approve the same commit and its checks pass.
6. At the round limit, if there is one, the chat shows you both positions. Your decision
   continues the review, and both models get it.

If you stop a review or a model fails, continuing also shows the reviewer what the
interrupted turn wrote, and runs the checks that did not finish.

A joint review only reads. Ask for example "let Opus and GPT review the error handling and
the performance together". Two to four models take part, and Phenix runs these steps:

1. Every model reviews all areas alone, records its findings and says for each area whether
   it examined it fully, partly or not at all.
2. Each gets the full reports of the others, looks at each finding itself, and confirms it,
   refutes it or calls it unclear, with evidence. It can also say that two findings are the
   same defect, which then counts once.
3. Disputed findings get one more round, in which an author can also withdraw one.
4. The chat gets the agreed, disputed, withdrawn and unchecked findings, and the areas that
   were only partly covered or not at all, and writes the result for you.

A model that fails or that you stop leaves the review, and the others go on. A joint review
does not continue after a restart. The checks do not run in it.

`phenix-agent churn --session-root PATH [NAME] [--json]` shows where work was done
twice: lines that one model wrote and the other replaced, findings that came back,
and rounds that changed code without closing a finding. The log is in `log/` in the
session root, stays on your computer and contains no messages, only the text of
findings and why a turn failed.

A client that sets `io.github.matthis-k.phenix-ai/managedSessions` in its
capabilities receives `_phenix/session/changed` for every session, with `sessionId`,
`parent`, `name`, `kind`, `model`, `account`, `selection`, `state`, `blocked`, `last`, `asking`, `queued`,
`problem`, `tokens` and `published`. `last` tells how the last turn ended: `complete`, `stopped` or
`failed`. `asking` is true while the running turn waits for an approval. `selection` is what
a client sends to choose the same model and effort again, without the `revision`.
The states are:

| State | Meaning |
| --- | --- |
| `stored` | Only on disk. |
| `idle` | The next message starts at once. |
| `waiting` | Has a message but may not start yet. |
| `running` | A turn runs, or plugins act on the finished one. |
| `stopping` | Was told to stop and has not ended yet. |
| `blocked` | Cannot go on without the user. |
| `switching` | Gets another model. |

`blocked` says why: `sign-in`, `usage-limit`, `model` when the account cannot use the
model, or `review` when a tool was interrupted and its result is unknown. The waiting
messages stay. Any message from the user tries again, oldest message first, and so does
another model for the first three reasons. An agent that writes to a blocked agent gets
the reason as an error instead.

### Go on after a usage limit

A turn that reaches a usage limit does not end. `--model-classes PATH` names a JSON file with
lists of models that may stand in for each other:

```json
{"large": ["claude-code/local/claude-opus-5-5 high", "openai/chatgpt/gpt-5.6"],
 "summary": ["claude-code/local/claude-haiku-4-5"]}
```

An entry is `PROVIDER/CONNECTION/MODEL`, optionally with the protocol before the model and
with a level of effort after a space. The first list, by name, that has the current model
counts. Its first model that the user is signed in to and that has usage left goes on with
the same turn. It gets the conversation and the outcomes of the tools that ran already. A
provider that does not tell its usage is tried. The file is read at each limit; an invalid
one is an error at the start. It does not work with `--provider`.

Without such a model the session is `blocked` for `usage-limit`, and `retry_at` tells when it
tries again, in milliseconds since 1970: at the reset time that the provider reports, or else
after 5, 15 and 30 minutes and then every hour. With several models, the earliest time
counts. The prompt request stays open. A message,
another model or `session/cancel` ends the wait. Closing the program ends it too, and the
prompt stays in the journal as an interrupted turn. `instead_of` names the model that another
one
replaces; the session keeps that model until the user chooses another or it reaches a limit too.

During the wait, `_phenix/sessions/summarize` with `sessionId` and `stop` lets a model from the
list `summary` write what the state of the task is. That model gets no tools and does not go
on with the task. The text arrives as a message of the session. With `stop: true` it ends the
turn as its answer, and with `false` the session keeps waiting. The request fails if the
session does not wait or no listed model can write, and the wait goes on.

### What sessions publish

`published` has what plugins tell about the session, by key. Agents and reviews
publish a `change` when there is one for the user to judge: `project`, `directory`,
`branch`, `base` and `commit`, `running` while somebody works on it, `outcome`,
`findings`, `checks`, and in `reply` the session that takes the user's remarks and the
words to put above them.

A session that the user opened publishes `explained` after it called `diff-explain`: the
name of a `diff` from the user's message, an `overview` and `segments` with the numbers of
`hunks`, or with `parts`: the `hunk` and its lines `from` and `to`. The client that sent
the diff gave it the name and the numbers, and must show hunks and lines that no segment
names, too. The tool reads no files.

In the same way, `reviewed` follows a call of `diff-review`: the name of the `diff`, an
`overview` and `findings`, each with a `severity` (`high`, `medium` or `low`), a `title` and
a `text`, and with the `hunk` and its lines `from` and `to` unless it is about the whole diff.

A `user_message_chunk` that another session wrote has an `origin` in its `_meta`.
Updates that `session/load` replays have `replay`.

### Change the model of a conversation

Send `session/load` with a new model selection in the same `_meta` field that
`session/new` uses. The capability `io.github.matthis-k.phenix-ai/modelSwitch`
announces this. The host checks the selection as for a new chat, binds the
journal to the new model and replays the history. The new provider receives the
earlier conversation, including approved project reads, with the next prompt. A
running turn is never interrupted: the request fails with "this session is busy".

### Models that read images

A locked desktop keyring is an error with the reason `Locked`. Send
`"unlock": true` when the user asked for it; the desktop then asks for the
password before the answer. Beginning a sign-in does the same.

`_phenix/providers/models` returns `images` for each model: whether prompts can
contain images, or null if the provider does not say.

### Read usage limits

`_phenix/providers/usage` reports how much an account has left. It needs no
session and asks no model. The request has `scope: "user"`, `provider_id`,
`connection_id` and `profile_id`, which is null for a connection that needs no
sign-in in Phenix. Each session names these three as its `account`. The
capability `io.github.matthis-k.phenix-ai/usageReports` announces the request.

```json
{"reported": true, "observed_at": 1798106400, "windows": [
  {"id": "seven_day", "label": "week", "scope": "subscription", "model": null,
   "unit": "percent", "limit": 100, "remaining": 60, "resets_at": 1798261200}]}
```

Each window is one limit. `remaining: 0` means that it is reached. A limit with a
`model` applies only to models whose name contains that text. Times are Unix
seconds. Unknown values are null. `reported: false` means that the provider did
not opt in, so its usage is unknown.

| Provider | Source |
| --- | --- |
| Claude Code | Plan limits, as in its `/usage` |
| OpenRouter | Budgets of the API key, not the credit balance |
| OpenCode Go | 5-hour, weekly and monthly allowance of the subscription |

ChatGPT documents no way to read usage. When it refuses a prompt because of a
limit, the error data has `"usage_limit": true`.

A provider opts in with `ConnectionDefinition::with_usage`.

### Close a session

One process holds up to 64 open sessions. `session/close` stops a session and the
agents it started and frees their places. They stay stored, and `session/load`
opens them again once the last turn has ended. An agent closes only with the chat
that started it. The Neovim client closes idle sessions without a chat itself when
more than 32 are open.

### Account states

`_phenix/providers/auth/status` reports each account as `SignedOut`, `SigningIn`,
`Authenticated`, `Rejected`, or `NotChecked` with a reason, for example when the
provider is offline or the keyring is locked. Only `Rejected` and `SignedOut` need a
new sign-in. A second sign-in for the same account cancels the first, whose next poll
says `Cancelled`.

### Reopen managed and Advanced conversations

Use `session/list` to find conversations in the launcher's project.
Follow `nextCursor` for more results. Listing reads local binding metadata
only. A listed chat can still fail verification when you open it.
Use `session/load` with the original session ID and working directory.
The conversation database contains plaintext chat history and a binding to
the session ID, directory device and inode, provider, connection, protocol,
model and access type. A directory rename on the same filesystem preserves
this identity. Copying a project requires a new chat.

For keyed chats the host also checks the profile and a random enrollment
ID, verifies the key again and checks the current model catalog. Each
successful import writes a new ID together with the key in Secret Service.
Replacing or clearing the key prevents replay of earlier chats until you
choose a model for them again. Re-enter
keys from older managed previews through `:Phenix auth`. The launcher
refuses to adopt earlier journals without a binding.
