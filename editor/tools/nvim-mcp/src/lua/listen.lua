-- Note the given autocommands from now on. Without any, stop listening.
local wanted = vim.json.decode((...))
local group = vim.api.nvim_create_augroup("nvim-mcp", { clear = true })
local seen = {}
local function listen()
  for id, event in pairs(wanted) do
    vim.api.nvim_create_autocmd(event.event, {
      group = group,
      pattern = event.pattern,
      nested = true,
      callback = function()
        seen[#seen + 1] = id
      end,
    })
  end
end
local ok, problem = pcall(listen)
if ok and not vim.tbl_isempty(wanted) then
  package.loaded["nvim-mcp"] = { seen = seen, next = 1 }
  return ""
end
vim.api.nvim_del_augroup_by_id(group)
package.loaded["nvim-mcp"] = nil
return ok and "" or error(problem, 0)
