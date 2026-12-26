-- The review needs no other plugin of Phenix. Run it with an editor that has none.
assert(not pcall(require, "phenix_nvim.runtime") and not pcall(require, "phenix.queue"))
vim.opt.runtimepath:prepend(vim.fn.getcwd() .. "/pack/phenix/opt/phenix-review")
vim.cmd.runtime("plugin/phenix-review.lua")
local said = {}
vim.notify = function(text) said[#said + 1] = text end
local file = vim.fn.tempname() .. ".patch"
vim.fn.writefile({ "--- a/x", "+++ b/x", "@@ -1 +1 @@", "-a", "+b" }, file)
vim.cmd.PhenixReview(file)
local view = assert(require("phenix.review").at(vim.api.nvim_get_current_win()), said[1])
assert(#view.hunks == 1)
-- The help has the user's own border, and opens without one.
for _, border in ipairs({ "", "double" }) do
  vim.o.winborder = border
  vim.api.nvim_feedkeys("g?", "x", false)
  local config = vim.api.nvim_win_get_config(0)
  assert(config.relative == "editor" and (type(config.border) == "table" and config.border[1] or "") == (border == "" and "" or "╔"), vim.inspect(config.border))
  vim.api.nvim_feedkeys("q", "x", false)
end
view.record.notes = { { id = "1", text = "Why?", about = "Changes", refs = {} } }
for _, key in ipairs({ "<Bslash>pe", "S", "<Tab>", "R", "s", "q" }) do vim.api.nvim_feedkeys(vim.keycode(key), "x", false) end
assert(said[1]:find("chat plugin", 1, true) and said[2]:find("unnamed register", 1, true), vim.inspect(said))
assert(vim.fn.getreg('"'):find("Why?", 1, true) and vim.v.errmsg == "", vim.v.errmsg)
print("phenix-review without other plugins checks passed")
