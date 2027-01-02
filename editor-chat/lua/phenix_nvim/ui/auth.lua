-- Questions and progress of a sign-in. Owns no credentials or provider state.
local colors = require("phenix_nvim.ui.colors")
local select = require("phenix_nvim.ui.select").select
local view = require("phenix_nvim.ui.view")
local M = {}

local function attached() return #vim.api.nvim_list_uis() > 0 end

-- Without a screen, `vim.ui.select` answers, so that a script or test can.
function M.select(items, options, callback)
  options = options or {}
  if not options.force_native and not attached() then
    return vim.ui.select(items, options, callback)
  end
  return select(items, options, callback)
end

-- A provider-owned, already started OAuth attempt. Dismissing the view calls
-- on_cancel; closing it after a provider result does not revoke a completed
-- account. No tokens or callback URI are shown.
function M.pending(title, on_cancel)
  if not attached() then return nil end
  local shown = view.open({
    title = title or "Phenix auth",
    filetype = "phenix-auth",
    modal = false,
    keys = { { { "q", "<Esc>", "<C-c>" }, "cancel the sign-in", function(self) self.close() end } },
    draw = function()
      return { rows = {
        { { " ● ", "DiagnosticInfo" }, { "Waiting for your browser" } },
        { { "   Finish the sign-in there. This window closes by itself. ", colors.MUTED } },
      } }
    end,
    on_close = on_cancel,
  })
  return { buffer = shown.buffer, close = function() shown.finish() end }
end

return M
