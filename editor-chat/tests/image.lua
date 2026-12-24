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

-- In the prompt: above its text, gone with the marker and back with undo.
vim.cmd("Phenix")
host.write("Look at")
vim.cmd.normal({ bang = true, args = { "$" } })
local function attach(name)
  local path = vim.fs.joinpath(vim.fn.tempname() .. "-dir", name)
  vim.fn.mkdir(vim.fs.dirname(path), "p")
  local handle = assert(io.open(path, "wb"))
  handle:write(png(400, 300))
  handle:close()
  vim.cmd("Phenix image " .. path)
  vim.fn.delete(vim.fs.dirname(path), "rf")
end
local function heights()
  return vim.api.nvim_win_get_height(host.surface().transcript_win),
    vim.api.nvim_win_get_height(host.surface().compose_win)
end
local function text_rows()
  local info = vim.fn.getwininfo(host.surface().compose_win)[1]
  return info.height
end
local transcript_rows, room = heights(), text_rows()
attach("a.png")
assert(host.lines(0)[1]:find("[image 1]", 1, true))
local above = assert(host.surface().attachments_win)
assert(host.lines(above)[1]:find("^ %[image 1%] a%.png"), host.lines(above)[1])
assert(only().height == 4)
local function top_of(win) return vim.api.nvim_win_get_position(win)[1] end
assert(only().row > top_of(above) and only().row + 3 <= top_of(host.surface().compose_win))
assert(heights() == transcript_rows - 5, "the transcript gives the rows for a picture")
assert(text_rows() >= room - 1, "a picture must not take the room for the text")

-- A second one goes to the right of the first, and both titles stay readable.
attach("a-picture-with-quite-a-long-name.png")
pictures.refresh()
assert(vim.tbl_count(shown) == 2, vim.inspect(shown))
local places = vim.tbl_values(shown)
table.sort(places, function(left, right) return left.col < right.col end)
assert(places[1].row == places[2].row and places[2].col >= places[1].col + 11, vim.inspect(places))
assert(places[2].col == vim.api.nvim_win_get_position(above)[2]
  + host.lines(above)[1]:find("[image 2]", 1, true), vim.inspect(places))
assert(heights() == transcript_rows - 5)
host.press("u")
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
only()
-- Typed changes are separate undo steps by themselves.
vim.cmd("let &undolevels = &undolevels")
vim.cmd.normal({ bang = true, args = { "dd" } })
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
assert(next(shown) == nil, "a picture must go with its marker")
assert(host.surface().attachments_win == nil and heights() == transcript_rows)
vim.cmd.normal({ bang = true, args = { "u" } })
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
assert(only().height == 4)

-- Sent as an image block, and larger in the transcript.
vim.cmd("Phenix send")
host.eventually(function() return #host.prompts == 1 end)
local prompt = host.prompts[1].prompt
assert(prompt[1].text == "Look at [image 1]\n\nReferences:\n[image 1] Attached image 1: a.png" and #prompt == 2,
  prompt[1].text)
assert(prompt[2].type == "image" and prompt[2].mimeType == "image/png")
assert(vim.base64.decode(prompt[2].data) == png(400, 300))
assert(#compose.references(host.surface().compose) == 0)
host.start(1, "A picture.")
host.finish(1)
host.shows("You\n\n[image 1] a.png\n\nLook at [image 1]\n\nAssistant\n\nA picture.")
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
vim.api.nvim_win_call(win, function() vim.fn.winrestview({ topline = 4, topfill = 6, lnum = 4 }) end)
vim.api.nvim_exec_autocmds("WinScrolled", { pattern = tostring(win) })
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

-- The prompt grows with its text, up to a third of the window, and shrinks after sending.
vim.cmd("Phenix toggle")
local low, small = heights()
host.write(("line\n"):rep(9) .. "end")
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
local transcript_now, now = heights()
assert(text_rows() >= 10 and transcript_now + now == low + small, vim.inspect({ transcript_now, now, low, small }))
assert(vim.fn.getwininfo(host.surface().compose_win)[1].topline == 1)
host.write(("line\n"):rep(99) .. "end")
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
local most = math.floor(vim.api.nvim_win_get_height(host.surface().host_win) / 3)
assert(text_rows() >= most and text_rows() <= most + 2, text_rows())
attach("a.png")
assert(text_rows() >= most and vim.api.nvim_win_get_height(host.surface().transcript_win) >= 3)
host.write("")
vim.api.nvim_exec_autocmds("TextChanged", { buf = 0 })
transcript_now, now = heights()
assert(transcript_now == low and now == small)

vim.ui.img = original
print("Pictures follow their lines")
vim.cmd("qa!")
