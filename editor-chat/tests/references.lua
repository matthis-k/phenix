-- `[1]` in the prompt and in the transcript for something that was said.
local source = debug.getinfo(1, "S").source:sub(2)
local host = dofile(vim.fs.joinpath(vim.fs.dirname(source), "session_host.lua"))
local reference = require("phenix_nvim.reference")
local notice
vim.notify = function(message) notice = message end

-- What is written can be read back.
local text = reference.compile({ { kind = "text", text = "Why " },
  { kind = "quote", number = 3, role = "assistant", text = "one\n\ntwo" }, { kind = "text", text = " and " },
  { kind = "selection", number = 4, snapshot = "local a", source = {
    uri = vim.uri_from_fname(vim.fn.getcwd() .. "/lua/a.lua"), start_line = 1, end_line = 2 } },
  { kind = "location", number = 5, source = { uri = vim.uri_from_fname("/etc/a b:c"), line = 6 } },
  { kind = "text", text = "?\n" } })[1].text
assert(text == [[
Why [3] and [4][5]?

References:
[3] From your earlier answer:
> one
>
> two
[4] lua/a.lua:2-3:
> local a
[5] /etc/a b:c:7]], text)
local body, references = reference.parse(text)
assert(body == "Why [3] and [4][5]?")
assert(vim.deep_equal(references, {
  { number = 3, kind = "quote", role = "assistant", text = "one\n\ntwo" },
  { number = 4, kind = "selection", path = "lua/a.lua", first = 2, last = 3, text = "local a" },
  { number = 5, kind = "location", path = "/etc/a b:c", first = 7 },
}), vim.inspect(references))
-- A user's own list of references stays as it was written.
for _, own in ipairs({ "See\n\nReferences:\n[1] a\nand more", "References:\n", "\n\nReferences:" }) do
  body, references = reference.parse(own)
  assert(body == own and #references == 0, own)
end

vim.cmd("Phenix")
host.write("What are the options?")
host.press("<CR>")
host.eventually(function() return #host.prompts == 1 end)
host.start(1, "There are two:\n\n1. Keep it. It is\n   simple.\n2. Replace it.\n\nI would replace it.\n")
host.finish(1)
host.shows("I would replace it.")

local function marks()
  local buffer = vim.api.nvim_win_get_buf(host.surface().transcript_win)
  local space = vim.api.nvim_get_namespaces()["phenix-transcript-references"]
  local found = {}
  for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(buffer, space, 0, -1, { details = true })) do
    if mark[4].virt_text then
      local line = vim.api.nvim_buf_get_lines(buffer, mark[2], mark[2] + 1, false)[1]
      found[#found + 1] = line:sub(1, mark[3]) .. mark[4].virt_text[1][1]
    end
  end
  return found
end
local function marked(expected)
  host.eventually(function() return vim.deep_equal(marks(), expected) end, vim.inspect(marks()))
end

-- Enter refers to the passage under the cursor: here a list item of two lines.
host.go_to("simple.")
host.press("<CR>")
assert(vim.api.nvim_get_current_win() == host.surface().compose_win)
assert(host.lines(0)[1] == "[1] ", vim.inspect(host.lines(0)))
marked({ "   simple. [1]" })
-- A selection refers to exactly itself, across the marker that is there.
host.go_to("replace it.")
host.press("ve<CR>")
assert(host.lines(0)[1] == "[1] [2] ", vim.inspect(host.lines(0)))
marked({ "   simple. [1]", "I would replace [2]" })

-- The passage is highlighted only while the cursor is on its marker.
local function highlighted()
  local buffer = vim.api.nvim_win_get_buf(host.surface().transcript_win)
  local space = vim.api.nvim_get_namespaces()["phenix-transcript-references"]
  for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(buffer, space, 0, -1, { details = true })) do
    if mark[4].hl_group == "PhenixReference" then
      return table.concat(vim.api.nvim_buf_get_text(buffer, mark[2], mark[3], mark[4].end_row, mark[4].end_col, {}), "\n")
    end
  end
end
local function cursor(column)
  vim.api.nvim_win_set_cursor(0, { 1, column })
  vim.api.nvim_exec_autocmds("CursorMoved", { buf = 0 })
end
vim.cmd.stopinsert()
host.press("<Esc>")
cursor(#"[1] [")
host.eventually(function() return highlighted() == "replace" end, highlighted())
cursor(#"[1]")
host.eventually(function() return highlighted() == nil end, highlighted())
cursor(0)
host.eventually(function() return highlighted() == "1. Keep it. It is\n   simple." end, highlighted())
-- What the markers mean stands above the text.
assert(vim.deep_equal(host.lines(host.surface().attachments_win),
  { " [1] “1. Keep it. It is simple.”", " [2] “replace”" }))
-- `gd` goes there.
host.press("gd")
assert(vim.api.nvim_get_current_win() == host.surface().transcript_win)
assert(vim.api.nvim_get_current_line() == "1. Keep it. It is")
vim.api.nvim_set_current_win(host.surface().compose_win)

-- Deleting a marker drops the reference and undo brings it back.
local compose = require("phenix_nvim.compose.buffer")
local document = require("phenix_nvim.sidebar").current_compose()
local function numbers()
  vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
  return vim.tbl_map(function(item) return item.number end, compose.references(document))
end
host.press("0df]")
assert(vim.deep_equal(numbers(), { 2 }), vim.inspect(host.lines(0)))
marked({ "I would replace [2]" })
host.press("u")
assert(vim.deep_equal(numbers(), { 1, 2 }), vim.inspect(host.lines(0)))
marked({ "   simple. [1]", "I would replace [2]" })

host.press("Awhy?<Esc><CR>")
host.eventually(function() return #host.prompts == 2 end)
assert(host.prompts[2].prompt[1].text == [=[
[1] [2] why?

References:
[1] From your earlier answer:
> 1. Keep it. It is
>    simple.
[2] From your earlier answer:
> replace]=], host.prompts[2].prompt[1].text)
host.start(2, "Because.")
host.finish(2)
host.shows("You\n\n[1] “1. Keep it. It is simple.”\n[2] “replace”\n\n[1] [2] why?\n\nAssistant\n\nBecause.")
marked({ "   simple. [1]", "I would replace [2]" })

-- Enter on a marker leads to what it means.
host.go_to("[2] why?")
host.press("<CR>")
assert(vim.api.nvim_get_current_line() == "I would replace it.", vim.api.nvim_get_current_line())
assert(vim.api.nvim_win_get_cursor(0)[2] == #"I would ")
host.go_to("[1] “1.")
host.press("gd")
assert(vim.api.nvim_get_current_line() == "1. Keep it. It is")

-- Numbers count on through the session, also for code.
vim.cmd("wincmd t")
vim.api.nvim_buf_set_name(0, vim.fn.getcwd() .. "/some.lua")
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "a", "b", "c" })
vim.cmd("2,3Phenix reference")
assert(host.lines(0)[1] == "[3] ", vim.inspect(host.lines(0)))
vim.cmd.stopinsert()
host.press("<CR>")
host.eventually(function() return #host.prompts == 3 end)
assert(host.prompts[3].prompt[1].text == "[3]\n\nReferences:\n[3] some.lua:2-3:\n> b\n> c")
host.start(3)
host.finish(3)
host.shows("[3] some.lua:2-3")
host.go_to("[3] some.lua")
host.press("<CR>")
assert(vim.api.nvim_buf_get_name(0):find("some.lua", 1, true), vim.api.nvim_buf_get_name(0))
assert(vim.api.nvim_win_get_cursor(0)[1] == 2)
-- A new marker never lands inside of another one.
vim.cmd("2Phenix reference")
vim.cmd.stopinsert()
host.press("<Esc>")
vim.api.nvim_win_set_cursor(0, { 1, 1 })
vim.cmd("wincmd t")
vim.cmd("3Phenix reference")
assert(host.lines(0)[1]:find("^%[4%] %[5%]"), host.lines(0)[1])
assert(notice == nil, notice)
print("References point at what they name")
vim.cmd("qa!")
