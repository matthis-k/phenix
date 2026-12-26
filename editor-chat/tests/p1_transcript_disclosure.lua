-- How tool calls look: closed, opened and as they were sent. This is display
-- only and never changes the session.
vim.deprecate = function(name)
  error("deprecated API: " .. name)
end
local tool_view = require("phenix_nvim.transcript.tool_view")
local rows = require("phenix_nvim.transcript.rows")
local buffer = require("phenix_nvim.transcript.buffer")

local function shown(node, mode, width)
  return table.concat(vim.tbl_map(rows.line, tool_view.rows(node, mode, width or 68)), "\n")
end
local function has(text, ...)
  for _, part in ipairs({ ... }) do
    assert(text:find(part, 1, true), ("%q is missing in\n%s"):format(part, text))
  end
end
local function has_not(text, part)
  assert(not text:find(part, 1, true), ("%q must not be in\n%s"):format(part, text))
end
local function tool(name, input, output, state)
  return { id = name, kind = "tool", name = name, environment = "local", callable_id = name .. " (local)",
    state = state or "completed", input = input, output = output }
end

-- A command, also from an agent that sends the streams apart.
local streaming = tool("workspace.shell", { command = "printf hello" }, nil, "running")
streaming.output_streams = { stdout = "hello\n" .. string.char(27) .. "[2Jend", stderr = "" }
has(shown(streaming), "$ printf hello", "◌ running")
assert(not shown(streaming):find("\n"), "a closed call is one line")
has(shown(streaming, "human"), "   hello\n", "   end")
has_not(shown(streaming, "human"), string.char(27))
local function ran(exit, out, err)
  return tool("run-command", "tests", ("exit: exit status: %s\nstdout:\n%s\nstderr:\n%s"):format(exit, out, err))
end
has(shown(ran(0, "fine", "")), "$ tests", "✓")
has(shown(ran(2, "", "bad"), "human"), "✗ exit 2", "   bad")
has(shown(ran(0, "", ""), "human"), "no output")
local long = ran(0, table.concat(vim.fn.range(1, 40), "\n"), "")
has(shown(long, "human"), "\n   14\n", "… 26 more lines, 3 shows all")
has(shown(long, "protocol"), "tool: run-command  in local", "input: tests", "\n   40\n")

-- Files.
has(shown(tool("workspace-read", "a.lua", "one\ntwo\n")), "Read a.lua  2 lines")
local edit = tool("workspace-edit", { path = "a.lua", old = "one\ntwo", new = "one\n2\n3" }, "edited")
has(shown(edit), "Edit a.lua  +2  −1")
has(shown(edit, "human"), "    one\n   -two\n   +2\n   +3")
local refused = tool("workspace-edit", { path = "a.lua", old = "x", new = "y" }, "no match", "failed")
has(shown(refused, "human"), "✗ failed", "   no match")

-- A message shows in full, however long it is.
local text = "hey claude haiku" .. ("\nmore"):rep(40) .. "\nend"
local sent = tool("agent-message", { name = "haiku", text = text }, "sent")
has(shown(sent), "→ haiku  hey claude haiku")
has(shown(sent, "human"), "   hey claude haiku\n", "\n   end")

-- A tool without a view, and one whose agent does not send the input.
local plain = tool("weather", { city = "Ulm", days = 3, note = "a\nb" }, "sun")
has(shown(plain), "weather", "✓")
has(shown(plain, "human"), "city: Ulm", "days: 3", "note: \n   a\n   b", "output: sun")
has(shown(tool("weather", nil, "sun"), "human"), "input: the agent did not send it")

-- A plugin brings a view. A mistake in it hides nothing.
require("phenix_nvim").tool_view("weather", {
  summary = function(call) return { { "Weather in " .. call.input.city, "Title" } } end,
  details = function() error("cannot draw") end,
})
has(shown(plain, "human"), "Weather in Ulm", "city: Ulm", "The view of this tool failed", "cannot draw")
tool_view.register("weather", nil)
has_not(shown(plain), "Weather in")

-- Every line fits, whatever the text is.
for _, width in ipairs({ 20, 41 }) do
  for _, node in ipairs({ streaming, edit, sent, tool("weather", ("ü字"):rep(60)) }) do
    local line = shown(node, "compact", width)
    assert(vim.fn.strdisplaywidth(line) <= width, line)
  end
end

-- In the buffer: keys, colors and calls next to each other.
local first, second = streaming, edit
buffer.render_projection({ order = { first.id, second.id }, nodes = { [first.id] = first, [second.id] = second } })
local bufnr = buffer.ensure()
local win = vim.api.nvim_get_current_win()
vim.api.nvim_win_set_buf(win, bufnr)
buffer.attach_window(win)
local function lines() return vim.api.nvim_buf_get_lines(bufnr, 0, -1, false) end
assert(#lines() == 3 and lines()[3] == "", "calls that follow each other have no empty line between them")
local style = assert(vim.api.nvim_get_namespaces()["phenix-transcript-style"])
local function colored(row)
  local found = {}
  for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(bufnr, style, { row, 0 }, { row, -1 }, { details = true })) do
    local details = mark[4]
    if details.hl_group then
      found[details.hl_group] = lines()[row + 1]:sub(mark[3] + 1, details.end_col)
    elseif details.line_hl_group then
      found[details.line_hl_group] = true
    end
  end
  return found
end
assert(colored(0).PhenixToolRunning == "◌ running" and colored(0).PhenixTool)
assert(colored(1).PhenixToolCompleted == "✓" and colored(1).PhenixToolSubject == "a.lua")
vim.api.nvim_win_set_cursor(win, { 2, 0 })
assert(buffer.toggle_tool(win))
assert(vim.api.nvim_win_get_cursor(win)[1] == 2)
assert(colored(3).PhenixRemoved and colored(4).PhenixAdded)
assert(buffer.set_tool_mode(win, nil, "protocol"))
has(table.concat(lines(), "\n"), "tool: workspace-edit")
assert(buffer.toggle_tool(win))
assert(#lines() == 3)
-- A third call closes up as well.
local third = tool("workspace-list", ".", "a.lua")
buffer.remember_projection({ order = { first.id, second.id, third.id },
  nodes = { [first.id] = first, [second.id] = second, [third.id] = third } })
buffer.render_node(third)
assert(#lines() == 4 and lines()[3]:find("List .", 1, true), vim.inspect(lines()))
print("Tool calls show closed, opened and as they were sent")
