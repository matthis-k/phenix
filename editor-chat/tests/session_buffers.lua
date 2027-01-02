-- Several chats in one window, and sessions that other sessions started.
local source = debug.getinfo(1, "S").source:sub(2)
local host = dofile(vim.fs.joinpath(vim.fs.dirname(source), "session_host.lua"))
local sidebar = require("phenix_nvim.sidebar")
local notices = {}
vim.notify = function(message) notices[#notices + 1] = message end
local offered, choose, title
vim.ui.select = function(items, options, callback)
  offered = vim.tbl_map(options.format_item, items)
  choose, title = callback, options.phenix and options.phenix.title
end

vim.cmd("Phenix")
host.write("first task")
vim.cmd("Phenix send")
host.eventually(function() return #host.prompts == 1 end)
local windows = { host.surface().transcript_win, host.surface().compose_win }
assert(host.lines(windows[2])[1] == "", "a queueing host takes the draft at once")
host.start(1, "answer one")
host.shows("answer one")
assert(host.bar("transcript"):find("first task", 1, true), "a chat is named after its first prompt")

-- A new chat next to the running one, in the same two windows.
vim.cmd("Phenix session new")
host.eventually(function() return #host.surface().deck.chats == 2 end)
host.eventually(function() return host.surface().session_id == "s-2" end)
assert(vim.deep_equal(windows, { host.surface().transcript_win, host.surface().compose_win }))
assert(not host.transcript():find("answer one", 1, true))
assert(host.bar("transcript"):find("1 first task ◌", 1, true), host.bar("transcript"))
host.write("draft for later")

-- The hidden session goes on and says when there is something to read.
host.update("s-1", "agent_message_chunk", " and more")
host.finish(1)
host.eventually(function() return host.bar("transcript"):find("1 first task ●", 1, true) end,
  host.bar("transcript"))
host.press("H")
host.shows("answer one and more")
assert(not host.bar("transcript"):find("first task ●", 1, true), "reading a chat clears its mark")
assert(host.lines(windows[2])[1] == "")
host.press("]b")
assert(host.lines(windows[2])[1] == "draft for later", "a hidden chat keeps its draft")

-- A queued prompt shows until its turn starts.
vim.cmd("Phenix send")
host.eventually(function() return #host.prompts == 2 end)
host.start(2, "working")
host.write("and then this")
vim.cmd("Phenix send")
host.eventually(function() return #host.prompts == 3 end)
assert(host.bar("compose"):find("1 queued", 1, true), host.bar("compose"))
host.finish(2)
host.start(3)
host.eventually(function() return not host.bar("compose"):find("queued", 1, true) end)
-- A failed prompt comes back to be sent again, unless another one is begun.
host.changed("s-2", "failed")
host.fail(host.prompts[3].id, "the provider refused")
host.eventually(function() return host.lines(windows[2])[1] == "and then this" end)
assert(notices[#notices] == "the provider refused")
host.write("")

-- Workers appear below their orchestrator.
local function worker(state) return { parent = "s-1", name = "review the parser", state = state } end
host.changed("w-1", "running", worker("running"))
host.press("[b")
host.eventually(function() return host.bar("transcript"):find("1 agent running", 1, true) end,
  host.bar("transcript"))
assert(not host.bar("compose"):find("agent", 1, true), host.bar("compose"))
host.listed = { { id = "w-1", agent = worker("running") }, { id = "s-2" }, { id = "s-1" } }
vim.cmd("Phenix session select")
host.eventually(function() return offered ~= nil end)
assert(vim.deep_equal(offered, { "draft for later  ·  failed  ·  demo", "first task  ·  demo",
  "└ review the parser  ·  running" }), vim.inspect(offered))
offered = nil
choose(nil)

-- A running worker is followed without a chat: what it did before, then what it does.
host.eventually(function() return #host.loads == 1 end)
assert(host.loads[1].session == "w-1")
host.update("w-1", "agent_message_chunk", "live, and part of the replay")
host.update("w-1", "user_message_chunk", "Read the parser.",
  { replay = true, origin = { kind = "agent", session = "s-1", name = "first task" } })
host.update("w-1", "agent_message_chunk", "I found", { replay = true })
host.answer(host.loads[1].id)
host.update("w-1", "agent_message_chunk", " a bug")
host.eventually(function() return #host.surface().deck.chats == 2 end)
vim.cmd("Phenix session workers")
assert(vim.bo.filetype == "phenix-agents")
host.eventually(function() return vim.api.nvim_get_current_line():find("◌ review the parser  writing", 1, true) end)
host.press("<CR>")
host.shows("I found a bug")
assert(host.transcript():find("^From first task"), host.transcript())
assert(not host.transcript():find("part of the replay", 1, true))
assert(#host.surface().deck.chats == 3 and host.surface().session_id == "w-1")

-- Writing to it is like writing to any other session.
host.write("Also check names")
host.press("<CR>")
host.eventually(function() return #host.prompts == 4 end)
assert(host.prompts[4].session == "w-1")

-- A question of a hidden session says whose it is.
host.press("H")
host.send({ id = "ask", method = "session/request_permission", params = { sessionId = "w-1",
  toolCall = { toolCallId = "1", title = "Write a file" },
  options = { { optionId = "once", name = "Allow once", kind = "allow_once" } } } })
host.eventually(function() return title == "Permission · review the parser" end, title)
assert(host.bar("transcript"):find("3 review th.-◆"), host.bar("transcript"))
choose(nil)
host.eventually(function() return not host.bar("transcript"):find("◆", 1, true) end)

-- Closing takes a chat out of the window; opening it again loads nothing.
sidebar.cycle_chat(0, nil, 3)
vim.cmd("Phenix session close")
assert(#host.surface().deck.chats == 2)
assert(#host.cancelled == 0, "closing a chat must not stop its session")
vim.cmd("Phenix session workers")
if vim.bo.filetype ~= "phenix-agents" then
  -- The other chat has no workers; its orchestrator has.
  host.press("H")
  vim.cmd("Phenix session workers")
end
host.press("<CR>")
host.shows("I found a bug")
assert(#host.loads == 1)

-- The line that names a session leads to it.
host.go_to("From first task")
host.press("<CR>")
host.eventually(function() return host.surface().session_id == "s-1" end)

-- What the host says about a session, in the bar above its transcript.
for _, case in ipairs({
  { { state = "blocked", blocked = "sign-in" }, "× blocked: sign-in needed" },
  { { state = "blocked", blocked = "usage-limit", problem = "Too much" }, "× blocked " },
  { { state = "running", asking = true }, "◆ waiting for you" },
  { { state = "idle", last = "failed", problem = "No network" }, "× last turn failed: No network" },
  { { state = "idle", last = "complete" }, "● ready" },
}) do
  host.changed("s-1", case[1].state, case[1])
  host.eventually(function() return host.bar("transcript"):find(case[2], 1, true) end,
    case[2] .. " is not in " .. host.bar("transcript"))
  assert((host.bar("compose"):find("Usage limit reached", 1, true) ~= nil)
    == (case[1].blocked == "usage-limit"), host.bar("compose"))
end

-- A closed chat keeps its session open, unless many are open. Then it closes
-- with its workers once nothing runs, and loads when it is needed again.
local agents = require("phenix_nvim.runtime_p1")
for index = 1, 40 do host.changed("x-" .. index, "idle") end
host.changed("w-1", "running", { parent = "s-1" })
host.eventually(function() return (agents.agent("w-1") or {}).state == "running" end)
host.eventually(function() return (agents.agent("x-40") or {}).state == "idle" end)
agents.release_session("s-1")
agents.release_session("w-1")
host.changed("w-1", "idle", { parent = "s-1" })
host.eventually(function() return agents.agent("w-1").state == "idle" end)
assert(#host.closed == 0, vim.inspect(host.closed))
vim.cmd("Phenix session close")
host.eventually(function() return #host.closed == 1 end)
assert(host.closed[1] == "s-1")
host.eventually(function() return not agents.is_open("s-1") and not agents.is_open("w-1") end)
print("Session buffers swap, queue, and open sub-sessions")
vim.cmd("qa!")
