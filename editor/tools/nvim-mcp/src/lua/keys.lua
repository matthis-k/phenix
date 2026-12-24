-- Described mappings that work here and now. Those of the buffer come first.
local mode = vim.api.nvim_get_mode().mode:sub(1, 1)
mode = ({ ["\22"] = "x", V = "x", v = "x", S = "s", ["\19"] = "s", R = "i" })[mode] or mode
local seen, keys = {}, {}
local function add(maps, scope)
  for _, map in ipairs(maps) do
    if map.desc and not seen[map.lhs] and not vim.startswith(map.desc, "which-key-trigger") then
      seen[map.lhs] = true
      keys[#keys + 1] = { keys = map.lhs, does = map.desc, scope = scope }
    end
  end
end
add(vim.api.nvim_buf_get_keymap(0, mode), "buffer")
add(vim.api.nvim_get_keymap(mode), "global")
return vim.json.encode(keys)
