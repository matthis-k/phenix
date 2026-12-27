if vim.g.loaded_phenix_folds then
  return
end
vim.g.loaded_phenix_folds = true

local folds = require("phenix.folds")
local group = vim.api.nvim_create_augroup("phenix-folds", { clear = true })

vim.api.nvim_set_hl(0, "PhenixFoldDots", { link = "Comment", default = true })
vim.api.nvim_set_hl(0, "PhenixFoldError", { link = "DiagnosticError", default = true })
vim.api.nvim_set_hl(0, "PhenixFoldWarn", { link = "DiagnosticWarn", default = true })

vim.api.nvim_create_autocmd("LspAttach", {
  group = group,
  desc = "Use LSP folds where a server offers them",
  callback = function(ev)
    folds.refresh(ev.buf)
  end,
})
vim.api.nvim_create_autocmd("LspDetach", {
  group = group,
  desc = "Return to treesitter folds",
  callback = function(ev)
    folds.refresh(ev.buf, ev.data.client_id)
  end,
})
vim.api.nvim_create_autocmd("DiagnosticChanged", {
  group = group,
  desc = "Colour the dots of folds that hide errors or warnings",
  callback = function(ev)
    folds.diagnostics_changed(ev.buf)
  end,
})
vim.api.nvim_create_autocmd("BufWipeout", {
  group = group,
  callback = function(ev)
    folds.forget(ev.buf)
  end,
})
