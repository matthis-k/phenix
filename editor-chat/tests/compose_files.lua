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
assert(host.lines(0)[1] == "Fix [file 1] like [file 2] and [image 3] , not @me or [file 4] [file 5] ", host.lines(0)[1])
assert(vim.deep_equal(vim.tbl_map(function(line) return vim.trim(line) end, host.lines(host.surface().attachments_win)),
  { "[image 3] dot.png", "[file 1] src/deep/parser.lua", "[file 2] src/my notes.md", "[file 4] film.mp4",
    "[file 5] big.txt" }), vim.inspect(host.lines(host.surface().attachments_win)))

-- The content is the one at the time of sending. Large and binary files are only named.
write("src/my notes.md", "new\n")
host.press("<CR>")
host.eventually(function() return #host.prompts == 1 end)
local prompt = host.prompts[1].prompt
assert(prompt[1].text == [=[
Fix [file 1] like [file 2] and [image 3] , not @me or [file 4] [file 5]

References:
[file 1] src/deep/parser.lua:
> return 1
[file 2] src/my notes.md:
> new
[image 3] Attached image 1: dot.png
[file 4] film.mp4
[file 5] big.txt]=], prompt[1].text)
assert(#prompt == 2 and prompt[2].type == "image")
host.start(1, "Done.")
host.finish(1)
host.shows("[file 2] src/my notes.md\n[file 4] film.mp4")

-- The marker opens the file.
host.go_to("[file 2] src")
host.press("gd")
assert(vim.api.nvim_buf_get_name(0) == root .. "/src/my notes.md", vim.api.nvim_buf_get_name(0))
vim.fn.delete(root, "rf")
print("Completed paths become files")
vim.cmd("qa!")
