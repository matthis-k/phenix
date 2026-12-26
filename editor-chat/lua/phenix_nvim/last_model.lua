-- The model that the user chose last. A new chat starts with it, also after a
-- restart. This is a wish, not a grant: the runtime decides whether the account
-- can still use it. It holds identifiers, never a credential.
local M = {}
local known, loaded = nil, false

---@class phenix.ChosenModel
---@field label string how to show it, such as "ChatGPT plan / GPT 6.1 Sol"
---@field selection table what the runtime offered
---@field images? boolean whether the model reads images

local function path()
  return vim.fs.joinpath(vim.fn.stdpath("state"), "phenix-chat", "last-model.json")
end

---@return phenix.ChosenModel?
function M.get()
  if not loaded then
    loaded = true
    local file = io.open(path())
    local text = file and file:read("*a")
    if file then file:close() end
    local ok, value = pcall(vim.json.decode, text or "", { luanil = { object = true } })
    if ok and type(value) == "table" and type(value.label) == "string"
      and type(value.selection) == "table" then
      known = value
    end
  end
  return known
end

---@param model phenix.ChosenModel
function M.set(model)
  known, loaded = vim.deepcopy(model), true
  -- Without the file, the next start asks once more.
  pcall(function()
    vim.fn.mkdir(vim.fs.dirname(path()), "p")
    local new = path() .. "." .. vim.uv.os_getpid()
    vim.fn.writefile({ vim.json.encode(model) }, new)
    assert(vim.uv.fs_rename(new, path()))
  end)
end

return M
