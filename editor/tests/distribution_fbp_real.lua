-- Exercise the exact packaged real ACP startup and session creation without
-- network inference in the deterministic Nix sandbox.
local config = require("phenix_nvim.config").get()
local runtime = require("phenix_nvim.runtime")
assert(vim.env.NVIM_APPNAME == "phenix-nvim-fbp")
assert(config.command:match("/bin/phenix%-fbp%-acp$"), "wrong installed real launcher")
assert(vim.fn.exists(":Phenix") == 2, "missing editor command")
assert(vim.wait(30000, function() return runtime.status().connection == "ready" end, 20),
  "real ACP startup failed: " .. vim.inspect(runtime.status()))
local result, problem
runtime.new_session(function(value, err) result, problem = value, err end)
assert(vim.wait(30000, function() return result or problem end, 20), "ACP session timeout")
assert(result and not problem, vim.inspect(problem))
local journal = vim.fs.joinpath(assert(vim.env.PHENIX_FBP_STATE),
  assert(result.session_id), "conversation.sqlite")
assert((vim.uv.fs_stat(journal) or {}).type == "file", "missing real session journal")
runtime.disconnect()
print("Real FBP distribution: exact ACP launcher and durable session passed")
