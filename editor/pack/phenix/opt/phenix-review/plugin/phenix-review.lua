if vim.g.loaded_phenix_review then
  return
end
vim.g.loaded_phenix_review = true

vim.api.nvim_create_user_command("PhenixReview", function(options)
  if options.range > 0 and options.args ~= "" then
    return vim.notify("Give lines of this buffer or a name, not both", vim.log.levels.WARN, { title = "Review" })
  end
  require("phenix.review").start(options.args ~= "" and options.args or nil,
    options.range > 0 and { options.line1, options.line2 } or nil)
end, {
  nargs = "?",
  range = true,
  complete = function(lead)
    local names = vim.fn.systemlist({ "git", "for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads/" })
    if vim.v.shell_error ~= 0 then names = {} end
    table.insert(names, 1, "--uncommitted")
    vim.list_extend(names, vim.fn.getcompletion(lead, "file"))
    return vim.tbl_filter(function(name) return vim.startswith(name, lead) end, names)
  end,
  desc = "Review the change of an agent, or any diff",
})

-- `base` with some of `color` in it.
local function mix(base, color, amount)
  local result = 0
  for _, unit in ipairs({ 65536, 256, 1 }) do
    local from, to = math.floor(base / unit) % 256, math.floor(color / unit) % 256
    result = result + math.floor(from + (to - from) * amount) * unit
  end
  return result
end

local function foreground(name)
  return vim.api.nvim_get_hl(0, { name = name, link = false }).fg or 0x808080
end

local function set_colors()
  for name, link in pairs({
    PhenixReviewTitle = "Title",
    PhenixReviewText = "Normal",
    PhenixReviewPath = "Directory",
    PhenixReviewSeen = "DiagnosticOk",
    PhenixReviewRest = "DiagnosticWarn",
    PhenixReviewCut = "DiagnosticVirtualTextWarn",
    PhenixReviewNote = "DiagnosticInfo",
    PhenixReviewNoteText = "DiagnosticInfo",
    PhenixReviewFinding = "DiagnosticWarn",
    PhenixReviewHigh = "DiagnosticError",
    PhenixReviewMedium = "DiagnosticWarn",
    PhenixReviewLow = "DiagnosticHint",
  }) do
    vim.api.nvim_set_hl(0, name, { link = link, default = true })
  end
  local function set(name, value)
    vim.api.nvim_set_hl(0, "PhenixReview" .. name, vim.tbl_extend("force", value, { default = true }))
  end
  local dark = vim.o.background == "dark"
  local page = vim.api.nvim_get_hl(0, { name = "Normal", link = false }).bg or (dark and 0x101010 or 0xf8f8f8)
  local text = foreground("Normal")
  -- Prose has the background of the page. Code lies in a block of its own that
  -- the line with the path begins.
  local code = dark and mix(page, 0x000000, 0.45) or mix(page, 0x000000, 0.07)
  set("Dim", { fg = foreground("LineNr") })
  set("Head", { bg = mix(page, text, 0.16) })
  set("Code", { bg = code })
  set("Number", { fg = foreground("LineNr"), bg = code })
  set("NumberCurrent", { fg = text, bg = code, bold = true })
  set("Comment", { fg = mix(page, text, 0.7), italic = true })
  for _, name in ipairs({ "Note", "Finding", "High", "Medium", "Low" }) do
    set(name .. "Sign", { fg = foreground("PhenixReview" .. name), bg = code })
  end
  for _, side in ipairs({ "Added", "Removed" }) do
    local color = foreground(side)
    local line = mix(code, color, 0.16)
    set(side, { bg = line })
    set(side .. "Text", { bg = mix(code, color, 0.38) })
    set(side .. "Sign", { fg = color, bg = line })
  end
end

local group = vim.api.nvim_create_augroup("phenix-review", { clear = true })

set_colors()
vim.api.nvim_create_autocmd("ColorScheme", { group = group, callback = set_colors })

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
