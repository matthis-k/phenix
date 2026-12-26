-- What the agents of a session do, in the list, the timeline and the status line.
local runtime = require("phenix_nvim.runtime")
local adapter = require("phenix_client.transcript").new()
local META = "io.github.matthis-k.phenix-ai/"

local known, steps, listeners = {}, {}, {}
runtime.agents = function() return known end
runtime.agent = function(id) return known[id] end
runtime.workers = function(root)
  local result = {}
  for id, agent in pairs(known) do if agent.parent == root then result[id] = agent end end
  return result
end
runtime.step = function(id) return steps[id] end
runtime.session_projection = function(id) return adapter:peek(id) end
runtime.follow_workers = function() end
runtime.on_event = function(listener)
  listeners[#listeners + 1] = listener
  return function() end
end

local agents = require("phenix_nvim.agents")
local at = 1766700000000
local function update(id, seconds, kind, fields)
  fields.sessionUpdate = kind
  assert(adapter:apply({ type = "session.updated", session_id = id, update = fields,
    time = seconds and at + seconds * 1000 }))
end
local function say(id, seconds, text, from)
  update(id, seconds, from and "user_message_chunk" or "agent_message_chunk", { content = { type = "text", text = text },
    _meta = from and from ~= "user" and { [META .. "origin"] = { session = from, name = (known[from] or {}).name or "first task" } } or nil })
end
local calls = 0
local function call(id, seconds, name, input)
  calls = calls + 1
  update(id, seconds, "tool_call", { toolCallId = "c" .. calls, title = name .. " (local)", rawInput = input })
  update(id, seconds + 1, "tool_call_update", { toolCallId = "c" .. calls, status = "completed",
    content = { { type = "content", content = { type = "text", text = "ok" } } } })
end

known.main = { state = "idle" }
known.p = { parent = "main", name = "parser", state = "running", tokens = 12345,
  published = { change = { files = { "src/a.lua", "src/b.lua" } } } }
known.t = { parent = "main", name = "tester", state = "idle", last = "complete",
  published = { change = { files = { "src/a.lua" } } } }
steps.p = { began = at, last = at, writing = false, call = { id = "x", title = "workspace-read (local)", input = "lexer.lua" } }
steps.t = { began = at, last = at + 61000, writing = true }

local function described()
  return vim.tbl_map(function(worker) return worker.name .. ": " .. worker.kind .. ", " .. worker.doing end,
    agents.workers("main"))
end
assert(vim.deep_equal(described(), { "parser: running, Read lexer.lua", "tester: done, done" }), vim.inspect(described()))
assert(agents.root("p") == "main" and agents.root("main") == "main")
assert(vim.deep_equal(agents.shared_files(agents.workers("main")), { { path = "src/a.lua", names = { "parser", "tester" } } }))

-- The status line counts who works. Who needs the user comes first in the list.
local status = require("phenix_nvim.status")
assert(status.agents() == "◌ 1 agent")
known.t.state, known.t.asking = "running", true
assert(vim.deep_equal(described(), { "tester: asks, needs permission", "parser: running, Read lexer.lua" }))
assert(status.agents() == "◌ 1 agent")
known.t.state, known.t.asking = "idle", false
steps.p.call = nil
assert(described()[1] == "parser: running, thinking")
print("Agents say what they do")

say("main", 0, "Check it", "user")
say("main", 1, "I'll start a parser and a tester.")
call("main", 2, "agent-start", { name = "parser", task = "Look at the parser" })
call("main", 3, "agent-start", { name = "tester", task = "Run the tests" })
say("p", 4, "Look at the parser", "main")
say("t", 5, "Run the tests", "main")
call("p", 10, "workspace-read", "lexer.lua")
call("t", 8, "run-command", "make test")
say("t", 12, "All pass.")
say("p", 14, "One bug.\n\nIn line 3.")
say("main", 13, "Report from agent tester:\n\nAll pass.", "t")
say("main", 15, "Report from agent parser:\n\nOne bug.\n\nIn line 3.\n\nChanges of this turn: a.lua", "p")
say("p", 20, "Are you sure?", "user")
say("main", 21, "There is one bug.")

local function shown(buffer)
  return vim.tbl_map(function(line) return vim.trim((line:gsub("^ %S+", ""):gsub("%s%s+", " "))) end,
    vim.api.nvim_buf_get_lines(buffer, 0, -1, false))
end
local float = require("phenix_nvim.timeline").open("main")
local expected = { "You ▸ Check it", "orchestrator ▸ I'll start a parser and a tester.",
  "orchestrator ▸ + parser Look at the parser ✓", "orchestrator ▸ + tester Run the tests ✓",
  "tester ▸ $ make test ✓", "parser ▸ Read lexer.lua 1 line ✓", "tester ▸ All pass.", "parser ▸ One bug.",
  -- It says more than the answer of the agent, so it is a line of its own.
  "parser ▸ One bug.", "You ▸ → parser Are you sure?", "orchestrator ▸ There is one bug." }
assert(vim.deep_equal(shown(float.buffer), expected), vim.inspect(shown(float.buffer)))
assert(vim.api.nvim_win_get_cursor(float.win)[1] == #expected, "it begins at the end")

local function press(line, key)
  vim.api.nvim_win_set_cursor(float.win, { line, 0 })
  vim.api.nvim_feedkeys(vim.keycode(key), "x", false)
end
press(8, "<CR>")
assert(vim.tbl_contains(shown(float.buffer), "In line 3."), vim.inspect(shown(float.buffer)))
press(10, "<CR>")
assert(vim.deep_equal(shown(float.buffer), expected), "it closes from inside")
press(7, "f")
assert(vim.deep_equal(shown(float.buffer), { "orchestrator ▸ + tester Run the tests ✓", "tester ▸ $ make test ✓",
  "tester ▸ All pass." }), vim.inspect(shown(float.buffer)))
assert(vim.wo[float.win].winbar:find("only tester", 1, true))
press(1, "f")
assert(#shown(float.buffer) == #expected)

-- At the end it follows the work, elsewhere it stays.
press(#expected, "l")
say("t", 30, "More.")
float.refresh()
assert(vim.api.nvim_win_get_cursor(float.win)[1] == #expected + 1)
press(2, "l")
say("t", 31, "Again.", "user")
float.refresh()
assert(vim.api.nvim_win_get_cursor(float.win)[1] == 2)
float.close()
assert(not vim.api.nvim_win_is_valid(float.win))
print("The timeline has every message once, by time")

local stopped, opened
runtime.cancel = function(id) stopped = id end
agents.open = function(id) opened = id end
require("phenix_nvim.agent_list").open("main")
local list = vim.api.nvim_get_current_buf()
local text = table.concat(vim.api.nvim_buf_get_lines(list, 0, -1, false), "\n")
assert(text:find("◌ parser  thinking .*2 files   12k tokens"), text)
assert(text:find("✓ tester  done .*1 file .* 1m"), text)
assert(text:find("! src/a.lua  changed by parser, tester", 1, true), text)
vim.api.nvim_feedkeys("x", "x", false)
assert(stopped == "p")
vim.api.nvim_feedkeys(vim.keycode("j<CR>"), "x", false)
assert(opened == "t" and not vim.api.nvim_buf_is_valid(list))
print("The list opens and stops agents")
