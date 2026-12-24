local image = require("phenix_nvim.image")

local original = vim.ui.img
local calls = {}
vim.ui.img = {
  set = function(value, opts)
    table.insert(calls, { kind = "set", value = value, opts = vim.deepcopy(opts) })
    if type(value) == "number" then
      return value
    end
    return 41
  end,
  get = function(_id)
    return nil
  end,
  del = function(id)
    table.insert(calls, { kind = "del", id = id })
    return true
  end,
}

local from_bytes = assert(image.from_bytes("clipboard.png", "image/png", "clipboard-bytes"))
assert(from_bytes.name == "clipboard.png")
assert(from_bytes.mime_type == "image/png")
assert(from_bytes.bytes == "clipboard-bytes")
assert(from_bytes.path == nil)
local unsupported, unsupported_error = image.from_bytes("clipboard.bmp", "image/bmp", "bytes")
assert(unsupported == nil and unsupported_error ~= nil)

local clipboard = require("phenix_nvim.clipboard")
local temp_image = assert(clipboard.write_temp_image(from_bytes))
local temp_handle = assert(io.open(temp_image, "rb"))
assert(temp_handle:read("*a") == "clipboard-bytes")
temp_handle:close()
os.remove(temp_image)

local attachment = {
  kind = "image",
  name = "snapshot.png",
  path = "/path/is/not/read/again.png",
  mime_type = "image/png",
  bytes = "immutable-snapshot",
}

assert(image.available())
local id = assert(image.preview(attachment, { row = 2, col = 3 }))
assert(id == 41)
assert(calls[1].kind == "set")
assert(calls[1].value == attachment.bytes, "preview must use immutable attachment bytes")
assert(calls[1].opts.row == 2 and calls[1].opts.col == 3)
assert(image.update(id, { row = 5, col = 7 }))
assert(calls[2].kind == "set" and calls[2].value == id)
assert(image.close(id))
assert(calls[3].kind == "del" and calls[3].id == id)
assert(attachment.bytes == "immutable-snapshot", "renderer lifecycle must not mutate attachment bytes")

vim.ui.img = nil

-- From here on a terminal that remembers what it shows.
local shown, next_image, sent = {}, 100, 0
vim.ui.img = {
  set = function(value, opts)
    local id = value
    if type(value) == "string" then
      assert(value:sub(1, 8) == "\137PNG\r\n\26\n", "the terminal only understands PNG")
      next_image, sent = next_image + 1, sent + 1
      id = next_image
    end
    shown[id] = { row = opts.row, col = opts.col, height = opts.height }
    return id
  end,
  del = function(id) local found = shown[id] ~= nil; shown[id] = nil; return found end,
}
local function number(value)
  return string.char(0, 0, math.floor(value / 256), value % 256)
end
local function png(width, height)
  return "\137PNG\r\n\26\n" .. "\0\0\0\13IHDR" .. number(width) .. number(height) .. "\8\2\0\0\0"
end
local width, height = image.png_size(png(400, 300))
assert(width == 400 and height == 300)
assert(image.png_size("GIF89a") == nil)

local source = debug.getinfo(1, "S").source:sub(2)
local host = dofile(vim.fs.joinpath(vim.fs.dirname(source), "session_host.lua"))
local pictures = require("phenix_nvim.pictures")
local compose = require("phenix_nvim.compose.buffer")
local function only()
  pictures.refresh()
  assert(vim.tbl_count(shown) == 1, vim.inspect(shown))
  return select(2, next(shown))
end

-- In the prompt: a thumbnail below the marker, gone with it and back with undo.
vim.cmd("Phenix")
host.write("Look at")
local path = vim.fn.tempname() .. ".png"
local handle = assert(io.open(path, "wb"))
handle:write(png(400, 300))
handle:close()
vim.cmd("Phenix image " .. path)
os.remove(path)
assert(host.lines(0)[1]:find("[image 1]", 1, true))
assert(only().height == 4)
local marker = vim.fn.screenpos(0, 1, 1)
assert(only().row == marker.row + 1 and only().col > marker.col)
-- Typed changes are separate undo steps by themselves.
vim.cmd("let &undolevels = &undolevels")
vim.cmd.normal({ bang = true, args = { "dd" } })
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
assert(next(shown) == nil, "a picture must go with its marker")
vim.cmd.normal({ bang = true, args = { "u" } })
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
assert(only().height == 4)

-- Sent as an image block, and larger in the transcript.
vim.cmd("Phenix send")
host.eventually(function() return #host.prompts == 1 end)
local prompt = host.prompts[1].prompt
assert(prompt[1].text:find("[image 1]", 1, true) and #prompt == 2)
assert(prompt[2].type == "image" and prompt[2].mimeType == "image/png")
assert(vim.base64.decode(prompt[2].data) == png(400, 300))
assert(#compose.references(host.surface().compose) == 0)
host.start(1, "A picture.")
host.finish(1)
host.shows("[image 1] PNG · 1 KB\n\nAssistant\n\nA picture.")
host.eventually(function() pictures.refresh(); return next(shown) ~= nil end)
assert(only().height == 15, vim.inspect(shown))
local before = sent

-- A window above hides it; no other window may be drawn over.
local float = vim.api.nvim_open_win(vim.api.nvim_create_buf(false, true), false,
  { relative = "editor", row = only().row, col = only().col, width = 10, height = 3, zindex = 200 })
pictures.refresh()
assert(next(shown) == nil, "a picture must not cover a window above it")
vim.api.nvim_win_close(float, true)
assert(only().height == 15)

-- Scrolled out in part it shrinks, and then it goes.
local top = only().row
local win = host.surface().transcript_win
host.update("s-1", "agent_message_chunk", ("line\n"):rep(60))
host.eventually(function() return #host.lines(win) > 60 end)
host.eventually(function() pictures.refresh(); return next(shown) == nil end)
vim.api.nvim_win_call(win, function() vim.fn.winrestview({ topline = 5, topfill = 6, lnum = 5 }) end)
assert(only().height == 6 and only().row < top, vim.inspect(shown))

-- Another chat in the same window has its own pictures.
vim.cmd("Phenix session new")
host.eventually(function() return #host.surface().deck.chats == 2 end)
pictures.refresh()
assert(next(shown) == nil)
host.press("H")
assert(only().height == 6)
vim.cmd("Phenix toggle")
pictures.refresh()
assert(next(shown) == nil, "closing the window must remove its pictures")

vim.ui.img = original
print("Pictures follow their lines")
vim.cmd("qa!")
