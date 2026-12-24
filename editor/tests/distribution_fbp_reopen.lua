-- Second invocation in the isolated state directory from the live test.
-- No session ID or transcript is passed between editor processes.
assert(vim.env.NVIM_APPNAME == "phenix-nvim-fbp-managed")
local runtime = require("phenix_nvim.runtime")
local sidebar = require("phenix_nvim.sidebar")
assert(not runtime.active_session())
local chosen
local original_select = vim.ui.select
vim.ui.select = function(items, opts, cb)
  assert(opts.prompt == "Phenix sessions" and #items == 1 and items[1] == "session 1")
  chosen = items[1]
  cb(items[1])
end
vim.cmd("Phenix session select")
assert(vim.wait(30000, function()
  local surface = sidebar.current_surface()
  if not chosen or not surface or not surface.session_id or runtime.active_session() ~= surface.session_id then
    return false
  end
  local buffer = vim.api.nvim_win_get_buf(surface.transcript_win)
  local text = table.concat(vim.api.nvim_buf_get_lines(buffer, 0, -1, false), "\n")
  return text:find("You\n\nReply with a short greeting.", 1, true) and text:find("Assistant\n%s*%S")
end, 20), "a new Neovim process did not render the saved exchange")
vim.ui.select = original_select
runtime.disconnect()
print("PASSED managed project discovery and visible transcript in a second Neovim process")
