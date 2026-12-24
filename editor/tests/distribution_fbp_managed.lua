local runtime = require("phenix_nvim.runtime")
local advanced = vim.env.NVIM_APPNAME == "phenix-nvim-fbp-advanced"
assert(advanced or vim.env.NVIM_APPNAME == "phenix-nvim-fbp-managed")
local profile = advanced and "advanced" or "managed"
assert(require("phenix_nvim.config").get().command:match("/bin/phenix%-fbp%-" .. profile .. "%-acp$"))
assert(vim.fn.exists(":Phenix") == 2, "missing editor command")
assert(vim.env.OPENROUTER_API_KEY == nil and vim.env.PHENIX_FBP_CREDENTIAL == nil)
local done, methods, problem = false, nil, nil
runtime.list_authentication_methods(function(value, err)
  methods, problem, done = value, err, true
end)
assert(vim.wait(30000, function() return done end, 20), "managed ACP operation timed out")
assert(methods and not problem, vim.inspect(problem))
local by_connection, issuing = {}, {}
for _, entry in ipairs(methods.methods) do
  local key = entry.provider_id .. "/" .. entry.connection_id
  -- OpenRouter's browser sign-in issues a key for the same account.
  local found = entry.method_id == "openrouter-sign-in" and issuing or by_connection
  assert(not found[key], "ambiguous managed grant")
  found[key] = entry
end
local method = assert(by_connection["openrouter/api"])
local api = assert(by_connection["openai/api"])
local browser = assert(by_connection["openai/chatgpt"])
assert(api.can_import and not api.can_bind_environment and api.profile_id ~= method.profile_id)
assert(browser.kind == "OAuthAuthorizationCode" and browser.method_id == "chatgpt-sign-in")
assert(not browser.can_import and not browser.can_bind_environment and not browser.authenticated)
assert(browser.profiles[1].id ~= api.profile_id)
assert(assert(issuing["openrouter/api"]).kind == "OAuthAuthorizationCode")
assert(assert(by_connection["opencode-go/api"]).can_import)
assert(assert(by_connection["anthropic/api"]).can_import)
assert(method.provider_id == "openrouter" and method.can_import == true)
assert(method.can_bind_environment == false and method.authenticated == false)
local root = vim.fs.joinpath(vim.env.XDG_STATE_HOME, "phenix", "fbp-managed")
assert(table.concat(vim.fn.readfile(vim.fs.joinpath(root, ".accounts", "openrouter.api.uuid")), "")
  == method.profile_id)
local function await(invoke)
  local completed, result, failure = false, nil, nil
  invoke(function(value, err) result, failure, completed = value, err, true end)
  assert(vim.wait(30000, function() return completed end, 15), "ACP request timed out")
  assert(result and not failure, vim.inspect(failure))
  return result
end
local caps = await(runtime.capabilities)
assert(caps.session_operations.list and caps.session_operations.load)
assert(caps.management.managed_session_selection)
if advanced then
  assert(caps.harness == "advanced")
  local preset = caps.management.advanced
  assert(preset.approval == "once" and preset.environment == "project" and preset.context_turns == 12)
  assert(vim.deep_equal(preset.tools, { "history-search", "workspace-list", "workspace-read" }))
else
  assert(caps.management.advanced == nil and caps.harness == nil)
end
-- Choose with the picker's own keys: enter the folder, then its only model.
local function enter(label)
  local row
  assert(vim.wait(5000, function()
    if vim.bo.filetype ~= "phenix-tree" then return false end
    for index, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
      if vim.startswith(vim.trim(line), label) then row = index return true end
    end
  end, 15), "picker does not offer " .. label)
  vim.api.nvim_win_set_cursor(0, { row, 0 })
  vim.fn.maparg("<CR>", "n", false, true).callback()
end
local id = assert(await(function(cb)
  runtime.new_session(cb)
  enter("OVHcloud/")
  enter("Olala-v1.0-mini-7A1B")
end).session_id)
runtime.disconnect()
local listed = await(runtime.list_sessions)
assert(not listed.partial and #listed.sessions == 1 and listed.sessions[1].session_id == id)
local loaded = await(function(cb) runtime.resume_session(id, cb) end)
assert(loaded.session_id == id and runtime.active_session() == id)
runtime.disconnect()
print(profile .. " distribution passed account discovery, key-free session creation, listing and reload")
