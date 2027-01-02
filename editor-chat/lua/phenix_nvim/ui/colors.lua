-- Colors between those of the user's theme, for what a theme has no group for.
local M = {}

-- Secondary text. Some themes make comments too faint to read in a list.
M.MUTED = "PhenixMuted"
-- The selected row of a menu. The line of the cursor is made for text, and hard to see here.
M.SELECTED = "PhenixSelected"
-- What is used up of a limit, by the group of the rest.
M.TRACKS = {
  DiagnosticOk = "PhenixUsageOk",
  DiagnosticWarn = "PhenixUsageLow",
  DiagnosticError = "PhenixUsageReached",
}

-- What a model's name starts with, on the bar. A border takes only one group.
M.ON_BAR = { Special = "PhenixBarModel", Title = "PhenixBarTitle" }

local function mix(from, to, share)
  local mixed = 0
  for _, place in ipairs({ 65536, 256, 1 }) do
    local a, b = math.floor(from / place) % 256, math.floor(to / place) % 256
    mixed = mixed + math.floor(a + (b - a) * share + 0.5) * place
  end
  return mixed
end

local function define()
  local light = vim.o.background == "light"
  local normal = vim.api.nvim_get_hl(0, { name = "Normal", link = false })
  local base = normal.bg or (light and 0xffffff or 0x000000)
  local text = normal.fg or (light and 0x000000 or 0xffffff)
  vim.api.nvim_set_hl(0, M.MUTED, { fg = mix(base, text, 0.55), ctermfg = 8 })
  vim.api.nvim_set_hl(0, M.SELECTED, { bg = mix(base, text, 0.14), cterm = { reverse = true } })
  for group, track in pairs(M.TRACKS) do
    local color = vim.api.nvim_get_hl(0, { name = group, link = false }).fg or text
    vim.api.nvim_set_hl(0, track, { fg = mix(base, color, 0.25), ctermfg = 8 })
  end
  local bar = vim.api.nvim_get_hl(0, { name = "WinBar", link = false })
  for group, combined in pairs(M.ON_BAR) do
    vim.api.nvim_set_hl(0, combined,
      vim.tbl_extend("force", bar, vim.api.nvim_get_hl(0, { name = group, link = false })))
  end
end

define()
vim.api.nvim_create_autocmd("ColorScheme", {
  group = vim.api.nvim_create_augroup("phenix.colors", {}),
  -- A configuration often changes single groups right after the color scheme.
  callback = vim.schedule_wrap(define),
})

return M
