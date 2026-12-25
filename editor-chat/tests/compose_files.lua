-- A completed path in the prompt becomes a file that is sent along.
local source = debug.getinfo(1, "S").source:sub(2)
local host = dofile(vim.fs.joinpath(vim.fs.dirname(source), "session_host.lua"))
local files = require("phenix_nvim.compose.files")
local compose = require("phenix_nvim.compose.buffer")

local root = vim.fn.tempname()
vim.fn.mkdir(root .. "/src/deep", "p")
root = assert(vim.uv.fs_realpath(root))
local function write(name, bytes)
  local file = assert(io.open(root .. "/" .. name, "wb"))
  file:write(bytes)
  file:close()
end
write("src/deep/parser.lua", "return 1\n")
write("src/my notes.md", "old\n")
write("film.mp4", "\0\1")
write("big.txt", ("x"):rep(40000))
write("dot.png", vim.base64.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="))
vim.fn.chdir(root)

-- What counts as a path that is being typed.
assert(vim.deep_equal({ files.typed("see @pa") }, { 5, "pa" }))
assert(vim.deep_equal({ files.typed("@") }, { 1, "" }))
assert(vim.deep_equal({ files.typed("see src/pa") }, { 4, "src/pa" }))
for _, text in ipairs({ "me@home", "and/or", "./src/a", "/etc/x", "word" }) do
  assert(files.typed(text) == nil, text)
end

vim.cmd("Phenix")
-- `@` opens the menu where nothing completes by itself.
-- `@` opens the menu where nothing completes by itself.
host.press("iFix @parser<C-n><C-y>like @notes<C-n><C-y>and @dot<C-n><C-y>, not @me or @film<C-n><C-y>@big<C-n><C-y><Esc>")
assert(host.lines(0)[1] == "Fix [1] like [2] and [3] , not @me or [4] [5] ", host.lines(0)[1])
assert(vim.deep_equal(vim.tbl_map(function(line) return vim.trim(line) end, host.lines(host.surface().attachments_win)),
  { "[3] dot.png", "[1] src/deep/parser.lua", "[2] src/my notes.md", "[4] film.mp4",
    "[5] big.txt" }), vim.inspect(host.lines(host.surface().attachments_win)))

-- What is attached has a window of its own, where items can be deleted.
local surface = host.surface()
local function text() return host.lines(surface.compose_win)[1] end
local whole = text()
host.press("<C-w>k")
assert(vim.api.nvim_get_current_win() == surface.attachments_win)
host.press("jdd")
assert(text() == "Fix like [2] and [3] , not @me or [4] [5] ", text())
host.press("Vjd")
assert(text() == "Fix like and [3] , not @me or [5] ", text())
host.press("uu")
assert(text() == whole, text())
host.press("<C-w>k")
assert(vim.api.nvim_get_current_win() == surface.transcript_win)
host.press("<C-w>j")

-- It moves with the prompt, and it goes with the last item.
local function below()
  local upper = vim.api.nvim_win_get_position(surface.attachments_win)
  local lower = vim.api.nvim_win_get_position(surface.compose_win)
  return upper[2] == lower[2] and lower[1] - upper[1] - vim.api.nvim_win_get_height(surface.attachments_win)
end
local gap = below()
assert(gap == 0 or gap == 1, tostring(gap))
for _, key in ipairs({ "H", "J", "T" }) do
  host.press("<C-w>" .. key)
  surface = host.surface()
  host.eventually(function() return surface.attachments_win ~= nil and below() == gap end)
end
vim.api.nvim_set_current_win(surface.attachments_win)
host.press("ggVGd")
assert(surface.attachments_win == nil and vim.api.nvim_get_current_win() == surface.compose_win)
host.press("u")
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
assert(text() == whole and surface.attachments_win ~= nil, text())

-- The content is the one at the time of sending. Large and binary files are only named.
write("src/my notes.md", "new\n")
host.press("<CR>")
host.eventually(function() return #host.prompts == 1 end)
local prompt = host.prompts[1].prompt
assert(prompt[1].text == [=[
Fix [1] like [2] and [3] , not @me or [4] [5]

References:
[1] src/deep/parser.lua:
> return 1
[2] src/my notes.md:
> new
[3] Attached image 1: dot.png
[4] film.mp4
[5] big.txt]=], prompt[1].text)
assert(#prompt == 2 and prompt[2].type == "image")
host.start(1, "Done.")
host.finish(1)
host.shows("[2] src/my notes.md\n[4] film.mp4")

-- The marker opens the file.
host.go_to("[2] src")
host.press("gd")
assert(vim.api.nvim_buf_get_name(0) == root .. "/src/my notes.md", vim.api.nvim_buf_get_name(0))
vim.fn.delete(root, "rf")
print("Completed paths become files")
vim.cmd("qa!")
