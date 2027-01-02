-- Which keys a Phenix window hears. Everything else that could reach a mapping
-- of the user or of a plugin, or edit, ends here instead of in the window below.
local M = {}

-- Nvim's own names for keys that are not one printable character.
local NAMED = { "<Space>", "<Tab>", "<S-Tab>", "<BS>", "<Del>", "<Insert>", "<Home>", "<End>", "<PageUp>",
  "<PageDown>", "<Up>", "<Down>", "<Left>", "<Right>", "<CR>", "<Esc>", "<S-CR>", "<C-CR>", "<C-]>", "<C-^>",
  "<kEnter>", "<Undo>", "<Help>",
  "<LeftMouse>", "<LeftDrag>", "<LeftRelease>", "<2-LeftMouse>", "<3-LeftMouse>", "<4-LeftMouse>",
  "<RightMouse>", "<RightDrag>", "<RightRelease>", "<MiddleMouse>", "<MiddleDrag>", "<MiddleRelease>",
  "<S-LeftMouse>", "<C-LeftMouse>", "<A-LeftMouse>" }

-- In a window for reading: what would edit, or show another buffer.
local EDITS = vim.split("i I a A o O s S c C d D x X p P r R J K u U . & < > = ! ~ - + _ Q Z "
  .. "<Insert> <Del> <BS> <Tab> <S-Tab> <CR> <C-a> <C-x> <C-r> <C-o> <C-t> <C-]> <C-^> <C-g> "
  .. "<RightMouse> <MiddleMouse>", " ")

local SELECTION_EDITS = vim.split("c C d D s S x X r R p P J K u U ~ < > = ! I A & <Del> <BS> <C-a> <C-x> <C-g> Q", " ")

-- Neovim takes <A-j> without a mapping for <Esc> and j, which would close a window.
local function with_alt()
  local keys = {}
  for _, letter in ipairs({ "ä", "ö", "ü", "ß", "Ä", "Ö", "Ü" }) do keys[#keys + 1] = "<A-" .. letter .. ">" end
  for byte = 33, 126 do
    local key = string.char(byte)
    keys[#keys + 1] = "<A-" .. (({ ["<"] = "lt", ["|"] = "Bar", ["\\"] = "Bslash" })[key] or key) .. ">"
  end
  for letter in ("abcdefghijklmnopqrstuvwxyz"):gmatch(".") do keys[#keys + 1] = "<C-A-" .. letter .. ">" end
  local function named(key)
    for _, modifier in ipairs({ "A-", "S-A-", "C-A-" }) do keys[#keys + 1] = "<" .. modifier .. key:sub(2) end
  end
  for _, key in ipairs(NAMED) do
    if not key:find("[-]") and not key:find("Mouse") then named(key) end
  end
  for number = 1, 12 do named("<F" .. number .. ">") end
  return keys
end

local all
local function every_key()
  if all then return all end
  all = vim.deepcopy(NAMED)
  for byte = 33, 126 do all[#all + 1] = string.char(byte) end
  -- <C-l> draws the screen again and <C-z> suspends Neovim. Both are useful anywhere.
  for letter in ("abcdefghjknopqrstuvwxy"):gmatch(".") do all[#all + 1] = "<C-" .. letter .. ">" end
  for letter in ("abcdefghijklmnopqrstuvwxyz"):gmatch(".") do
    vim.list_extend(all, { "<C-S-" .. letter .. ">", "<D-" .. letter .. ">" })
  end
  for number = 1, 12 do
    vim.list_extend(all, { "<F" .. number .. ">", "<S-F" .. number .. ">", "<C-F" .. number .. ">" })
  end
  for number = 0, 9 do all[#all + 1] = "<k" .. number .. ">" end
  return vim.list_extend(all, with_alt())
end

---One spelling for each key: "<esc>" and "<Esc>" are the same.
function M.normal(key)
  return vim.fn.keytrans(vim.keycode(key == "<" and "<lt>" or key))
end

local function first_key(lhs)
  return lhs:match("^<[^<>]+>") or vim.fn.strcharpart(lhs, 0, 1)
end

local function each_key(lhs)
  local keys = {}
  while lhs ~= "" do
    keys[#keys + 1] = first_key(lhs)
    lhs = lhs:sub(#keys[#keys] + 1)
  end
  return keys
end

-- The mappings of the user and of plugins, but not their internal names.
local function global_keys(mode)
  local result = {}
  for _, map in ipairs(vim.api.nvim_get_keymap(mode)) do
    local lhs = vim.fn.keytrans(map.lhsraw or vim.keycode(map.lhs))
    local first = first_key(lhs)
    if first ~= "" and not (first:find("^<Plug>") or first:find("^<SNR>") or first:find("ScrollWheel")) then
      result[lhs] = first
    end
  end
  return result
end

---Hear every key of a menu.
---@param press fun(key: string)
function M.capture(buffer, press)
  local wanted = {}
  for _, key in ipairs(every_key()) do wanted[M.normal(key)] = true end
  for lhs, first in pairs(global_keys("n")) do
    wanted[first] = true
    -- Keys that wait already, as from a macro, reach the longest mapping, whatever
    -- <nowait> says. So each one is here, too, and means its keys one by one.
    wanted[lhs] = true
  end
  for lhs in pairs(wanted) do
    local keys = each_key(lhs)
    vim.keymap.set("n", lhs, function()
      for _, key in ipairs(keys) do press(key) end
    end, { buffer = buffer, nowait = true, silent = true })
  end
end

---Hear the named keys of a window for reading. Movement, search, selection and
---copying are Neovim's own there, whatever the user mapped them to.
---@param named string[]
---@param press fun(key: string)
function M.reading(buffer, named, press)
  local taken = {}
  for _, key in ipairs(named) do
    key = M.normal(key)
    taken[key] = true
    vim.keymap.set("n", key, function() press(key) end, { buffer = buffer, nowait = true, silent = true })
  end
  local function drop(mode, key)
    if mode == "n" and taken[key] then return end
    vim.keymap.set(mode, key, "<Nop>", { buffer = buffer, nowait = true, silent = true })
  end
  for _, key in ipairs(with_alt()) do drop("n", M.normal(key)); drop("x", M.normal(key)) end
  local edits = {}
  for _, key in ipairs(EDITS) do
    key = M.normal(key)
    edits[key] = true
    drop("n", key)
  end
  local changes = {}
  for _, key in ipairs(SELECTION_EDITS) do
    key = M.normal(key)
    changes[key] = true
    drop("x", key)
  end
  for _, mode in ipairs({ "n", "x" }) do
    local dropped = mode == "n" and edits or changes
    for lhs, first in pairs(global_keys(mode)) do
      if dropped[first] then
        drop(mode, lhs)
      elseif lhs == first and vim.fn.strchars(lhs) == 1 then
        if not (mode == "n" and taken[lhs]) then
          vim.keymap.set(mode, lhs, lhs, { buffer = buffer, silent = true })
        end
      else
        drop(mode, lhs)
      end
    end
  end
  for _, leader in ipairs({ vim.g.mapleader or "\\", vim.g.maplocalleader or "\\" }) do
    if leader ~= "" then drop("n", first_key(vim.fn.keytrans(leader))) end
  end
end

return M
