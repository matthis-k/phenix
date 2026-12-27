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
local reported, unlocks, on_unlock = {}, {}, nil
function client:get_provider_models(provider, connection, options, cb)
  if not options.profile_id then
    if not reported[provider] then cb(nil, { kind = "unsupported" }) return end
    if options.name == "Opus 9" then
      cb(nil, { reason = "UnlistedModel", message = "Claude Code does not offer this model." })
      return
    elseif options.name then
      table.insert(reported[provider], { id = "claude-opus-5-5", label = options.name })
    end
    cb({ profile_id = vim.NIL, revision = 0, next_cursor = vim.NIL,
      unlisted_example = provider == "claude-code" and "Opus 5.5" or vim.NIL,
      models = vim.tbl_map(function(model)
        return vim.tbl_extend("error", model, { connection_id = connection,
          protocol_id = "responses", selectable = true })
      end, reported[provider]) })
    return
  end
  if options.unlock then
    unlocks[#unlocks + 1] = provider
    if on_unlock then on_unlock() end
  end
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
local function bar() return vim.api.nvim_eval_statusline(vim.wo.winbar, { winid = 0, use_winbar = true, maxwidth = 200 }).str end
local function text() return table.concat(tree.lines(), "\n") end
local function shows(needle) assert(text():find(needle, 1, true), needle .. " missing in\n" .. text()) end
local function hides(needle) assert(not text():find(needle, 1, true), needle .. " shown in\n" .. text()) end
local function origin() assert(not tree.open(), "focus must return to the editor") end

-- Folders in a stable order, unknown connections by identifier.
problems.openai = { provider_code = "AuthenticationRequired", message = "x" }
open()
assert(text():match("Authenticated .*Claude plan .*OpenRouter .*unknown / somewhere .*Supported .*ChatGPT plan "),
  text())
-- The selection starts at a usable provider, and skips headings.
assert(vim.api.nvim_get_current_line():find("Claude plan", 1, true), vim.api.nvim_get_current_line())
for _ = 1, 9 do tree.press("j") end
assert(vim.api.nvim_get_current_line():find("ChatGPT", 1, true))
tree.press("k")
assert(vim.api.nvim_get_current_line():find("unknown", 1, true))
assert(text():match("ChatGPT plan +󰖟 OAuth"), text())
shows("2 models")

-- Enter a folder, go back to the same row, cancel.
tree.enter("Claude plan")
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
assert(text():match("Supported .*Claude plan "), text())
tree.enter("Claude plan")
shows("Run `claude auth login`.")
hides("sonnet")
readiness["claude-code"] = { ready = true, message = vim.NIL,
  draws_from = "Claude Code with API key" }
tree.press("r")
shows("sonnet")
tree.press("h")
assert(text():match("Authenticated .*Claude Code with API key .*Supported"), text())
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
assert(text():match("Claude plan +2 models +▆▆▆▆▆▆▆▆ week 40%% left"), text())
assert(text():match("OpenRouter +2 models +▆▆▆▆▆▆▆▆ week limit reached"), text())
hides("50% left")
assert(#again == 0)
tree.enter("OpenRouter")
assert(bar() == " week limit reached · 5h 95% left", bar())
left.openrouter = report(100)
tree.press("r")
assert(bar() == " week 100% · 5h 95% left", bar())
assert(vim.deep_equal(again, { "p2" }), vim.inspect(again))
tree.press("q")
-- Why the list opened stays visible where the limits need its place.
open({ note = "Old is not available now." })
assert(bar() == " Old is not available now.", bar())
hides("Old is")
tree.enter("OpenRouter")
assert(bar() == " week 100% · 5h 95% left", bar())
shows("Old is not available now.")
tree.press("q")
left = {}

-- All pages of a catalog, without models that cannot be used. The second
-- picker reuses the first catalog; "r" reads it again.
open()
local before = #calls
tree.enter("OpenRouter")
shows("Model Two")
hides("Hidden")
tree.press("r")
assert(#calls == before + 2, vim.inspect(calls))
tree.enter("Model Two")
assert(result.profile_id == "p2" and result.model_id == "m-2" and result.revision == 7
  and result.connection_id == "api" and not result.anonymous and images == false)

-- Signing in happens inside the folder and continues with its models.
open()
tree.enter("ChatGPT plan")
assert(signed_in[1].method_id == "browser" and signed_in[1].profile_id == nil)
shows("Model One")
tree.enter("Model One")
assert(result.provider_id == "openai" and label == "ChatGPT plan / Model One" and images == nil)

-- Problems are explained in the folder they belong to.
picker.forget(client)
for _, case in ipairs({
  { { reason = "HttpStatus", status = 403 }, "refused this account (HTTP 403)", "account refused" },
  { { reason = "HttpStatus", status = 429 }, "usage limit", "usage limit" },
  { { reason = "Network" }, "could not be reached", "not reachable" },
  { { reason = "CredentialStore" }, "cannot be read", "saved sign-in unreadable" },
  { { reason = "TokenRefresh" }, "could not be renewed", "sign-in expired" },
  { { message = "plain text" }, "plain text", "not available" },
}) do
  problems.openai = case[1]
  open()
  assert(text():match("× ChatGPT plan +󰖟 OAuth +" .. vim.pesc(case[3])), text())
  tree.enter("ChatGPT plan")
  shows(case[2])
  shows("Sign in with ChatGPT")
  tree.press("q")
end
problems = {}

-- Enter on a locked account asks the desktop to open the keyring. That helps
-- every other account in it.
picker.forget(client)
local locked = { provider_code = "Unavailable", reason = "Locked" }
problems = { openai = locked, openrouter = locked }
open()
assert(text():match("ChatGPT plan +󰌾 saved +keyring locked, Enter unlocks"), text())
unlocks = {}
on_unlock = function() problems = {} end
tree.enter("ChatGPT plan")
assert(vim.deep_equal(unlocks, { "openai" }), vim.inspect(unlocks))
assert(text():match("Authenticated .*ChatGPT plan +2 models.*OpenRouter +2 models"), text())
hides("Supported")
tree.press("q")
on_unlock = nil

-- A provider with two ways to sign in has a row for each, and Enter starts it.
picker.forget(client)
problems = { openrouter = { provider_code = "AuthenticationRequired" } }
signed_in = {}
open({ accounts = true })
assert(text():match("OpenRouter +󰖟 OAuth.-\n.-OpenRouter +󰌆 API key"), text())
for _ = 1, 9 do tree.press("j") end
tree.press("<CR>")
assert(signed_in[1].method_id == "api-key", vim.inspect(signed_in))
-- The list of accounts stays open afterwards.
assert(text():match("Authenticated .*OpenRouter +2 models"), text())
tree.press("q")

-- A connection that reports its models shows them with their versions. One
-- chosen that way is found again.
picker.forget(client)
reported["claude-code"] = { { id = "sonnet", label = "Sonnet 5.6" }, { id = "fable", label = "Fable 5.2" } }
readiness["claude-code"] = { ready = true, message = vim.NIL, draws_from = vim.NIL }
open()
tree.pick("Claude plan", "Fable 5.2")
assert(vim.deep_equal(result, offer("claude-code", "local", "fable")) and label == "Claude plan / Fable 5.2", label)
picker.forget(client)
local renewed
picker.renew(client, anonymous, result, function(selection) renewed = selection end)
assert(vim.deep_equal(renewed, result))
picker.renew(client, {}, result, function(selection) renewed = selection end)
assert(renewed == nil)

-- An older version is not listed. The connection checks its name, and then it
-- is chosen at once and stays in the list.
picker.forget(client)
local input, prompts, typed = vim.ui.input, {}, "Opus 9"
vim.ui.input = function(options, cb) prompts[#prompts + 1] = options.prompt cb(typed) end
open()
assert(text():match("Claude plan +2 models"), text())
tree.pick("Claude plan", "Another version…")
assert(prompts[1] == "Model of Claude plan, such as Opus 5.5: ", prompts[1])
shows("Opus 9: Claude Code does not offer this model.")
assert(settled == 0)
typed = "Opus 5.5"
tree.enter("Another version…")
assert(vim.deep_equal(result, offer("claude-code", "local", "claude-opus-5-5")), vim.inspect(result))
assert(label == "Claude plan / Opus 5.5" and #prompts == 2)
open()
assert(text():match("Claude plan +3 models"), text())
tree.pick("Claude plan", "Opus 5.5")
assert(result.model_id == "claude-opus-5-5")
-- A typed name that is listed already chooses that model.
for _, name in ipairs({ "sonnet 5.6", "claude-opus-5.5" }) do
  typed, result = name, nil
  open()
  tree.pick("Claude plan", "Another version…")
  assert(result and result.model_id == (name:find("sonnet") and "sonnet" or "claude-opus-5-5"), name)
end
vim.ui.input = input
reported, readiness = {}, {}
picker.forget(client)

local bar_text = table.concat(vim.tbl_map(function(part) return part[1] end,
  require("phenix_nvim.usage").bar({ windows = {
    { label = "5h", unit = "percent", limit = 100, remaining = 63 },
    { label = "week", unit = "percent", limit = 100, remaining = 0 } } }, 0)))
assert(bar_text == "5h 63% left · week limit reached", bar_text)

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
shows("Claude plan ")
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
-- "l" opens the levels that a provider reports. Only Enter accepts.
do
  readiness["claude-code"] = { ready = true }
  reported["claude-code"] = { { id = "opus", label = "Opus 5.6", efforts = { "low", "high" } },
    { id = "haiku", label = "Haiku" } }
  picker.forget(client)
  open()
  tree.press("h")
  tree.enter("Claude plan")
  local function on(label) vim.api.nvim_win_set_cursor(0, { vim.fn.search(label, "w"), 0 }) end
  local function row() return vim.api.nvim_get_current_line() end
  on("Haiku")
  tree.press("l")
  assert(tree.open() and vim.fn.search("Opus 5.6", "wn") > 0 and not row():find("effort"), row())
  on("Opus 5.6")
  assert(row():find("effort ›", 1, true), row())
  tree.press("l")
  assert(vim.deep_equal(tree.lines(), { "   ..", " ✓ default", "   low", "   high" }), vim.inspect(tree.lines()))
  on("low")
  tree.press("l")
  assert(tree.open())
  tree.press("h")
  assert(row():find("Opus 5.6", 1, true), row())
  tree.press("l")
  on("high")
  tree.press("<CR>")
  assert(result.model_id == "opus" and result.effort == "high", vim.inspect(result))

  local function find(name)
    local got
    picker.find(client, anonymous, name, function(found) got = found end)
    return got
  end
  local got = find("claude/opus5.6 high")
  assert(#got == 1 and got[1].selection.effort == "high" and got[1].label == "Claude plan / Opus 5.6, high",
    vim.inspect(got))
  got = find("claude/opus")
  assert(#got == 1 and got[1].selection.effort == nil, vim.inspect(got))
  assert(#find("claude/opus max") == 0 and #find("claude/haiku high") == 0)

  -- What a chat starts with keeps its effort.
  local renewed
  local wanted = vim.tbl_extend("force", offer("claude-code", "local", "opus"), { effort = "high" })
  picker.renew(client, anonymous, wanted, function(value) renewed = value end)
  assert(renewed.effort == "high" and anonymous[2].effort == nil)
end

print("Managed folder picker passes")
