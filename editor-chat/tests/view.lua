-- Menus hold against stray keys, mappings of the user and the rest of Neovim.
local ui = require("phenix_nvim.ui.select")
local view = require("phenix_nvim.ui.view")

local function keys(text) vim.api.nvim_feedkeys(vim.keycode(text), "tx", false) end
-- The view only reads this clock.
local clock, skipped = vim.uv.now, 0
vim.uv.now = function() return clock() + skipped end
local function pause() skipped = skipped + 1000 end

local leaked = {}
local function leak(mode, lhs)
  vim.keymap.set(mode, lhs, function() leaked[#leaked + 1] = lhs end)
end
vim.g.mapleader = " "
for _, lhs in ipairs({ "<leader>px", "<leader>1", "H", "L", "gl", "gx", "]d", "<C-Left>", "<A-j>", "<F5>", "ö", "qj",
  "1x", "<Esc>x", "j", "x", "<CR>", "K", "<C-w>o" }) do leak("n", lhs) end
vim.cmd("edit one.txt | call setline(1, ['a', 'b', 'c']) | setlocal nomodified | edit two.txt")
local origin, below = vim.api.nvim_get_current_win(), vim.api.nvim_get_current_buf()

local answer, answers, menu
local function ask(items, options)
  answer, answers = nil, 0
  menu = ui.select(items, options or { prompt = "Which one?" }, function(item) answer = item; answers = answers + 1 end)
  return vim.api.nvim_get_current_win()
end
local function open() return menu.buffer ~= nil and vim.api.nvim_buf_is_valid(menu.buffer) end
local function text() return vim.api.nvim_buf_get_lines(menu.buffer, 0, -1, false) end

-- Every key on the keyboard, alone and after the ones that begin a command.
local errors = {}
local before = ask({ "one", "two", "three" })
local content = text()
local function unharmed(what)
  assert(open(), what .. " closed the menu")
  assert(vim.deep_equal(text(), content), what .. " changed the menu")
  assert(vim.api.nvim_get_current_win() == before, what .. " left the menu")
  assert(vim.api.nvim_win_get_buf(before) == menu.buffer, what .. " showed another buffer")
  assert(vim.api.nvim_get_mode().mode == "n", what .. " changed the mode to " .. vim.api.nvim_get_mode().mode)
  assert(#leaked == 0, what .. " reached the mapping " .. tostring(leaked[1]))
  assert(vim.v.errmsg == "", what .. " gave the error " .. vim.v.errmsg)
end
local LEAVES = { q = true, [":"] = true, ["/"] = true, ["?"] = true, ["1"] = true, ["2"] = true, ["3"] = true }
vim.v.errmsg = ""
for byte = 32, 126 do
  local key = string.char(byte)
  if not LEAVES[key] then
    pause()
    keys(key == "<" and "<lt>" or key)
    unharmed(key)
  end
end
for _, key in ipairs({ "<leader>px", "<leader>1", "H", "L", "gl", "gx", "]d", "<C-Left>", "<A-j>", "<F5>", "ö",
  "<C-w>o", "<C-w>q", "<C-w>1", "ZZ", "ZQ", "dd", "ciw", "\"ayy", "@q", "m1", "<C-o>", "<C-^>", "<C-]>", "<C-a>",
  "<Insert>", "R", "gi", "gv", "V1", "<Del>", "<MiddleMouse>", "<RightMouse>", "<F1>", "<Tab>", "<S-Tab>",
  "<A-x>", "<A-1>", "<A-CR>", "<C-A-x>", "<A-lt>", "<A-Bar>" }) do
  pause()
  keys(key)
  unharmed(key)
end
vim.paste({ "pasted" }, -1)
unharmed("a paste")
-- Other code cannot put a buffer in its window, and the focus comes back.
assert(not pcall(vim.cmd.buffer, below))
vim.v.errmsg = ""
vim.api.nvim_set_current_win(origin)
vim.wait(50)
unharmed("a change of the window")
pause()
keys("HLgl<CR>")
assert(open(), "what follows g at once is not an answer")
pause()
keys("<CR>")
assert(answer == "one" and answers == 1 and not open())
assert(vim.api.nvim_get_current_win() == origin and vim.api.nvim_get_current_buf() == below)
print("Stray keys and mappings of the user do nothing")

-- It ends once, however it ends.
for how, close in pairs({
  window = function() vim.api.nvim_win_close(0, true) end,
  buffer = function() vim.api.nvim_buf_delete(menu.buffer, { force = true }) end,
  quit = function() vim.cmd.quit() end,
  handle = function() menu.close(); menu.close() end,
  key = function() keys("<Esc>") end,
}) do
  ask({ "one" })
  close()
  assert(answers == 1 and answer == nil and not open(), how)
  assert(vim.api.nvim_get_current_win() == origin, how)
end

-- Numbers answer, the filter finds, and filtering takes any text.
ask({ "one", "two" })
keys("2")
assert(answer == "two")
local many = {}
for index = 1, 30 do many[index] = "item " .. index end
many[31] = "größer als 30"
ask(many)
keys("/item 2")
assert(#text() == 12, table.concat(text(), "\n"))
keys("<C-u>grö")
vim.wait(20)
assert(vim.deep_equal(text(), { " größer als 30" }), vim.inspect(text()))
keys("<BS><BS><BS>")
vim.paste({ "item 7" }, -1)
assert(vim.deep_equal(text(), { " item 7", " item 17", " item 27" }), vim.inspect(text()))
keys("<CR>")
assert(answer == "item 7" and answers == 1)
ask(many)
keys("3j<CR>")
assert(answer == "item 4", tostring(answer))

-- A question that comes by itself waits for a pause, and does not take what was typed.
answer, answers = nil, 0
keys("l")
menu = ui.select({ "allow", "deny" }, { prompt = "May it?", phenix = { sudden = true } },
  function(item) answer = item; answers = answers + 1 end)
assert(menu.buffer == nil, "it opened while somebody typed")
assert(vim.wait(2000, function() return menu.buffer ~= nil end, 10))
keys("1<CR>")
assert(answers == 0 and open(), "the first keys were not an answer")
pause()
keys("1")
assert(answer == "allow")
-- Withdrawn before it shows.
answer, answers = nil, 0
keys("l")
menu = ui.select({ "allow" }, { phenix = { sudden = true } }, function() answers = answers + 1 end)
menu.close()
vim.wait(900)
assert(menu.buffer == nil and answers == 1)

-- One question at a time: a second one would take the answer for the first. Enter refuses.
local said = {}
local function permission(name, lines)
  return ui.select({ { name = "Allow", kind = "allow_once" }, { name = "Deny", kind = "reject_once" } }, {
    format_item = function(item) return item.name end,
    phenix = { title = "Permission", text = name .. ("\nline"):rep(lines or 0), sudden = true,
      first = function(item) return item.kind == "reject_once" end },
  }, function(item) said[#said + 1] = name .. " " .. (item and item.name or "cancelled") end)
end
local one, two, three = permission("one"), permission("two"), permission("three")
assert(vim.wait(2000, function() return one.buffer ~= nil end, 10))
pause()
vim.wait(300)
assert(two.buffer == nil and three.buffer == nil, "it covered the first question")
keys("<CR>")
assert(vim.wait(2000, function() return two.buffer ~= nil or three.buffer ~= nil end, 10))
-- The user can go to a question that still waits.
local shown_one, waits = two, three
if three.buffer then shown_one, waits = three, two end
waits.focus()
assert(waits.buffer == vim.api.nvim_get_current_buf())
keys("1")
pause()
shown_one.focus()
keys("<CR>")
table.sort(said)
local allowed = waits == two and "two" or "three"
local denied = waits == two and "three" or "two"
local wanted = { "one Deny", allowed .. " Allow", denied .. " Deny" }
table.sort(wanted)
assert(vim.deep_equal(said, wanted), vim.inspect(said))

-- What does not fit cannot be allowed, until it fits.
said = {}
vim.o.lines = 12
local long = permission("long", 20)
vim.wait(2000, function() return long.buffer ~= nil end, 10)
pause()
keys("1<CR>")
assert(#said == 0 and vim.api.nvim_buf_is_valid(long.buffer))
assert(table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false)):find("too small"))
vim.o.lines = 40
vim.api.nvim_exec_autocmds("VimResized", {})
keys("1")
assert(said[1] == "long Allow", vim.inspect(said))

-- A window that closed without a word still ends.
ask({ "one" })
vim.o.eventignore = "all"
vim.api.nvim_win_close(0, true)
vim.o.eventignore = ""
ask({ "two" })
vim.api.nvim_exec_autocmds("WinEnter", {})
assert(answers == 1, "the lost one counts as cancelled")
keys("q")
print("A question ends once, filters, and waits for a pause in typing")

-- The selection follows its row, and a broken window does not stay.
local list = { "b", "c" }
local shown = view.open({ title = "List", draw = function()
  return { rows = vim.tbl_map(function(name) return { { name }, key = name } end, list) }
end })
keys("j")
table.insert(list, 1, "a")
shown.refresh()
assert(shown.selected().key == "c" and vim.api.nvim_win_get_cursor(shown.win)[1] == 3)
table.remove(list)
shown.refresh()
assert(shown.selected().key == "b")
list = {}
shown.refresh()
assert(shown.selected() == nil)
keys("j<CR>")
local notified
local notify = vim.notify
vim.notify = function(message) notified = message end
list = nil
shown.refresh()
assert(not shown.valid() and notified:find("had to close"), notified)
vim.notify = notify
assert(vim.api.nvim_get_current_win() == origin)

-- A window for reading moves and copies like any buffer, but never edits.
local lines = {}
for index = 1, 50 do lines[index] = "line " .. index end
shown = view.open({ title = "Text", reading = true, height = 10, draw = function()
  return { rows = vim.tbl_map(function(line) return { { line }, key = line } end, lines) }
end })
leaked, vim.v.errmsg = {}, ""
local function same() return vim.api.nvim_buf_line_count(shown.buffer) == 50 end
for _, key in ipairs({ "dd", "ix", "gl", "gx", "<leader>px", "p", "<C-o>", "x", "vd", "Vc", "J", "K", "cw", "R", "\"ap",
  "u", "<C-r>", ".", "]d", "<C-^>", "<Tab>", "<CR>", "<C-a>", "<F5>", "<C-w>o", "@q", "<A-x>", "v<A-d>" }) do
  keys(key)
  keys("<C-\\><C-n>")
  assert(shown.valid() and same(), key)
  assert(#leaked == 0 and vim.v.errmsg == "", key .. " " .. vim.inspect(leaked) .. vim.v.errmsg)
end
keys("ggjjyy")
assert(vim.fn.getreg('"') == "line 3\n", vim.fn.getreg('"'))
keys("/line 20<CR>")
assert(shown.selected().key == "line 20")
keys("L")
assert(#leaked == 0 and vim.api.nvim_get_current_buf() == shown.buffer)
table.insert(lines, 1, "line 0")
keys("/line 20<CR>")
shown.refresh()
assert(shown.selected().key == "line 20")
keys("q")
assert(not shown.valid())
print("The selection follows its row")
