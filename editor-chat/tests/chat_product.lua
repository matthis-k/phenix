-- Real editor command, compose buffer, ACP executable, streamed output,
-- tool projection, and a durable replay from a fresh ACP process.
local frontend = require("phenix_nvim")
local runtime = require("phenix_nvim.runtime")
local sidebar = require("phenix_nvim.sidebar")
local compose = require("phenix_nvim.compose.buffer")
local transcript = require("phenix_nvim.transcript.model")
local function wait(label, predicate)
  assert(vim.wait(15000, predicate, 15), label .. ": " .. vim.inspect(runtime.status()))
end
-- A complete editor has already started its own agent.
frontend.disconnect()
local state_root = assert(vim.env.PHENIX_TEST_STATE)
local expected_argv = { assert(vim.env.PHENIX_TEST_AGENT), "run", "--frontend", "acp",
  "--provider", "fake", "--session-root", state_root }
frontend.setup({ command = expected_argv[1], args = vim.list_slice(expected_argv, 2) })
assert(vim.fn.executable(expected_argv[1]) == 1, "the agent must be executable")
local starts, start_job = {}, vim.fn.jobstart
vim.fn.jobstart = function(argv, opts)
  table.insert(starts, { argv = vim.deepcopy(argv), cwd = opts.cwd })
  return start_job(argv, opts)
end
assert(vim.fn.exists(":Phenix") == 2, "missing installed editor command")
vim.cmd("Phenix new")
local surface
wait("compose window not ready", function()
  surface = sidebar.current_surface()
  return surface and surface.compose
end)
local buffer = compose.ensure(surface.compose)
local first, second = "Hello from Neovim.", "A second turn."
local function projection()
  local id = surface.session_id
  local session = id and runtime.session_state().sessions[id]
  return session and transcript.rebuild(session)
end
local function seen(prompt)
  local rendered = projection()
  if not rendered then return false end
  -- The fake model speaks before and after its tool call.
  local users, tools, answers = 0, 0, {}
  for _, key in ipairs(rendered.order) do
    local node = rendered.nodes[key]
    if node.role == "user" and node.text == prompt then users = users + 1 end
    if node.role == "assistant" then
      answers[node.execution_id or key] = (answers[node.execution_id or key] or "") .. node.text
    end
    if node.kind == "tool" then tools = tools + 1 end
  end
  return users == 1 and vim.list_contains(vim.tbl_values(answers), "fake: " .. prompt .. prompt)
    and tools >= (prompt == second and 2 or 1)
end
for _, prompt in ipairs({ first, second }) do
  sidebar.focus_compose(surface)
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, { prompt })
  vim.cmd("Phenix send")
  wait("missing frontend transcript or tool output", function() return seen(prompt) end)
  wait("compose did not clear", function()
    return vim.deep_equal(vim.api.nvim_buf_get_lines(buffer, 0, -1, false), { "" })
  end)
end
local id = assert(surface.session_id)
frontend.disconnect()
local original_select = vim.ui.select
local picked = false
vim.ui.select = function(items, opts, cb)
  assert(opts.prompt == "Phenix sessions" and #items == 1 and vim.startswith(opts.format_item(items[1]), first))
  picked = true
  cb(items[1])
end
vim.cmd("Phenix session load")
wait("could not restore both turns without duplicating a user prompt", function()
  surface = sidebar.current_surface() or surface
  return picked and surface.session_id == id and seen(first) and seen(second)
end)
vim.ui.select = original_select
vim.fn.jobstart = start_job
local expected_start = { argv = expected_argv, cwd = vim.fn.getcwd() }
assert(vim.deep_equal(starts, { expected_start, expected_start }),
  "new and resume must launch only the exact command in the project: " .. vim.inspect(starts))
local journal = vim.fs.joinpath(state_root, id, "conversation.sqlite")
assert((vim.uv.fs_stat(journal) or {}).type == "file", "missing journal: " .. journal)
frontend.disconnect()
print("Editor commands, tool output, two turns and durable reload passed")
