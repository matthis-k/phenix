local runtime = require("phenix_nvim.runtime")
assert(vim.env.NVIM_APPNAME == "phenix-nvim-fbp-managed")
assert(require("phenix_nvim.config").get().command:match("/bin/phenix%-fbp%-managed%-acp$"))
assert(vim.fn.exists(":Phenix") == 2, "missing editor command")
assert(vim.env.OPENROUTER_API_KEY == nil and vim.env.PHENIX_FBP_CREDENTIAL == nil)
local done, methods, problem = false, nil, nil
runtime.list_authentication_methods(function(value, err)
  methods, problem, done = value, err, true
end)
assert(vim.wait(30000, function() return done end, 20), "managed ACP operation timed out")
assert(methods and not problem, vim.inspect(problem))
assert(#methods.methods == 1)
local method = methods.methods[1]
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
local original_select = vim.ui.select
local selected = 0
vim.ui.select = function(items, opts, cb)
  assert(opts.title == "Phenix chat" and #items == 2)
  assert(items[1].anonymous == true and items[1].provider_id == "ovhcloud-anonymous")
  assert(items[1].model_id == "Olala-v1.0-mini-7A1B")
  selected = selected + 1
  cb(items[1])
end
local id = assert(await(runtime.new_session).session_id)
assert(selected == 1)
vim.ui.select = original_select
runtime.disconnect()
local listed = await(runtime.list_sessions)
assert(not listed.partial and #listed.sessions == 1 and listed.sessions[1].session_id == id)
local loaded = await(function(cb) runtime.resume_session(id, cb) end)
assert(loaded.session_id == id and runtime.active_session() == id)
runtime.disconnect()
print("Managed distribution passed account discovery, key-free session creation, listing and reload")
