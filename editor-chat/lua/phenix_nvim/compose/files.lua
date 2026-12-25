-- Files in a prompt. `@` completes the files of the project, and a path whose
-- first folder exists completes without it. Accepting a file, also from another
-- completion of paths, turns the path into a marker such as `[file 2]`.
local M = {}

local MAX_ITEMS = 50
-- The list of a large project takes a moment, and each typed character needs it.
local LIST_AGE_MS = 5000
local MAX_LISTED = 20000
local BLINK_FILE = 17
local lists = {}

local function walk(root)
  local files = {}
  local skip = function(folder) return not vim.fs.basename(folder):find("^%.") end
  for path, kind in vim.fs.dir(root, { depth = 8, skip = skip }) do
    if kind == "file" then files[#files + 1] = path end
    if #files == MAX_LISTED then break end
  end
  return files
end

---The files below a folder, without what Git ignores.
---@param callback fun(files: string[])
local function list(root, callback)
  local known = lists[root]
  if known ~= nil and vim.uv.now() - known.time < LIST_AGE_MS then
    callback(known.files)
    return
  end
  local function done(files)
    lists[root] = { files = files, time = vim.uv.now() }
    callback(files)
  end
  local started = pcall(vim.system, { "git", "ls-files", "-z", "--cached", "--others",
    "--exclude-standard", "--deduplicate" }, { cwd = root }, vim.schedule_wrap(function(result)
    done(result.code == 0 and vim.split(result.stdout, "\0", { plain = true, trimempty = true })
      or walk(root))
  end))
  if not started then done(walk(root)) end
end

---The path that is being typed at the end of this text.
---@return integer? first byte column of the path, from 0
---@return string? path
function M.typed(before)
  local first, path = before:match("()@([^%s@]*)$")
  if first ~= nil and (first == 1 or before:sub(first - 1, first - 1):find("[%s%(]")) then
    return first, path
  end
  first, path = before:match("()([^%s@]+)$")
  local folder = path ~= nil and path:match("^([%w%._%-]+)/") or nil
  if folder ~= nil and not folder:find("^%.+$") and vim.fn.isdirectory(folder) == 1 then
    return first - 1, path
  end
  return nil
end

---@param callback fun(files: string[])
function M.find(path, callback)
  list(vim.fn.getcwd(), function(files)
    callback(path == "" and vim.list_slice(files, 1, MAX_ITEMS)
      or vim.fn.matchfuzzy(files, path, { limit = MAX_ITEMS }))
  end)
end

---For 'omnifunc'.
function M.complete(find_start, base)
  if find_start == 1 then
    local column = vim.api.nvim_win_get_cursor(0)[2]
    return M.typed(vim.api.nvim_get_current_line():sub(1, column)) or -3
  end
  local found
  M.find(base, function(files) found = files end)
  vim.wait(2000, function() return found ~= nil end, 5)
  return {
    words = vim.tbl_map(function(path) return { word = path, kind = "f" } end, found or {}),
    refresh = "always",
  }
end

---The file whose path ends this text. It may contain spaces.
---@return integer? first byte column, from 0
---@return string? path
local function accepted(before)
  for first in before:gmatch("()%S+") do
    if first == 1 or before:sub(first - 1, first - 1):find("%s") then
      local path = before:sub(first):gsub("^[%(\"']*@?", "")
      local stat = vim.uv.fs_stat(vim.fs.normalize(path))
      if stat ~= nil and stat.type == "file" then
        return #before - #path - (before:sub(-#path - 1, -#path - 1) == "@" and 1 or 0), path
      end
    end
  end
  return nil
end

local function attach(document, buffer)
  if vim.api.nvim_get_current_buf() ~= buffer then
    return
  end
  local cursor = vim.api.nvim_win_get_cursor(0)
  local first, path = accepted(vim.api.nvim_get_current_line():sub(1, cursor[2]))
  if first ~= nil then
    vim.api.nvim_buf_set_text(buffer, cursor[1] - 1, first, cursor[1] - 1, cursor[2], {})
    require("phenix_nvim.actions").attach_file(vim.fs.normalize(path), { document = document })
  end
end

-- blink.cmp is optional. Without it, `@` opens Neovim's own menu.
local blink_ready
local function use_blink()
  if blink_ready == nil then
    local loaded, blink = pcall(require, "blink.cmp")
    blink_ready = loaded and type(blink.add_source_provider) == "function"
    if blink_ready then
      blink.add_source_provider("phenix_files",
        { name = "Files", module = "phenix_nvim.compose.blink", async = true })
      blink.add_filetype_source("markdown", "phenix_files")
    end
  end
  return blink_ready
end

function M.setup(document, buffer)
  vim.b[buffer].phenix_compose = true
  vim.bo[buffer].omnifunc = "v:lua.require'phenix_nvim.compose.files'.complete"
  local group = vim.api.nvim_create_augroup("phenix-compose-files-" .. buffer, { clear = true })
  vim.api.nvim_create_autocmd("CompleteDone", {
    group = group,
    buf = buffer,
    callback = function()
      local event = vim.v.event
      if event.reason == "accept" and (event.complete_type == "omni" or event.complete_type == "files") then
        attach(document, buffer)
      end
    end,
  })
  vim.api.nvim_create_autocmd("User", {
    group = group,
    pattern = "BlinkCmpAccept",
    callback = function(args)
      if args.data.item.kind == BLINK_FILE then
        attach(document, buffer)
      end
    end,
  })
  vim.api.nvim_create_autocmd("BufWipeout", {
    group = group,
    buf = buffer,
    callback = function() vim.api.nvim_del_augroup_by_id(group) end,
  })
  if not use_blink() then
    vim.bo[buffer].completeopt = "menuone,noselect,fuzzy"
    vim.keymap.set("i", "@", function()
      vim.api.nvim_put({ "@" }, "c", false, true)
      local before = vim.api.nvim_get_current_line():sub(1, vim.api.nvim_win_get_cursor(0)[2])
      if M.typed(before) ~= nil then
        vim.api.nvim_feedkeys(vim.keycode("<C-x><C-o>"), "in", false)
      end
    end, { buf = buffer, desc = "Complete a file of the project" })
  end
end

return M
