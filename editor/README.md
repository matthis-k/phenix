# Phenix Neovim

The complete Phenix Neovim distribution.

This repository owns editor configuration, LSP setup, keymaps, theme/UI composition, and distribution-specific feature plugins. It does not own the Phenix AI client implementation.

The chat is the plugin in [`editor-chat/`](../editor-chat/README.md), which starts the agent in [`agent/`](../agent/README.md). Both are part of the package.

## Run it

```sh
nix run github:matthis-k/phenix#nvim
```

`packages.x86_64-linux.nvim` installs `nvim`, `vi` and `vim`. The agent is built for x86_64 Linux only, and so is the editor. It uses Neovim's usual directories for state and data.

## Neovim module ownership

Distribution shortcuts invoke the installed editor feature modules directly
(`phenix.features.picker`, `phenix.features.notifier`,
`phenix.features.lsp`, etc.). Status bars use the Git feature module and the
public `phenix_nvim.status.get()` projection. No global `Phenix.api` registry,
`phenix.frontend` facade, or kernel-specific behavior is required for editor
features.

The editor feature modules do not expose or reimplement the agent's models,
permissions or sessions.

## Chat

Open `:Phenix new`, enter a prompt, then press Enter in normal mode or
run `:Phenix send`. The picker shows each provider as a folder of models.
Enter opens a folder or chooses a model, `h` goes back, `/` filters, and `q`
closes the picker and keeps your draft.
Accounts that you can use come first. Below them stands every way to sign in to
another provider, and Enter starts it. A new chat starts with the model that you
chose last and asks only if it cannot use it. `<leader>pn` opens an empty chat.
`<leader>pm` chooses a model at any time, also without a chat, and `<leader>pa`
shows the same list to sign in, or to sign out with `x`.
Above the prompt you see the model and how much of your Claude Code plan, OpenCode
Go subscription or OpenRouter budget is left and when it resets.
The list of accounts shows the same beside each account. `:Phenix usage` lists every limit.

Each folder is one way to pay, with its own sign-in and models:

| Folder | Setup |
| --- | --- |
| Anthropic API | Choose **Enter an API key** in the folder. This uses API billing, not a Claude plan. |
| ChatGPT plan | Choose **Sign in with ChatGPT** in the folder. Finish in a browser on the same host. The models of your plan then appear. |
| Claude plan | Install Claude Code and run `claude auth login` in a terminal. |
| OpenAI API | Choose **Enter an API key** in the folder. This uses API billing, not a ChatGPT plan. |
| OpenCode Go | Choose **Enter an API key** in the folder. The key comes from the OpenCode Console and needs a Go subscription. |
| OpenRouter | Choose **Sign in with OpenRouter** or **Enter an API key** in the folder. Provider charges can apply. |
| OVHcloud | Nothing. The model is remote and rate limited. Send only non-sensitive text. |

No provider environment variables are required. The selected provider
receives your prompts and chat history. Run `:Phenix model` to continue the
chat with another model. Use `:Phenix cancel` to interrupt a reply.

Use `:Phenix session select` or `:Phenix session load` in the same project
to choose a saved chat by its title (`session 1`, `session 2`, and so on) and reopen it.
The launcher stores plaintext chats in `$XDG_STATE_HOME/phenix/fbp-managed`
or `~/.local/state/phenix/fbp-managed`. Several
Neovim windows can use it at once, but each chat is open in one window at a
time. Sign-ins and keys stay in your desktop keyring, or in
private unencrypted files if there is none. After you clear or replace a
key, its chats ask for another model when you open them.

### Project files

Start Neovim in the directory you want the model to work with, choose a model
that supports tools, and ask it to read a file.

In a Git project, the model reads files without asking, except likely secrets such as
`.env`. Elsewhere it asks; see [Project files](../editor-chat/README.md#project-files).
What it reads goes to the provider and into plaintext chat history. The model can
search earlier messages in this chat. It receives the latest 12 completed turns and reviewed interruptions.
A turn goes on until the model is done or you stop it. It has no tools that write
files or run commands.

Use `:Phenix usage` to see tool counts and the last token report. A question mark means the
provider omitted a count.
