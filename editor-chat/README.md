# Phenix AI.nvim

The Neovim chat of the [Phenix agent](../agent/README.md). The package
`phenix-ai-nvim` contains the plugin and starts the agent it was built with; the
[Phenix editor](../editor/README.md) includes it.

## Interactive use

Install the plugin into Neovim and configure the normal frontend:

```lua
require("phenix_nvim").setup({ auto_connect = true })
```

The package names its agent, so nothing is looked up in `PATH`. Editor presentation overrides such as `side`, `width` and `compose_height` are permitted. The client must not configure Phenix's credentials, process environment, state store, graph, logging policy or execution limits.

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
offers no such report, so Phenix learns about its limit only when ChatGPT refuses a
prompt, without a reset time.
Phenix reads the numbers when a chat or the list of accounts opens and after an
answer, at most once a minute. `r` in the list reads them again.

### When a model reaches its limit

A turn does not end at a usage limit, neither in your chat nor in an agent:

1. The first model from your list of alternatives that has usage left goes on.
2. If there is none, Phenix tells you, waits until there is usage again, and goes on.

Nothing changes the model unless you listed another one. `:Phenix alternatives` adds a
model to the list of the chat's model. `:Phenix alternatives edit` opens the file, which
is `phenix/model-classes.json` in your configuration directory:

```json
{
  "large": ["claude-code/local/claude-opus-5-5 high", "openai/chatgpt/gpt-5.6"],
  "summary": ["claude-code/local/claude-haiku-4-5"]
}
```

The order is yours. Only models of accounts that you signed in to are used. The model that
goes on receives the whole conversation, so list only providers that may see it. The chat
keeps this model until you switch back with `:Phenix model`.

While a chat waits, `:Phenix cancel` asks how to go on: stop, stop with a summary of the
state until now, or get that summary and keep waiting. A model from the list `summary`
writes it, without going on with the work; `:Phenix alternatives summary` adds one. A
message, or another model, makes Phenix try again at once. For an agent, `x` in the list of agents
offers the same choices.

Phenix tries again at the reset time. ChatGPT tells none, so there Phenix tries after 5, 15
and 30 minutes and then every hour. The wait ends when you close Neovim; the prompt stays
in the chat, and you can send it again.

## Menus and questions

All menus and questions have the same keys. `?` lists them,
with those that only this menu has. In the timeline, where `?` searches, it is `g?`.

| Key | Action |
| --- | --- |
| `j`, `k`, arrows, `gg`, `G`, `3j` | Move |
| Enter, or a number beside an answer | Choose |
| `/` | Filter; Esc clears it |
| `q`, Esc | Close, or cancel the question |

A menu ignores every other key, also if you or a plugin mapped it, and what
follows at once: `<leader>px` does not press `x`. Click outside a menu to close
it. A question that comes by itself, such as a permission, waits until you stop
typing, and starts on the answer that refuses. You can leave it open with `<C-w>` or the mouse and come back.

`require("phenix_nvim").setup({ select = true })` uses the same menu for every
`vim.ui.select`. Phenix Neovim does. To build a window of your own, see
`lua/phenix_nvim/ui/view.lua`.

## Models and accounts

No environment variable is needed. Use `:Phenix new`, enter a prompt, then run `:Phenix send`.
A new chat uses the model that you chose last, also after a restart; you see it
above the prompt. The picker opens by itself only if you never chose one, or if
its account cannot use it now. Nothing else is needed to open a chat.

Run `:Phenix model` at any time, with or without a chat. In an empty chat it sets
the model for the first prompt. In a running one it continues the chat with
another model, whose provider then receives the chat history.

`:Phenix effort` changes how much the model thinks, in the same way: for the running
chat, or for the first prompt of an empty one. `:Phenix effort high` does it without a
question, and `:Phenix effort default` leaves it to the model. The levels are the ones
that the provider reports for this model. Some providers report none.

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
| `Enter` | Open a folder, choose a model or an effort, start a sign-in, or unlock the keyring |
| `l` | Open a folder, or the levels of effort of a model that has them |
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
  **Claude Code with API key**.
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
Run `:Phenix session select` in the
same project to open a saved conversation from the session-title picker.
Phenix checks the project and model before replay. If the chat cannot use its
model any more, for example after you signed out or replaced a key, the picker
opens and the chat goes on with the model that you choose.

The launcher keeps plaintext chats in `$XDG_STATE_HOME/phenix/fbp-managed`
or `~/.local/state/phenix/fbp-managed`. Several Neovim windows
can use it at once, but each chat is open in one window at a time.

### Agents in a chat

A chat can start other sessions on the models you
can use; see [Agents and reviews](../agent/packages/phenix-agent-cli/README.md#agents-and-reviews).
They have no files unless you name a Git project before you start the editor:

```sh
export PHENIX_AGENT_PROJECT=/absolute/project
export PHENIX_AGENT_CHECKS='test=["cargo","test"]'
```

Agents then read this project without asking you for each file, and change it only in
private worktrees. Every line of `PHENIX_AGENT_CHECKS` is a command that runs code
they wrote with your permissions.

Set `PHENIX_SHELL=1` to let chats and writing agents run any command **with your
permissions and without asking**; read
[what that means](../agent/packages/phenix-agent-cli/README.md#agents-and-reviews) first.
Nix fetches the programs that a command needs. Keys, sign-ins and `.env` files are hidden
from commands. `~/.config/phenix/permissions.json` decides what
[chats, agents and checks](../agent/packages/phenix-agent-cli/README.md#agents-and-reviews)
may read and write.

### Project files

Start Neovim in the project directory and choose a model that supports tools.
Then ask it to read a specific file and summarize it.

- In a Git project, the model lists and reads files without asking. A repository
  at your home directory or above does not count.
- Elsewhere it asks. Check the provider, root and file. **Allow reads in this chat**
  lasts until you close the chat, change its model or leave Neovim. Enter defaults
  to **Deny**. Closing a request also declines it.
- Files whose names suggest secrets, such as `.env` and private keys, always ask.
  Secrets in other files are not recognized.
- Set `PHENIX_ASK_EVERY_READ=1` before you start Neovim to be asked every time.
- File contents and listings go to the provider and remain in plaintext chat history.
- The model sees 12 recent completed turns and can search this chat's older
  messages. It works until it is done or you stop it, unless you set
  `PHENIX_MAX_TOOL_CALLS` to limit the tool calls of a turn. It has no write or
  command grant without `PHENIX_SHELL`. Review interrupted reads before continuing.
- Use `:Phenix usage` for the account's usage limits and the last completed live
  turn. Token counts are the last provider report, with `?` for missing values. Replay clears the turn.

## Checks

`nix flake check` runs the client against a scripted agent (`editor-chat-ui`), and
the installed plugin with the real agent and its offline model
(`editor-chat-chat`, `editor-chat-accounts`). Real accounts are not tested there.
