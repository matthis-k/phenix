if vim.g.loaded_phenix_queue then
  return
end
vim.g.loaded_phenix_queue = true

vim.api.nvim_create_user_command("PhenixQueue", function(options)
  if options.args == "next" then
    require("phenix.queue").next()
  elseif options.args == "" then
    require("phenix.queue.view").toggle()
  else
    vim.notify("Usage: PhenixQueue [next]", vim.log.levels.ERROR, { title = "Phenix" })
  end
end, {
  nargs = "?",
  complete = function() return { "next" } end,
  desc = "Show what needs you, or go to the next",
})

local group = vim.api.nvim_create_augroup("phenix-queue", { clear = true })

local function start()
  -- Without the chat client the queue has only what other plugins register.
  local found, runtime = pcall(require, "phenix_nvim.runtime")
  if not found or runtime.agents == nil then return end
  local queue, sessions = require("phenix.queue"), require("phenix.queue.sessions")
  local waiting = false
  -- A streaming answer sends many events, and a new chat window is bound to its
  -- session only after the event.
  local function update()
    if waiting then return end
    waiting = true
    vim.schedule(function()
      waiting = false
      if sessions.update() then
        queue.changed()
        vim.cmd.redrawstatus()
      end
    end)
  end
  queue.register("sessions", sessions.items)
  runtime.on_event(function(kind)
    if kind == "status" then
      sessions.track()
      update()
    end
  end)
  vim.api.nvim_create_autocmd({ "FocusGained", "FocusLost" }, {
    group = group,
    desc = "An answer counts as seen only while the editor has the focus",
    callback = function(event)
      sessions.set_focused(event.event == "FocusGained")
      update()
    end,
  })
  vim.api.nvim_create_autocmd({ "BufWinEnter", "WinEnter", "TabEnter" }, { group = group, callback = update })
end

if vim.v.vim_did_enter == 1 then
  start()
else
  vim.api.nvim_create_autocmd("VimEnter", { group = group, once = true, callback = start })
end
