-- The user's lists of models that may stand in for each other at a usage limit.
-- Phenix reads the file at each limit. This module only helps to write it.
local M = {}

---This list does not go on with the work. Its models write summaries.
M.SUMMARY = "summary"

---@return string the file that the packaged launcher names to Phenix
function M.path()
  local config = vim.env.XDG_CONFIG_HOME
  if config == nil or config == "" then config = vim.fs.joinpath(vim.env.HOME, ".config") end
  return vim.fs.joinpath(config, "phenix", "model-classes.json")
end

---How the file names a model.
---@param selection table
function M.entry(selection)
  local name = table.concat({ selection.provider_id, selection.connection_id, selection.protocol_id,
    selection.model_id }, "/")
  return selection.effort and name .. " " .. selection.effort or name
end

-- The protocol is optional in the file, and so is the effort.
local function names(entry, selection)
  local model = entry:match("^%S+") or ""
  local short = table.concat({ selection.provider_id, selection.connection_id, selection.model_id }, "/")
  return model == short or model == M.entry(selection):match("^%S+")
end

---@return table<string, string[]>? lists, string? problem
function M.read()
  local file = io.open(M.path())
  if not file then return {} end
  local text = file:read("*a")
  file:close()
  local ok, lists = pcall(vim.json.decode, text)
  if not ok or type(lists) ~= "table" or vim.islist(lists) and #lists > 0 then
    return nil, M.path() .. " is not a JSON object of lists"
  end
  for _, list in pairs(lists) do
    if type(list) ~= "table" or not vim.islist(list) then
      return nil, M.path() .. " is not a JSON object of lists"
    end
  end
  return lists
end

local function write(lists)
  local keys = vim.tbl_keys(lists)
  table.sort(keys)
  local lines = { "{" }
  for index, key in ipairs(keys) do
    lines[#lines + 1] = "  " .. vim.json.encode(key) .. ": ["
    for position, entry in ipairs(lists[key]) do
      lines[#lines + 1] = "    " .. vim.json.encode(entry, { escape_slash = false })
        .. (position < #lists[key] and "," or "")
    end
    lines[#lines + 1] = "  ]" .. (index < #keys and "," or "")
  end
  lines[#lines + 1] = "}"
  local ok, problem = pcall(function()
    vim.fn.mkdir(vim.fs.dirname(M.path()), "p")
    assert(vim.fn.writefile(lines, M.path()) == 0, "cannot write " .. M.path())
  end)
  return ok, not ok and tostring(problem) or nil
end

---Put a model at the end of the list with `current`, or of the one for summaries.
---@param chosen table a selection
---@param current? table the selection that it may stand in for
---@return string? problem
function M.add(chosen, current)
  local lists, problem = M.read()
  if not lists then return problem end
  local key = current == nil and M.SUMMARY or nil
  if current then
    local keys = vim.tbl_keys(lists)
    table.sort(keys)
    for _, name in ipairs(keys) do
      local found = name ~= M.SUMMARY
        and vim.iter(lists[name]):any(function(entry) return names(entry, current) end)
      if found then key = name; break end
    end
  end
  if key == nil then
    key = current.model_id
    if key == M.SUMMARY or lists[key] then key = M.entry(current):match("^%S+") end
    lists[key] = { M.entry(current) }
  end
  lists[key] = lists[key] or {}
  if vim.iter(lists[key]):any(function(entry) return names(entry, chosen) end) then
    return "This model is in the list already"
  end
  table.insert(lists[key], M.entry(chosen))
  local _, failure = write(lists)
  return failure
end

return M
