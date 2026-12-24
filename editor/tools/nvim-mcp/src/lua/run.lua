-- Run a chunk and describe what it returns: JSON if possible, else as Lua shows it.
local chunk = assert(load(..., "=lua"))
local results = vim.F.pack_len(chunk())
local shown = {}
for index = 1, results.n do
  local ok, json = pcall(vim.json.encode, results[index])
  shown[index] = ok and json or vim.inspect(results[index])
end
return table.concat(shown, "\n")
