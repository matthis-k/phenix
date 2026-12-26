-- The folder picker for managed conversations, driven with its own keys.
local source = debug.getinfo(1, "S").source:sub(2)
local tree = dofile(vim.fs.joinpath(vim.fs.dirname(source), "tree_driver.lua"))
local picker = require("phenix_nvim.managed_selection")

local function offer(provider, connection, model)
  return { anonymous = true, provider_id = provider, connection_id = connection,
    protocol_id = "responses", model_id = model }
end
local anonymous = {
  offer("claude-code", "local", "sonnet"), offer("claude-code", "local", "opus"),
  offer("unknown", "somewhere", "one"),
}
local calls, problems, held = {}, {}, nil
local client = {}
function client:credential_capabilities(cb)
  cb({ profiles = {
    { provider_id = "openai", connection_id = "chatgpt", profile_id = "p1", import = false },
    { provider_id = "openrouter", connection_id = "api", profile_id = "p2", import = true },
  } })
end
function client:list_providers(cb)
  cb({ providers = {
    { id = "openai", connections = {
      { id = "chatgpt", label = "ChatGPT plan", auth_methods = {
        { id = "browser", label = "Sign in with ChatGPT", kind = "OAuthAuthorizationCode" } } },
      { id = "api", label = "OpenAI API" } } },
    { id = "openrouter", connections = { { id = "api", label = "OpenRouter", auth_methods = {
      { id = "openrouter-sign-in", label = "Sign in with OpenRouter",
        kind = "OAuthAuthorizationCode" },
      { id = "api-key", label = "API key", kind = "ApiKey" } } } } },
    { id = "opencode-go", connections = { { id = "api", label = "OpenCode Go" } } },
    { id = "claude-code", connections = { { id = "local", label = "Claude plan" } } },
  } })
end
local readiness = {}
function client:get_provider_auth_status(provider, _, cb)
  if readiness[provider] then cb({ profiles = {}, readiness = readiness[provider] })
  else cb(nil, { message = "unknown" }) end
