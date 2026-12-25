if vim.g.loaded_phenix_review then
  return
end
vim.g.loaded_phenix_review = true

vim.api.nvim_create_user_command("PhenixReview", function(options)
  require("phenix.review").start(options.args ~= "" and options.args or nil)
end, {
  nargs = "?",
  complete = function(lead)
    local names = vim.fn.systemlist({ "git", "for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads/" })
    if vim.v.shell_error ~= 0 then return {} end
    return vim.tbl_filter(function(name) return vim.startswith(name, lead) end, names)
  end,
  desc = "Review the change of an agent, or of a branch",
})

for name, link in pairs({
  PhenixReviewTitle = "Title",
  PhenixReviewText = "Normal",
  PhenixReviewDim = "LineNr",
  PhenixReviewSeen = "DiagnosticOk",
  PhenixReviewRest = "DiagnosticWarn",
  PhenixReviewCut = "DiagnosticVirtualTextWarn",
  PhenixReviewNote = "DiagnosticInfo",
  PhenixReviewFinding = "DiagnosticWarn",
  PhenixReviewCurrent = "Visual",
}) do
  vim.api.nvim_set_hl(0, name, { link = link, default = true })
end

local group = vim.api.nvim_create_augroup("phenix-review", { clear = true })

local function start()
  local found, runtime = pcall(require, "phenix_nvim.runtime")
  if not found or runtime.agents == nil then return end
  local changes, review = require("phenix.review.changes"), require("phenix.review")
  -- The queue is another optional plugin.
  local has_queue, queue = pcall(require, "phenix.queue")
  if has_queue then queue.register("changes", changes.items) end
  local function update(force)
    changes.update(force, function()
      if has_queue then queue.changed() end
      vim.cmd.redrawstatus()
    end)
  end
  local pending, connected = false, false
  runtime.on_event(function(kind)
    if kind ~= "status" or pending then return end
    pending = true
    vim.schedule(function()
      pending = false
      local ready = runtime.status().connection == "ready"
      if ready and not connected then
        -- The host tells about sessions that change. Those that ended before
        -- are in its list.
        runtime.list_sessions(function() update() end)
      end
      connected = ready
      update()
      review.refresh()
    end)
  end)
  vim.api.nvim_create_autocmd("FocusGained", {
    group = group,
    desc = "A merge outside the editor decides a change, too",
    callback = function() update(true) end,
  })
  vim.api.nvim_create_autocmd("User", {
    group = group,
    pattern = "PhenixReviewDecided",
    callback = function() update(true) end,
  })
end

if vim.v.vim_did_enter == 1 then
  start()
else
  vim.api.nvim_create_autocmd("VimEnter", { group = group, once = true, callback = start })
end
