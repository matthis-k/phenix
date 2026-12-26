-- ACP notifications must feed the existing rich transcript model unchanged.
local adapter = require("phenix_client.transcript").new()
local model = require("phenix_nvim.transcript.model")
local function update(id, kind, fields)
  fields.sessionUpdate = kind
  assert(adapter:apply({ type = "session.updated", session_id = id, update = fields }))
end
update("s1", "user_message_chunk", {
  messageId = "run-1:user",
  content = { type = "text", text = "hello" },
})
update("s1", "tool_call", {
  toolCallId = "call-1", title = "echo", status = "pending",
})
update("s1", "tool_call_update", {
  toolCallId = "call-1", status = "completed",
  content = { { type = "content", content = { type = "text", text = "HELLO" } } },
})
update("s1", "agent_message_chunk", {
  messageId = "run-1",
  content = { type = "text", text = "mock:" },
})
update("s1", "agent_message_chunk", {
  messageId = "run-1",
  content = { type = "text", text = "HELLO" },
})
local snapshot = adapter:session("s1")
assert(snapshot.session.session_id == "s1")
assert(snapshot.through_sequence == #snapshot.updates)
local projection, err = model.rebuild(snapshot)
assert(projection and not err, tostring(err))
local nodes = {}
for _, key in ipairs(projection.order) do
  nodes[#nodes + 1] = projection.nodes[key]
end
assert(nodes[1].kind == "message" and nodes[1].role == "user")
assert(nodes[1].text == "hello")
local has_tool, assistant = false, nil
for _, node in ipairs(nodes) do
  if node.kind == "tool" then
    assert(node.call_id == "call-1" and node.state == "completed")
    has_tool = true
  elseif node.kind == "message" and node.role == "assistant" then
    assistant = node
  end
end
assert(has_tool)
assert(assistant and assistant.text == "mock:HELLO")

-- Text before, between and after tool calls stays where it was written. A saved
-- session replays the same updates, so this holds for both.
local function said(id, words)
  update(id, "agent_message_chunk", { messageId = "run-1", content = { type = "text", text = words } })
end
local function called(id, call)
  update(id, "tool_call", { toolCallId = call, title = call, status = "pending" })
  update(id, "tool_call_update", { toolCallId = call, status = "completed", content = {} })
end
update("order", "user_message_chunk", { messageId = "run-1:user", content = { type = "text", text = "fix it" } })
said("order", "First I ")
said("order", "look.\n\n")
called("order", "read")
called("order", "edit")
said("order", "\n\n")
said("order", "Now the\n")
said("order", "tests.")
called("order", "test")
said("order", "All pass.")
local buffer = require("phenix_nvim.transcript.buffer")
buffer.render_projection(assert(model.rebuild(adapter:session("order"))), "order")
local shown = {}
for _, line in ipairs(vim.api.nvim_buf_get_lines(buffer.ensure("order"), 0, -1, false)) do
  if line ~= "" then shown[#shown + 1] = line:match("^ ▸ (%S+)") or line end
end
assert(vim.deep_equal(shown, { "You", "fix it", "Assistant", "First I look.", "read", "edit",
  "Now the", "tests.", "test", "All pass." }), vim.inspect(shown))
update("s2", "user_message_chunk", {
  messageId = "run-1:user",
  content = { type = "text", text = "separate" },
})
assert(adapter:session("s1").through_sequence == 5)
assert(adapter:session("s2").through_sequence == 1)
local snapshot2 = adapter:session("s2")
assert(model.rebuild(snapshot2) ~= nil)
assert(not adapter:apply({ type = "session.updated", session_id = "s1",
  update = { sessionUpdate = "unknown", content = {type = "text", text="x"} } }))
assert(adapter:session("s1").through_sequence == 5)
for _, value in ipairs({ "one", "two" }) do
  update("standard-acp", "user_message_chunk", { content = { type = "text", text = value } })
  update("standard-acp", "agent_message_chunk", { content = { type = "text", text = "answer " } })
  update("standard-acp", "agent_message_chunk", { content = { type = "text", text = value } })
end
local standard = assert(model.rebuild(adapter:session("standard-acp")))
local hydrated = {}
for _, key in ipairs(standard.order) do
  local node = standard.nodes[key]
  hydrated[#hydrated + 1] = { node.role, node.text }
end
assert(vim.deep_equal(hydrated, {
  { "user", "one" }, { "assistant", "answer one" },
  { "user", "two" }, { "assistant", "answer two" },
}), vim.inspect(hydrated))
print("P1 ACP notifications project into existing rich transcript model")

-- Only the unmatched admission echo can be replaced. A later turn and its
-- assistant text must stay intact across a failed attempt and cold replay.
local function chunk(kind, value, meta)
  update("retry", kind .. "_message_chunk", { content = { type = "text", text = value }, _meta = meta })
end
assert(not adapter:interrupt("retry", 0, "missing"))
chunk("user", "greet")
local live = assert(model.rebuild(adapter:session("retry")))
assert(adapter:interrupt("retry", 0, "Turn failed."))
assert(model.sync(live, adapter:session("retry")))
assert(#live.order == 1 and live.nodes[live.order[1]].kind == "diagnostic")
chunk("user", "greet")
chunk("agent", "answer")
chunk("agent", "Interrupted turn 0\nPrompt: greet", { ["io.github.matthis-k.phenix-ai/recovery"] = true })
assert(model.sync(live, adapter:session("retry")))
assert(#live.order == 4 and live.nodes[live.order[2]].role == "user")
assert(live.nodes[live.order[3]].text == "answer")
assert(live.nodes[live.order[4]].kind == "diagnostic")
local before = adapter:sequence("retry")
chunk("user", "again")
chunk("agent", "partial")
assert(adapter:interrupt("retry", before, "Turn cancelled."))
local rebuilt = assert(model.rebuild(adapter:session("retry")))
assert(#rebuilt.order == 7 and rebuilt.nodes[rebuilt.order[6]].text == "partial")
assert(rebuilt.nodes[rebuilt.order[7]].message == "Turn cancelled.")
local buffer = require("phenix_nvim.transcript.buffer")
buffer.render_projection(rebuilt)
local lines = vim.api.nvim_buf_get_lines(buffer.ensure(), 0, -1, false)
assert(vim.tbl_contains(lines, "Prompt: greet") and vim.tbl_contains(lines, "answer"))
print("Interrupted attempts stay separate from completed and partial answers")

-- What a session tells its agents and hears from them stands where it was said,
-- as a line that opens. The chat of an agent shows the same messages in full.
local ORIGIN = "io.github.matthis-k.phenix-ai/origin"
local function agent_call(id, call, name, input)
  update(id, "tool_call", { toolCallId = call, title = name .. " (local)", status = "pending", rawInput = input })
  update(id, "tool_call_update", { toolCallId = call, status = "completed",
    content = { { type = "content", content = { type = "text", text = "sent" } } } })
end
local function message(id, value, from)
  update(id, "user_message_chunk", { content = { type = "text", text = value },
    _meta = from and { [ORIGIN] = { kind = "agent", session = "id-" .. from, name = from } } })
end
message("lead", "Let them talk")
said("lead", "I start two.")
agent_call("lead", "1", "agent-start", { name = "haiku", task = "Say hello" })
agent_call("lead", "2", "agent-start", { name = "deepseek", task = "Say hello" })
message("lead", "Report from agent haiku:\n\nHello *there*", "haiku")
agent_call("lead", "3", "agent-message", { name = "deepseek", text = "hey deepseek\n\nHaiku says hello" })
said("lead", "I passed it on.")
agent_call("lead", "4", "agent-stop", { name = "haiku" })
message("lead", "Thanks")
agent_call("lead", "5", "agent-message", { name = "haiku", text = "bye" })
-- Not one of its agents, so it belongs to the conversation.
message("lead", "Look at this", "someone")

local lead = assert(model.rebuild(adapter:session("lead")))
buffer.render_projection(lead, "lead")
local win = vim.api.nvim_get_current_win()
vim.api.nvim_win_set_buf(win, buffer.ensure("lead"))
buffer.attach_window("lead", win)
local function text() return vim.api.nvim_buf_get_lines(buffer.ensure("lead"), 0, -1, false) end
local function filled()
  return vim.tbl_filter(function(line) return line ~= "" end, vim.tbl_map(function(line)
    return (line:gsub("%s%s+", "  "))
  end, text()))
end
local function shows(expected)
  assert(vim.deep_equal(filled(), expected), vim.inspect(filled()))
end
shows({ "You", "Let them talk", "Assistant", "I start two.",
  " ▸ + haiku  Say hello", " ▸ + deepseek  Say hello", " ▸ haiku  Hello *there*",
  " ▸ → deepseek  hey deepseek", "I passed it on.", " ▸ ■ haiku  stopped",
  "You", "Thanks", " ▸ → haiku  bye", "From someone", "Look at this" })

local function on(value)
  for row, line in ipairs(text()) do
    if line:find(value, 1, true) then
      vim.api.nvim_win_set_cursor(win, { row, 0 })
      return line
    end
  end
  error("not shown: " .. value .. "\n" .. table.concat(text(), "\n"))
end
buffer.set_agents("lead", {
  ["id-haiku"] = { name = "haiku", state = "running", parent = "lead", model = "claude/haiku" },
  ["id-deepseek"] = { name = "deepseek", state = "idle", parent = "lead" },
})
-- Each agent has a color of its own, the same in every line.
local style = vim.api.nvim_get_namespaces()["phenix-transcript-style"]
local function color(line, name)
  on(line)
  local row = vim.api.nvim_win_get_cursor(win)[1] - 1
  for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(0, style, { row, 0 }, { row, -1 }, { details = true })) do
    if vim.api.nvim_get_current_line():sub(mark[3] + 1, mark[4].end_col) == name then return mark[4].hl_group end
  end
end
assert(color("+ haiku", "haiku") == "PhenixAgent1" and color("▸ haiku  Hello", "haiku") == "PhenixAgent1")
assert(color("→ deepseek", "deepseek") == "PhenixAgent2")

on("▸ haiku  Hello")
assert(buffer.agent_under_cursor(win) == "id-haiku")
on("→ deepseek  hey deepseek")
assert(buffer.agent_under_cursor(win) == "id-deepseek")
assert(buffer.toggle_tool(win))
assert(vim.api.nvim_get_current_line():find("→ deepseek", 1, true), "the cursor stays on what was opened")
on("   Haiku says hello")
assert(buffer.toggle_tool(win), "it closes from inside, too")
assert(vim.api.nvim_get_current_line():find("→ deepseek", 1, true))
assert(not table.concat(text(), "\n"):find("Haiku says hello", 1, true))
on("■ haiku  stopped")
assert(buffer.set_tool_mode(win, nil, "protocol"))
on("tool: agent-stop  in local")
on("I passed it on.")
assert(buffer.agent_under_cursor(win) == nil)

-- While an agent works, a status stands below. It is not text of the chat.
local function status()
  local namespace = vim.api.nvim_get_namespaces()["phenix-transcript-queue"]
  local mark = vim.api.nvim_buf_get_extmarks(0, namespace, 0, -1, { details = true })[1]
  local parts = {}
  for _, chunk in ipairs(mark and mark[4].virt_lines[1] or {}) do parts[#parts + 1] = chunk[1] end
  return table.concat(parts)
end
assert(status() == " 2 subagents   ◌ haiku working   ● deepseek", status())
buffer.set_agents("lead", { ["id-haiku"] = { name = "haiku", state = "idle", parent = "lead" } })
assert(status() == "", "nothing works, so nothing is said")
print("Agents take part in the conversation, one line for each message")
