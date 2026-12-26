# Phenix AI.nvim

Neovim frontend for the [Phenix AI](https://github.com/matthis-k/phenix-ai) M1/P1 Basic agent. The supported Nix default is the real ACP client; no oldmain native Lua binding, agent loop or compatibility backend is packaged.

## Packages

- `phenix-ai-nvim` (also `default` and `phenix-ai-nvim-basic`): installed Basic ACP client, with the runtime's scripted Model for deterministic use.
- `phenix-ai-nvim-live`: the same Neovim UI connected to the runtime's HTTP Model.
- `phenix-ai-nvim-openai-api` (opt-in): verified OpenAI API-key login through the runtime-owned credential store, provider catalog, and account-scoped HTTP model selection.
- `phenix-ai-nvim-p1-auth` (opt-in): one native ACP client for OpenAI API keys (masked input or named environment source) and ChatGPT browser OAuth with provider-owned logout.
- `phenix-ai-nvim-live-prompt`: headless real-model prompt runner (answer on stdout; diagnostics on stderr).

All outputs use the same `phenix_client` Lua SDK, Neovim UI and ACP v1 transport. The flake lock pins the matching Phenix M1 runtime; the distribution must follow this client/runtime pair.

## Interactive use

Install the plugin into Neovim and configure the normal frontend:

```lua
require("phenix_nvim").setup({ auto_connect = true })
```

The Basic package supplies its exact ACP executable without needing a PATH lookup. Editor presentation overrides such as `side`, `width` and `compose_height` are permitted. The client must not configure Phenix's credentials, process environment, state store, graph, logging policy or execution limits.

Use `:Phenix new` to open a chat, write into the compose window, and press Enter in normal mode or write the buffer to submit. `:Phenix cancel` stops the answer, and `:Phenix capabilities` displays capabilities advertised by the connected runtime.

## Sessions

One window holds any number of chats. Showing another one stops nothing: the hidden session goes on, and each chat keeps its draft and its place. With two or more chats the window bar shows them as tabs, with `◌` while one answers, `●` when a hidden one has something new to read, and `×` when its last turn failed.

| Command | Key in the chat | Effect |
|---|---|---|
| `:Phenix session new` | | An empty chat beside the open ones |
| `:Phenix session next`, `previous` | `]b` `L`, `[b` `H`, or click a tab | Swap |
| `:Phenix session select` | | Open a saved session, or go to it if it is open |
| `:Phenix session workers` | | List the agents of this session |
| `:Phenix session timeline` | | Everything that the session and its agents said and did |
| `:Phenix session close` | middle click on a tab | Take the chat out of the window; its session goes on, or closes if it is idle and many are open. It stays stored |

A session that an orchestrator started opens like any other: you see what it did, follow it live and can write to it. Messages that the orchestrator wrote say `From NAME`, and Enter on that line opens the sender. A permission question names its session if that is not the one you look at.

### Subagents

The chat of an orchestrator shows the work of its agents as one line, such as `Subagents  ◆ tester needs permission · 1 running · 1 done   parser: Read lexer.lua`. The rest is one key away:

- **List**: Enter on that line, or `:Phenix session workers`. For each agent: what it does, how long its turn takes, the tokens it used and the files its commits changed, with a warning if several changed the same file. Enter opens its chat, where you can write to it; the orchestrator gets a note about that. `x` stops it.
- **Timeline**: `:Phenix session timeline`. Every message and tool call of the orchestrator and all agents by time, one line each, following the work while the cursor is on the last line. Enter shows the whole text, `f` only one agent, `gd` goes to its chat. Turns from before Phenix recorded times stand first.
- **Status line**: `require("phenix_nvim.status").agents()` says `◌ 2 agents` while they work, also without an open chat.

Short remarks of the orchestrator between two reports are only in the timeline. Questions and longer answers stay in its chat.

If the agent queues prompts, you can send the next one during an answer. It shows as `Waiting` until its turn. If a turn fails, its prompt comes back to the compose window, unless you began another one.

The bar above the transcript shows the open chats, what this one does (ready, working, waiting for you, or blocked and why) and how many of its agents work or need you. Click `+` for another chat.

`<C-w>k` and `<C-w>j` go between the transcript, what is attached and the prompt. The prompt grows with its text, up to a third of the window. Pictures and quotes above it take their lines from the transcript.

## Tool calls

A call takes one line: what it did and whether it worked. A line that names a command, a file or a change comes from the view of that tool; other tools show their name.

| Key | Shows |
|---|---|
| `Enter` | The call opened or closed: output, changes as a diff, the whole message to an agent |
| `1`, `2` | Closed, opened |
| `3` | Input and output in full, as they were sent |

Any plugin can bring a view for a tool, or replace one that comes with the chat ([`views.lua`](lua/phenix_nvim/transcript/views.lua) uses the same call):

```lua
require("phenix_nvim").tool_view("weather", {
  -- The line. Each piece has a text and, if you like, a highlight group.
  summary = function(call) return { { "Weather in " }, { call.input.city, "Title" } } end,
  -- What Enter opens: one list of pieces per row, with a `fill` behind the row.
  details = function(call) return { { { call.output }, fill = "DiffAdd" } } end,
})
```

Both functions are optional, and so is `status`, for a call that worked but has bad news. `call` has `name`, `environment`, `state`, `input` and `output`. `setup({ tool_views = { weather = … } })` does the same. If a view fails, the call shows as it would without one. The colors are the `Phenix…` groups in [`theme.lua`](lua/phenix_nvim/transcript/theme.lua), mixed from your colorscheme.

## References

Press Enter on a paragraph, list item or code block of the transcript, or select text and press Enter. The prompt gets `[1]`, and the transcript shows `[1]` behind the passage. `:Phenix reference` does the same for code in a file. Quotes, code and pictures share one count through the session, so `2` means one thing in it. Behind a number the name is shown dimmed, such as `[1](main.lua)`, `[2](photo.png)` or `[3](“I would take…”)`. The name is not part of the text, so there is nothing to edit around.

What the markers mean stands above the text: pictures first, then one line per quote or place. For the prompt it has a window of its own, `Attached`, which closes with the last item. There `dd`, `x` or a visual selection removes items from the prompt, `u` undoes that, and Enter goes to the source. While the cursor is on a `[1]`, the transcript highlights its passage.

The agent gets the marker where you put it and the quoted text or code below your prompt. `gd` on a marker goes to its source, in the prompt and in the transcript, where Enter does the same. Delete the marker to drop the reference; undo brings it back.

## Files

Type `@` and part of a name to pick a file of the project. A path such as `src/` or `./` completes without it. The accepted path becomes a reference, and a picture is attached as one. Accepting a file from another path completion does the same, with Neovim's own menu or blink.cmp.

The agent gets the path and the text of the file as it is when you send the prompt. Files over 32 KB, 64 KB in one prompt, and binary files are only named, so the agent needs access to the workspace to read them.

## Images

`:Phenix image [path]` attaches a PNG, JPEG, GIF or WebP file, or the picture in the clipboard. In the prompt, `p` pastes a copied picture. Small previews with their names stand side by side above the text. A picture is sent with the prompt, saved with the session and shown in both windows.

Neovim draws pictures only in terminals with the Kitty graphics protocol, such as kitty, WezTerm and Ghostty. Elsewhere you see only the titles. Formats other than PNG, and PNGs over 1 MB, need ImageMagick to be shown, but not to be sent.

Model identity is read from ACP session configuration; `:Phenix model` selects from currently authorized runtime choices. The opt-in OpenAI API preset supports `:Phenix auth` for the specifically admitted profile. The default Basic preset remains scripted and its provider management can be metadata-only. Session listing is partial (sessions known to this connection). The combined P1 auth package provides a separately authorized ChatGPT OAuth connection; this does not establish a particular ChatGPT subscription entitlement. Full cross-provider routing, arbitrary account switching, client-side tool admission and logs remain unsupported and must not fall back to a legacy client.

## Usage limits

Above the prompt stands what your next message uses:

```text
 sonnet · Claude plan                      ▆▆▆▆▆▆▆▆▆▆ week 40% left
 2 queued                                          resets Sat 05:00
```

The meter shows the limit that this model reaches first. It turns to a warning at
20% left. At the limit the second row says so, with the reset time. A narrow
window drops the less important parts first. `:Phenix usage` lists every limit.
The limits belong to the account, so every chat that uses it shows the same
numbers, also before its first prompt. `:Phenix auth` shows them beside each
account, with every limit at the top of its folder. `:Phenix usage` also says when
they reset.

Only providers that report their usage appear here: Claude Code (plan limits),
OpenCode Go (subscription limits) and OpenRouter (budgets of the key). ChatGPT
offers no such report, so the row says only "Usage limit reached" after ChatGPT
refuses a prompt, without a reset time.
Phenix reads the numbers when a chat or the list of accounts opens and after an
answer, at most once a minute. `r` in the list reads them again.

## Opt-in verified OpenAI API authentication

Use the `phenix-ai-nvim-openai-api` package (or distribution
`nvim-nix-openai-api`). Create a private credential directory outside the Nix
store and explicitly enable the file backend in the runtime environment:

```sh
mkdir -p "$HOME/.local/state/phenix/openai-api-credentials"
chmod 700 "$HOME/.local/state/phenix/openai-api-credentials"
export PHENIX_CREDENTIAL_FILE_DIRECTORY="$HOME/.local/state/phenix/openai-api-credentials"
export PHENIX_CREDENTIAL_FILE_CONSENT=1
```

Inside Neovim use `:Phenix auth`, enter the OpenAI API key through masked
input for the authorized `openai/api/personal` profile, then create a session
with `:Phenix new`, select an authorized model with `:Phenix model`, and
send a prompt. Credential import never means authenticated: the provider must
check its models endpoint and report the current `Authenticated` status.
`:Phenix auth revoke openai api personal` revokes this profile; session
restart and revoked selected models must not reuse it. Secrets are not
embedded in Nix source, history, ACP model selections, or frontend catalogs.

The opt-in file backend is protected by filesystem permissions but is not
encrypted at rest. Model discovery is not a guarantee of inference quota.
This API-only preset does not implement ChatGPT OAuth. Use the separate
`phenix-ai-nvim-p1-auth` composition for the combined authorized API and
ChatGPT browser sign-in paths.

## Opt-in combined OpenAI API and ChatGPT OAuth authentication

Install `phenix-ai-nvim-p1-auth` or use the corresponding distribution
package `nvim-nix-p1-auth`. Give the runtime an explicitly opted-in private
credential directory outside the Nix store:

```sh
mkdir -p "$HOME/.local/state/phenix/p1-auth-credentials"
chmod 700 "$HOME/.local/state/phenix/p1-auth-credentials"
export PHENIX_CREDENTIAL_FILE_DIRECTORY="$HOME/.local/state/phenix/p1-auth-credentials"
export PHENIX_CREDENTIAL_FILE_CONSENT=1
nix run github:matthis-k/phenix#nvim-nix-p1-auth
```

Inside Neovim, `:Phenix auth` selects between the runtime-advertised
OpenAI API-key route and ChatGPT browser OAuth. The API key can be entered
through masked input or referenced by an environment-variable name; for
ChatGPT follow the browser challenge and complete its callback. Esc/q cancels
the browser flow. Then use `:Phenix new`, `:Phenix model`, and a prompt.
Sign out the explicit ChatGPT account with
`:Phenix auth revoke openai chatgpt personal` and confirmation.
If remote revocation cannot be confirmed, the UI warns that credentials
were removed locally and **does not claim server-side sign-out**. The
filesystem-protected credential backend is not encrypted at rest.

The combined editor and local deterministic product tests are verified in CI;
external-account eligibility, real inference, refresh and issuer-side
revocation still require a separate live acceptance test. See the
[distribution acceptance checklist](https://github.com/matthis-k/phenix-nvim/blob/main/docs/auth-ux-test.md).

## Live HTTP Model

Supply credentials only to the runtime's process environment:

```sh
export OPENAI_API_KEY="..."  # alternatively PHENIX_MODEL_HTTP_API_KEY
export PHENIX_MODEL_HTTP_MODEL="gpt-4.1-mini"
nix run .#phenix-ai-nvim-live-prompt -- "Describe your available tools"
```

Set `PHENIX_MODEL_HTTP_ENDPOINT` for another OpenAI-compatible chat-completions endpoint. The default product does not incur an API charge: the live Model is opt-in. CI uses a local HTTP streaming fixture, not provider credentials.

## Contracts and verification

The runtime exclusively owns sessions, graph execution, model/provider catalogs, permissions, storage and durable history. `phenix_client` forwards ACP requests and subscribes to events. `phenix_nvim.runtime` projects those responses into the existing sidebar/transcript/compose controls, never a second authoritative state store.

`nix flake check -L` validates the installed P1 default and Basic ACP product. The product acceptance covers real Neovim chat, two turns with tool calls, resource links, failure/retry of a missing ACP executable and replay of SQLite-journal history. Unit tests cover request/permission validation and callback lifetime. No oldmain code path is exercised or shipped.

See [the client roadmap](spec/p1-p2-client-roadmap.md), [P1 SDK contract](spec/p1-client-sdk.md) and [runtime management issue #891](https://github.com/matthis-k/phenix-ai/issues/891). Advanced agent, MCP client-contributed capabilities and A2UI negotiation are additive later work, not alternative P1 backends.

## Isolated FBP editor preview

On x86_64 Linux the optional `phenix-ai-nvim-fbp-review` artifact exercises the
real FBP ACP executable with a deterministic local provider. It does not replace
Basic or the existing authenticated product. Use the usual `:Phenix new`,
compose/send, and `:Phenix session load` flow. Restart/replay uses the same
project directory. The default preview state lives under
`$XDG_STATE_HOME/phenix/fbp-review` (or `~/.local/state/phenix/fbp-review`);
use a distinct `PHENIX_FBP_REVIEW_STATE` per simultaneous preview process.

This is for validating the editor/runtime boundary without network credentials or
workspace writes. The preview does not claim model switching, session discovery,
or the old interactive Auth and OAuth workflows.

### Real FBP inference

The separately packaged `phenix-ai-nvim-fbp` client starts the same FBP runtime
with an explicitly configured provider, connection, protocol, model, credential
source and private session root. For anonymous access:

```sh
export PHENIX_FBP_PROVIDER=ovhcloud-anonymous
export PHENIX_FBP_CONNECTION=api
export PHENIX_FBP_PROTOCOL=chat-completions
export PHENIX_FBP_MODEL=Olala-v1.0-mini-7A1B
export PHENIX_FBP_CREDENTIAL=anonymous
export PHENIX_FBP_STATE="$HOME/.local/state/phenix/fbp-ovhcloud"
```

For OpenRouter, select `openrouter`, an exact compatible model and
`PHENIX_FBP_CREDENTIAL=env:OPENROUTER_API_KEY`; export the actual key separately.
Use a distinct private state directory for each binding. The credential
variable holds a source specifier, never a secret. The installed real launcher
refuses missing configuration and never selects a mock. No tool grants are
implicit. In-editor provider selection, login and model switching still require
the FBP ACP capability contracts; this launch configuration is not that UI.


### Managed FBP conversations

The `phenix-ai-nvim-fbp-managed` package needs no provider environment
variables. Use `:Phenix new`, enter a prompt, then run `:Phenix send`.
A new chat uses the model that you chose last, also after a restart; you see it
above the prompt. The picker opens by itself only if you never chose one, or if
its account cannot use it now. Nothing else is needed to open a chat.

Run `:Phenix model` at any time, with or without a chat. In an empty chat it sets
the model for the first prompt. In a running one it continues the chat with
another model, whose provider then receives the chat history.

`:Phenix auth` opens the same list at the accounts. You can sign in, sign out
with `x`, and choose a model in either.

The picker works like a file browser. Each folder is one way to pay, with its
own sign-in and models. Phenix never replaces one with another.
"Authenticated" lists what you can use now, with what is left of its
limits. "Supported" has a row for every way to sign in to another provider. If an
account does not work, its row says why. The colors repeat what the text says.

| Key | Action |
| --- | --- |
| `j` `k` | Move |
| `Enter` | Open a folder, choose a model, start a sign-in, or unlock the keyring |
| `l` | Open a folder |
| `h` `Backspace` | Go back |
| `/` | Filter; at the top this searches all folders |
| `r` | Load again |
| `x` | Sign out of this account, after a question |
| `q` `Esc` | Close and keep your draft |

- **ChatGPT plan**: open the folder, choose **Sign in with ChatGPT**, and finish in
  the browser on the same machine. The models of your plan then appear. The
  launcher supports one ChatGPT registration per account directory.
- **Claude plan** uses your installed Claude Code. Run `claude auth login` in a
  terminal first. Phenix does not see that sign-in; it asks Claude Code whether
  there is one, and for the models that your plan offers. `opus` always means the
  newest Opus; the list shows which version that is now. For an older version,
  choose **Another version…** and type its name, such as `Opus 5.5`. Claude Code
  checks it, and it stays in the list. If `ANTHROPIC_API_KEY` is set where Neovim
  starts, Claude Code bills that key instead, and the folder says
  **Claude Code with API key**. In the Advanced package
  Claude can ask to read project files; you approve each call.
- **OpenCode Go**: open the folder and enter a key from the OpenCode Console. It
  uses your Go subscription. After a limit, OpenCode charges your balance only if
  you allowed that in the Console.
- **OpenAI API** and **Anthropic API**: open the folder and enter a key. Its
  organization pays per use, not your ChatGPT or Claude plan.
- **OpenRouter** uses your credit. Choose **Sign in with OpenRouter**, which
  creates a key named "Phenix" in your account, or enter a key. Signing out
  removes the key from this computer only. Delete it in OpenRouter's settings.
- **OVHcloud** offers the remote Olala model without a key.
  The provider receives your prompt and chat history. Use non-sensitive text.

Phenix stores sign-ins and keys in your desktop keyring. If it is locked, your
desktop asks for its password when you sign in or choose a locked account. Without
a keyring, it stores them in private files that are not encrypted, under
`~/.local/state/phenix/fbp-managed/.credentials/`. A keyring is recommended.

Run `:Phenix session new` to start an empty chat.
The launcher grants no local tools. Run `:Phenix session select` in the
same project to open a saved conversation from the session-title picker.
Phenix checks the project and model before replay. If the chat cannot use its
model any more, for example after you signed out or replaced a key, the picker
opens and the chat goes on with the model that you choose. Re-enter keys from earlier previews. Old unbound journals
cannot be resumed.

The launcher keeps plaintext chats in `$XDG_STATE_HOME/phenix/fbp-managed`
or `~/.local/state/phenix/fbp-managed`. Several Neovim windows
can use it at once, but each chat is open in one window at a time. Both FBP presets share this account registry. The older
default launcher has separate credentials.

### Agents in a chat

The managed and Advanced previews let a chat start other sessions on the models you
can use; see [Agents and reviews](../agent/packages/phenix-agent-cli/README.md#agents-and-reviews).
They have no files unless you name a Git project before you start the editor:

```sh
export PHENIX_AGENT_PROJECT=/absolute/project
export PHENIX_AGENT_CHECKS='test=["cargo","test"]'
```

Agents then read this project without asking you for each file, and change it only in
private worktrees. Every line of `PHENIX_AGENT_CHECKS` is a command that runs code
they wrote with your permissions.

### Advanced FBP on Linux

`phenix-ai-nvim-fbp-advanced` adds approved project reads, a limit to recent
turns and a search in older messages. Start Neovim in the project directory. Follow the same authentication and chat steps as
managed FBP. Select a model that supports function calls. Try asking it to
read a specific file and summarize it.

- Check the provider, root and file before choosing **Allow once**. Enter
  defaults to **Deny**. Closing a request also declines it.
- Approved file contents and listings go to the provider and remain in
  plaintext chat history. Each new read needs a fresh decision.
- The model sees 12 recent completed turns, can search this chat's older
  messages and gets up to eight tool calls per turn. It has no write or
  command grant. Review interrupted reads before continuing.
- Use `:Phenix usage` for the account's usage limits and the last completed live
  turn. Token counts are the last provider report, with `?` for missing values. Replay clears the turn.

Managed and Advanced share account storage and can run at the same time. Each
preset lists and reopens only its own conversations.