end
function client:get_provider_models(provider, connection, options, cb)
  calls[#calls + 1] = provider .. ":" .. (options.cursor or "first")
  if problems[provider] then cb(nil, problems[provider]) return end
  if held then held[#held + 1] = cb return end
  local function model(id, label, selectable)
    return { id = id, label = label, images = id == "m-1" and vim.NIL or false, connection_id = connection, protocol_id = "responses",
      selectable = selectable ~= false }
  end
  if not options.cursor then
    cb({ profile_id = options.profile_id, revision = 7, next_cursor = "7:1",
      models = { model("m-1", "Model One"), model("m-hidden", "Hidden", false) } })
  else
    cb({ profile_id = options.profile_id, revision = 7, models = { model("m-2", "Model Two") } })
  end
end

local result, failure, label, images, settled
local signed_in = {}
-- What is left of each account, by provider, and which ones were asked again.
local left, again = {}, {}
local function open(extra)
  result, failure, label, images, settled = nil, nil, nil, nil, 0
  picker.choose(client, vim.tbl_extend("force", {
    anonymous = anonymous,
    authenticate = function(method, cb)
      signed_in[#signed_in + 1] = method
      problems[method.provider_id] = nil
      cb({ kind = "authenticated" }, nil)
    end,
    usage = function(account, asks, cb)
      if asks then again[#again + 1] = account.profile_id or account.provider_id end
      if left[account.provider_id] then cb(left[account.provider_id]) end
    end,
  }, extra or {}), function(value, problem, name, sees)
    result, failure, label, images, settled = value, problem, name, sees, settled + 1
  end)
  assert(tree.open(), "picker must take focus")
end
local function text() return table.concat(tree.lines(), "\n") end
local function shows(needle) assert(text():find(needle, 1, true), needle .. " missing in\n" .. text()) end
local function hides(needle) assert(not text():find(needle, 1, true), needle .. " shown in\n" .. text()) end
local function origin() assert(not tree.open(), "focus must return to the editor") end

-- Folders in a stable order, unknown connections by identifier.
problems.openai = { provider_code = "AuthenticationRequired", message = "x" }
open()
assert(text():match("Ready to use.*Claude plan/.*OpenRouter/.*unknown / somewhere/.*Sign in to use.*ChatGPT plan/"),
  text())
-- The selection starts at a usable provider, and skips headings.
assert(vim.api.nvim_get_current_line():find("Claude plan", 1, true), vim.api.nvim_get_current_line())
for _ = 1, 9 do tree.press("j") end
assert(vim.api.nvim_get_current_line():find("ChatGPT", 1, true))
tree.press("k")
assert(vim.api.nvim_get_current_line():find("unknown", 1, true))
shows("not signed in")
shows("2 models")

-- Enter a folder, go back to the same row, cancel.
tree.enter("Claude plan/")
shows("sonnet")
hides("OpenRouter")
tree.press("h")
assert(vim.api.nvim_get_current_line():find("Claude plan", 1, true), "back must keep the row")
tree.press("q")
origin()
assert(settled == 1 and failure.kind == "cancelled")

-- A keyless offer is returned exactly.
open()
tree.pick("Claude plan", "opus")
origin()
assert(vim.deep_equal(result, anonymous[2]) and label == "Claude plan / opus" and settled == 1)

-- A connection that signs in elsewhere says what is missing, and what it draws
-- from. Reloading asks again.
readiness["claude-code"] = { ready = false, message = "Run `claude auth login`.",
  draws_from = vim.NIL }
open()
assert(text():match("Sign in to use.*Claude plan/"), text())
tree.enter("Claude plan/")
shows("Run `claude auth login`.")
hides("sonnet")
readiness["claude-code"] = { ready = true, message = vim.NIL,
  draws_from = "Claude Code with API key" }
tree.press("r")
shows("sonnet")
tree.press("h")
assert(text():match("Ready to use.*Claude Code with API key/.*Sign in to use"), text())
tree.press("q")
readiness = {}

-- What is left stands beside each account that reports it, and only if the
-- account can be used. Inside the folder is every limit.
local function report(remaining)
  return { reported = true, windows = {
    { label = "week", unit = "percent", limit = 100, remaining = remaining },
    { label = "5h", unit = "percent", limit = 100, remaining = 95 } } }
end
left = { ["claude-code"] = report(40), openrouter = report(0), openai = report(50) }
again = {}
open()
assert(text():match("Claude plan/ +2 models · week 40%% left"), text())
assert(text():match("OpenRouter/ +2 models · week limit reached"), text())
assert(text():match("ChatGPT plan/ +not signed in\n?"), text())
hides("50% left")
assert(#again == 0)
tree.enter("OpenRouter/")
shows("5h: 95% left")
left.openrouter = report(100)
tree.press("r")
shows("week: 100% left")
assert(vim.deep_equal(again, { "p2" }), vim.inspect(again))
tree.press("q")
left = {}

-- All pages of a catalog, without models that cannot be used. The second
-- picker reuses the first catalog; "r" reads it again.
open()
local before = #calls
tree.enter("OpenRouter/")
shows("Model Two")
hides("Hidden")
tree.press("r")
assert(#calls == before + 2, vim.inspect(calls))
tree.enter("Model Two")
assert(result.profile_id == "p2" and result.model_id == "m-2" and result.revision == 7
  and result.connection_id == "api" and not result.anonymous and images == false)

-- Signing in happens inside the folder and continues with its models.
open()
tree.enter("ChatGPT plan/")
shows("You are not signed in.")
tree.enter("Sign in with ChatGPT")
assert(signed_in[1].method_id == "browser" and signed_in[1].profile_id == nil)
shows("Model One")
tree.enter("Model One")
assert(result.provider_id == "openai" and label == "ChatGPT plan / Model One" and images == nil)

-- Problems are explained in the folder they belong to.
picker.forget(client)
for _, case in ipairs({
  { { reason = "HttpStatus", status = 403 }, "refused this account (HTTP 403)" },
  { { reason = "HttpStatus", status = 429 }, "usage limit" },
  { { reason = "Network" }, "could not be reached" },
  { { reason = "CredentialStore" }, "Unlock your keyring" },
  { { reason = "TokenRefresh" }, "could not be renewed" },
  { { message = "plain text" }, "plain text" },
}) do
  problems.openai = case[1]
  open()
  shows("not available")
  tree.enter("ChatGPT plan/")
  shows(case[2])
  shows("Sign in with ChatGPT")
  tree.press("q")
end
problems = {}

assert(picker.explain_key({ provider_id = "opencode-go", connection_id = "api" },
  { reason = "HttpStatus", status = 403 }):find("OpenCode Go refused this account (HTTP 403)", 1, true))
assert(picker.explain_key({ provider_id = "openai", connection_id = "api" },
  { provider_code = "AuthenticationRequired" }) == "OpenAI API did not accept this key.")

-- Late contents do not move the selection, and never revive a closed picker.
picker.forget(client)
held = {}
open()
shows("loading")
tree.press("j")
local line = vim.api.nvim_get_current_line()
for _, cb in ipairs(held) do cb({ profile_id = "p1", revision = 1, models = {} }) end
assert(vim.api.nvim_get_current_line():sub(1, 12) == line:sub(1, 12))
tree.press("q")
picker.forget(client)
held = {}
open()
tree.press("q")
for _, cb in ipairs(held) do cb(nil, { message = "late" }) end
assert(settled == 1)
held = nil

-- Changing a model starts in the folder of the present one and marks it.
open({ continues = true, current = anonymous[2] })
shows("✓ opus")
assert(vim.api.nvim_get_current_line():find("opus", 1, true))
hides("ChatGPT")
tree.enter("sonnet")
assert(result.model_id == "sonnet")

-- Filtering at the top searches inside folders. Escape clears it.
picker.forget(client)
open()
tree.press("/")
assert(vim.bo.filetype == "phenix-tree-filter")
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "router two" })
vim.api.nvim_exec_autocmds("TextChanged", { buffer = 0 })
local list = vim.fn.bufnr("%") - 1
for _, win in ipairs(vim.api.nvim_list_wins()) do
  local buffer = vim.api.nvim_win_get_buf(win)
  if vim.bo[buffer].filetype == "phenix-tree" then list = buffer end
end
assert(vim.deep_equal(vim.tbl_map(vim.trim, vim.api.nvim_buf_get_lines(list, 0, -1, false)),
  { "OpenRouter/Model Two   m-2" }), vim.inspect(vim.api.nvim_buf_get_lines(list, 0, -1, false)))
tree.press("<Esc>")
assert(tree.open())
shows("Claude plan/")
tree.press("/")
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "sonnet" })
vim.api.nvim_exec_autocmds("TextChanged", { buffer = 0 })
tree.press("<CR>")
origin()
assert(result.model_id == "sonnet" and settled == 1)

-- Neovim reports no text change while more keys wait, as in a paste or macro.
-- Enter and the arrows must still see what was typed.
local function keys(text)
  vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(text, true, false, true), "tx", false)
end
open()
keys("/router two<CR>")
assert(result and result.model_id == "m-2" and settled == 1, vim.inspect(result))
open()
keys("/openrouter/<Down><CR>")
assert(result and result.provider_id == "openrouter" and settled == 1, vim.inspect(result))
open()
keys("/nothing like this<CR>")
assert(not result and settled == 0, vim.inspect(result))
keys("<Esc>")
tree.press("q")

-- Closing the window in any other way is a cancellation.
open()
vim.api.nvim_win_close(0, true)
assert(settled == 1 and failure.kind == "cancelled")
print("Managed folder picker passes")
