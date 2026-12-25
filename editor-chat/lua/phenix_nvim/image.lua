local M = {}

local mime_types = {
  png = "image/png",
  jpg = "image/jpeg",
  jpeg = "image/jpeg",
  gif = "image/gif",
  webp = "image/webp",
}

local extensions = {
  ["image/png"] = "png",
  ["image/jpeg"] = "jpg",
  ["image/gif"] = "gif",
  ["image/webp"] = "webp",
}

function M.from_bytes(name, mime_type, bytes)
  if extensions[mime_type] == nil then
    return nil, "unsupported image MIME type: " .. tostring(mime_type)
  end
  if type(bytes) ~= "string" or bytes == "" then
    return nil, "image payload is empty"
  end
  return {
    kind = "image",
    name = name or ("clipboard." .. extensions[mime_type]),
    mime_type = mime_type,
    bytes = bytes,
  }
end

---@return string? nothing if the name is not one of a picture
function M.mime_type(path)
  local extension = path:match("%.([^.]+)$")
  return extension and mime_types[extension:lower()] or nil
end

function M.from_file(path)
  local handle, error = io.open(path, "rb")
  if handle == nil then
    return nil, error
  end
  local bytes = handle:read("*a")
  handle:close()
  local mime_type = M.mime_type(path)
  if mime_type == nil then
    return nil, "unsupported image type: " .. path
  end
  local value, decode_error = M.from_bytes(vim.fn.fnamemodify(path, ":t"), mime_type, bytes)
  if value == nil then
    return nil, decode_error
  end
  value.path = vim.fn.fnamemodify(path, ":p")
  return value
end

local function backend()
  local value = vim.ui and vim.ui.img or nil
  if type(value) ~= "table" or type(value.set) ~= "function" or type(value.del) ~= "function" then
    return nil
  end
  return value
end

function M.available()
  return backend() ~= nil
end

function M.preview(image, placement)
  local renderer = backend()
  if renderer == nil then
    return nil
  end
  local ok, id = pcall(renderer.set, image.bytes, placement or {})
  if ok and type(id) == "number" then
    return id
  end
  return nil
end

function M.update(id, placement)
  local renderer = backend()
  if renderer == nil or id == nil then
    return false
  end
  local ok = pcall(renderer.set, id, placement or {})
  return ok
end

function M.close(id)
  local renderer = backend()
  if renderer == nil or id == nil then
    return false
  end
  local ok, found = pcall(renderer.del, id)
  return ok and found ~= false
end

-- Large pictures would block the terminal while they are sent to it.
local MAX_DISPLAY_BYTES = 1024 * 1024
local MAX_DISPLAY_PIXELS = 1600
local prepared, prepared_count = {}, 0
local supported

---Whether the terminal draws pictures. Asks it once.
function M.supported()
  local renderer = backend()
  if renderer == nil then
    return false
  end
  if supported == nil then
    if type(renderer._supported) ~= "function" then
      return true
    end
    -- Without a terminal there is nobody to ask, but one may attach later.
    if #vim.api.nvim_list_uis() == 0 then
      return false
    end
    local ok, value = pcall(renderer._supported, { timeout = 300 })
    supported = ok and value == true
  end
  return supported
end

---Width and height in pixels.
function M.png_size(bytes)
  if bytes:sub(1, 8) ~= "\137PNG\r\n\26\n" or #bytes < 24 then
    return nil
  end
  local function number(at)
    local a, b, c, d = bytes:byte(at, at + 3)
    return ((a * 256 + b) * 256 + c) * 256 + d
  end
  local width, height = number(17), number(21)
  if width == 0 or height == 0 then
    return nil
  end
  return width, height
end

---The picture as a PNG of moderate size, the only format that the terminal
---gets. Calls back with nil if that needs ImageMagick and it is missing.
---@param picture { bytes: string, mime_type: string }
---@param callback fun(png?: string, width?: integer, height?: integer)
function M.to_png(picture, callback)
  local bytes = picture.bytes
  local width, height = M.png_size(bytes)
  if width ~= nil and #bytes <= MAX_DISPLAY_BYTES then
    callback(bytes, width, height)
    return
  end
  if prepared[bytes] ~= nil then
    callback(prepared[bytes], M.png_size(prepared[bytes]))
    return
  end
  local program = vim.fn.executable("magick") == 1 and "magick"
    or vim.fn.executable("convert") == 1 and "convert" or nil
  local format = extensions[picture.mime_type]
  if program == nil or format == nil then
    callback(width ~= nil and bytes or nil, width, height)
    return
  end
  vim.system({ program, format .. ":-[0]", "-auto-orient", "-resize",
    string.format("%dx%d>", MAX_DISPLAY_PIXELS, MAX_DISPLAY_PIXELS), "png:-" },
    { stdin = bytes, timeout = 10000 }, vim.schedule_wrap(function(result)
      local png = result.code == 0 and result.stdout or ""
      local png_width, png_height = M.png_size(png)
      if png_width == nil then
        callback(nil)
        return
      end
      if prepared_count >= 32 then
        prepared, prepared_count = {}, 0
      end
      prepared[bytes], prepared_count = png, prepared_count + 1
      callback(png, png_width, png_height)
    end))
end

---@param bytes integer
function M.size_label(bytes)
  if bytes < 1024 * 1024 then
    return string.format("%d KB", math.max(1, math.floor(bytes / 1024 + 0.5)))
  end
  return string.format("%.1f MB", bytes / 1024 / 1024)
end

return M
