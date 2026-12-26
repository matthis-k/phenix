-- A missing executable first, then the real agent in the same Neovim process.
local binary = assert(vim.env.PHENIX_TEST_AGENT)
local frontend = require("phenix_nvim")
local runtime = require("phenix_nvim.runtime")

frontend.setup({
  command = "/nonexistent/phenix-agent",
  auto_connect = false,
})
local failed_connections, failed_requests = 0, 0
local startup_error, pending_error
frontend.connect(function(_, err)
  failed_connections = failed_connections + 1
  startup_error = err
end)
frontend.new_session(function(_, err)
  failed_requests = failed_requests + 1
  pending_error = err
end)
assert(vim.wait(10000, function()
  return failed_connections == 1 and failed_requests == 1
end, 15), "missing executable did not settle both callbacks")
assert(startup_error and startup_error.kind == "transport", vim.inspect(startup_error))
assert(pending_error and pending_error.kind == "transport", vim.inspect(pending_error))
assert(runtime.status().connection == "failed")

-- Retrying is explicitly authorized by the editor; no legacy fallback or
-- hidden reconnect. Both callbacks belong to the replacement generation.
frontend.setup({ command = binary, auto_connect = false, args = {
  "run", "--frontend", "acp", "--provider", "fake", "--ephemeral",
} })
local retried_connections, retried_requests = 0, 0
local retry_error, session_error, created
frontend.connect(function(value, err)
  retried_connections = retried_connections + 1
  retry_error = err
  assert(value ~= nil or err ~= nil)
end)
frontend.new_session(function(value, err)
  retried_requests = retried_requests + 1
  session_error, created = err, value
end)
assert(vim.wait(30000, function()
  return retried_connections > 0 and retried_requests > 0
end, 15), "The retry did not settle both callbacks")
assert(retried_connections == 1 and retried_requests == 1,
  "Retry callbacks must settle exactly once")
assert(not retry_error and not session_error, vim.inspect(retry_error or session_error))
assert(created and type(created.session_id) == "string" and created.session_id ~= "")
assert(runtime.status().connection == "ready")
assert(runtime.active_session() == created.session_id)
assert(failed_connections == 1 and failed_requests == 1,
  "old failed-generation callbacks were resurrected after reconnect")
frontend.disconnect()
print("Failed start and explicit retry passed")
